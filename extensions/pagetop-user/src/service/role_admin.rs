//! Servicio de administración de roles: listado, CRUD y permisos.

use std::collections::{HashMap, HashSet};

use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use crate::entity::{role, role_permission, user_role};
use crate::error::AuthError;
use crate::session;
use crate::trail::{self, RoleState};

// **< listado >************************************************************************************

#[derive(AutoDefault, Clone, Copy, Debug, PartialEq)]
pub(crate) enum RoleSortField {
    #[default]
    Weight,
    MachineName,
    Label,
}

impl RoleSortField {
    pub(crate) fn from_query(s: Option<&str>) -> Self {
        match s {
            Some("machine_name") => RoleSortField::MachineName,
            Some("label") => RoleSortField::Label,
            _ => RoleSortField::Weight,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            RoleSortField::Weight => "weight",
            RoleSortField::MachineName => "machine_name",
            RoleSortField::Label => "label",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct RoleListItem {
    pub id: i32,
    pub machine_name: String,
    pub label: String,
    pub locked: bool,
    pub user_count: u64,
    pub has_permissions: bool,
}

pub(crate) struct RoleListParams {
    pub sort: RoleSortField,
    pub dir: SortDir,
}

/// Devuelve todos los roles ordenados, sin paginar. Usado donde hace falta el catálogo completo
/// (p. ej. la lista de roles asignables en la administración de usuarios).
pub(crate) async fn list_roles(params: &RoleListParams) -> Result<Vec<RoleListItem>, AuthError> {
    let order = if params.dir == SortDir::Desc {
        query::Order::Desc
    } else {
        query::Order::Asc
    };
    let select = role::Entity::find();
    let select = match params.sort {
        RoleSortField::Weight => select.order_by(role::Column::Weight, order),
        RoleSortField::MachineName => select.order_by(role::Column::MachineName, order),
        RoleSortField::Label => select.order_by(role::Column::Label, order),
    };
    let roles = select.all(dbconn()).await?;
    role_items(roles).await
}

pub(crate) struct RolePageParams {
    pub sort: RoleSortField,
    pub dir: SortDir,
    pub page: u64,
    pub per_page: u64,
}

/// Devuelve una página de roles. Usado por el listado de administración de roles.
pub(crate) async fn list_roles_page(
    params: &RolePageParams,
) -> Result<Paginated<RoleListItem>, AuthError> {
    let order = if params.dir == SortDir::Desc {
        query::Order::Desc
    } else {
        query::Order::Asc
    };
    let select = role::Entity::find();
    let select = match params.sort {
        RoleSortField::Weight => select.order_by(role::Column::Weight, order),
        RoleSortField::MachineName => select.order_by(role::Column::MachineName, order),
        RoleSortField::Label => select.order_by(role::Column::Label, order),
    };

    paginate(select, params.page, params.per_page)
        .await?
        .map_items(role_items)
        .await
}

async fn role_items(roles: Vec<role::Model>) -> Result<Vec<RoleListItem>, AuthError> {
    let role_ids: Vec<i32> = roles.iter().map(|r| r.id).collect();
    let counts: Vec<(i32, i64)> = user_role::Entity::find()
        .filter(user_role::Column::RoleId.is_in(role_ids.clone()))
        .select_only()
        .column(user_role::Column::RoleId)
        .column_as(user_role::Column::RoleId.count(), "count")
        .group_by(user_role::Column::RoleId)
        .into_tuple()
        .all(dbconn())
        .await?;
    let counts_by_role: HashMap<i32, u64> = counts
        .into_iter()
        .map(|(role_id, count)| (role_id, count as u64))
        .collect();
    let with_permissions: HashSet<i32> = role_permission::Entity::find()
        .filter(role_permission::Column::RoleId.is_in(role_ids))
        .select_only()
        .column(role_permission::Column::RoleId)
        .distinct()
        .into_tuple()
        .all(dbconn())
        .await?
        .into_iter()
        .collect();

    Ok(roles
        .into_iter()
        .map(|role| RoleListItem {
            user_count: counts_by_role.get(&role.id).copied().unwrap_or(0),
            has_permissions: with_permissions.contains(&role.id),
            id: role.id,
            machine_name: role.machine_name,
            label: role.label,
            locked: role.locked,
        })
        .collect())
}

// **< find_role / role_permission_keys >***********************************************************

pub(crate) async fn find_role(role_id: i32) -> Result<role::Model, AuthError> {
    role::Entity::find_by_id(role_id)
        .one(dbconn())
        .await?
        .ok_or(AuthError::RoleNotFound)
}

pub(crate) async fn role_permission_keys(role_id: i32) -> Result<Vec<String>, AuthError> {
    let rows = role_permission::Entity::find()
        .filter(role_permission::Column::RoleId.eq(role_id))
        .all(dbconn())
        .await?;
    Ok(rows.into_iter().map(|r| r.permission_key).collect())
}

// **< create_role >********************************************************************************

pub(crate) struct NewRoleData<'a> {
    pub machine_name: &'a str,
    pub label: &'a str,
    pub description: Option<&'a str>,
    pub weight: i32,
}

/// Longitud máxima, en caracteres, del nombre técnico de un rol, la de su columna. `u16` porque
/// también limita el campo del formulario (`maxlength`), igual que [`ROLE_LABEL_MAX_CHARS`].
pub(crate) const ROLE_MACHINE_NAME_MAX_CHARS: u16 = 64;

/// Longitud máxima, en caracteres, de la etiqueta de un rol, la de su columna.
pub(crate) const ROLE_LABEL_MAX_CHARS: u16 = 128;

// Sólo minúsculas ASCII, dígitos y guiones bajos (ver el texto de ayuda del formulario,
// "help-machine-name-immutable"); el machine_name es inmutable tras la creación.
fn is_valid_machine_name(name: &str) -> bool {
    (1..=usize::from(ROLE_MACHINE_NAME_MAX_CHARS)).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

// Etiqueta sin espacios en los extremos; no puede quedar vacía ni superar la longitud máxima.
fn validate_label(label: &str) -> Result<&str, AuthError> {
    let label = label.trim();
    let max = usize::from(ROLE_LABEL_MAX_CHARS);
    if label.is_empty() || label.chars().count() > max {
        return Err(AuthError::InvalidRoleLabel(max));
    }
    Ok(label)
}

/// Crea un rol, y entrega el alta a los auditores como hecha por `acting_user_id` en su misma
/// transacción.
pub(crate) async fn create_role(
    data: NewRoleData<'_>,
    acting_user_id: i32,
) -> Result<i32, AuthError> {
    if !is_valid_machine_name(data.machine_name) {
        return Err(AuthError::InvalidMachineName);
    }
    let label = validate_label(data.label)?;

    if role::Entity::find()
        .filter(role::Column::MachineName.eq(data.machine_name))
        .one(dbconn())
        .await?
        .is_some()
    {
        return Err(AuthError::RoleMachineNameTaken);
    }

    let now = Utc::now();
    let new_role = role::ActiveModel {
        id: ActiveValue::NotSet,
        machine_name: Set(data.machine_name.to_owned()),
        label: Set(label.to_owned()),
        description: Set(data.description.map(str::to_owned)),
        weight: Set(data.weight),
        locked: Set(false),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let result = dbconn()
        .transaction::<_, _, AuthError>(|txn| {
            Box::pin(async move {
                let role_id = role::Entity::insert(new_role)
                    .exec(txn)
                    .await?
                    .last_insert_id;
                let after = RoleState::read(txn, role_id).await?;
                let change = trail::role_change(None, Some(&after));
                trail::deliver(txn, Some(acting_user_id), change).await?;
                Ok(role_id)
            })
        })
        .await
        .map_err(flatten_txn_err);
    // Si otra petición ha ocupado el nombre técnico entretanto, lo detecta su índice único.
    match result {
        Err(AuthError::Database(err)) if err.is_unique_violation() => {
            Err(AuthError::RoleMachineNameTaken)
        }
        result => result,
    }
}

// **< update_role >********************************************************************************

pub(crate) struct RoleUpdateData<'a> {
    pub label: &'a str,
    pub description: Option<&'a str>,
    pub weight: i32,
}

/// Modifica un rol que no sea de sistema, y entrega lo que cambia a los auditores como hecho por
/// `acting_user_id` en su misma transacción.
pub(crate) async fn update_role(
    role_id: i32,
    data: RoleUpdateData<'_>,
    acting_user_id: i32,
) -> Result<(), AuthError> {
    let label = validate_label(data.label)?.to_owned();
    let description = data.description.map(str::to_owned);
    let weight = data.weight;

    let now = Utc::now();
    dbconn()
        .transaction::<_, _, AuthError>(|txn| {
            Box::pin(async move {
                let before = RoleState::locked(txn, role_id).await?;
                if before.model().locked {
                    return Err(AuthError::RoleLocked);
                }
                role::ActiveModel {
                    id: Set(role_id),
                    label: Set(label),
                    description: Set(description),
                    weight: Set(weight),
                    updated_at: Set(now),
                    ..Default::default()
                }
                .update(txn)
                .await?;
                let after = RoleState::read(txn, role_id).await?;
                let change = trail::role_change(Some(&before), Some(&after));
                trail::deliver(txn, Some(acting_user_id), change).await?;
                Ok(())
            })
        })
        .await
        .map_err(flatten_txn_err)
}

// **< delete_role >********************************************************************************

/// Elimina un rol que no sea de sistema ni tenga usuarios, y entrega a los auditores, como hecho
/// por `acting_user_id` en su misma transacción, el borrado con lo que tenía el rol.
///
/// El rol se bloquea antes de contar sus usuarios, y también frente a las claves ajenas que lo
/// referencian: una asignación simultánea termina antes y el rol ya no se borra, o espera a que
/// termine el borrado y después falla, en lugar de perderse.
pub(crate) async fn delete_role(role_id: i32, acting_user_id: i32) -> Result<(), AuthError> {
    dbconn()
        .transaction::<_, _, AuthError>(|txn| {
            Box::pin(async move {
                let before = RoleState::locked_for_delete(txn, role_id).await?;
                if before.model().locked {
                    return Err(AuthError::RoleLocked);
                }
                let user_count = user_role::Entity::find()
                    .filter(user_role::Column::RoleId.eq(role_id))
                    .count(txn)
                    .await?;
                if user_count > 0 {
                    return Err(AuthError::RoleInUse);
                }
                role::Entity::delete_by_id(role_id).exec(txn).await?;
                let change = trail::role_change(Some(&before), None);
                trail::deliver(txn, Some(acting_user_id), change).await?;
                Ok(())
            })
        })
        .await
        .map_err(flatten_txn_err)
}

// **< set_role_permissions >***********************************************************************

/// Reemplaza por completo el conjunto de permisos concedidos a un rol. Permitido aunque el rol
/// esté bloqueado (`locked`): los roles de sistema también necesitan permisos gestionables.
///
/// Sólo retira los permisos que ya no están y concede los nuevos, así que los que se conservan
/// mantienen su `granted_at`. Lo que cambia se entrega a los auditores, como hecho por
/// `acting_user_id`, en la misma transacción.
pub(crate) async fn set_role_permissions(
    role_id: i32,
    permission_keys: &[String],
    acting_user_id: i32,
) -> Result<(), AuthError> {
    let registry = PermissionRegistry::global();
    for key in permission_keys {
        if !registry.has_key(key) {
            return Err(AuthError::UnknownPermission(key.clone()));
        }
    }

    let now = Utc::now();
    // Sin repetidos: una clave repetida en el formulario violaría la clave primaria.
    let mut keys = permission_keys.to_vec();
    keys.sort_unstable();
    keys.dedup();
    dbconn()
        .transaction::<_, _, AuthError>(|txn| {
            Box::pin(async move {
                let before = RoleState::locked(txn, role_id).await?;
                let removed: Vec<String> = before
                    .permissions()
                    .iter()
                    .filter(|key| !keys.contains(key))
                    .cloned()
                    .collect();
                if !removed.is_empty() {
                    role_permission::Entity::delete_many()
                        .filter(role_permission::Column::RoleId.eq(role_id))
                        .filter(role_permission::Column::PermissionKey.is_in(removed))
                        .exec(txn)
                        .await?;
                }
                let added: Vec<_> = keys
                    .into_iter()
                    .filter(|key| !before.permissions().contains(key))
                    .map(|key| role_permission::ActiveModel {
                        role_id: Set(role_id),
                        permission_key: Set(key),
                        granted_at: Set(now),
                    })
                    .collect();
                if !added.is_empty() {
                    role_permission::Entity::insert_many(added)
                        .exec_without_returning(txn)
                        .await?;
                }
                let after = RoleState::read(txn, role_id).await?;
                let change = trail::role_change(Some(&before), Some(&after));
                trail::deliver(txn, Some(acting_user_id), change).await?;
                Ok(())
            })
        })
        .await
        .map_err(flatten_txn_err)?;

    if role_id == crate::ANONYMOUS_ROLE_ID {
        session::invalidate_anonymous_permissions();
    }
    Ok(())
}
