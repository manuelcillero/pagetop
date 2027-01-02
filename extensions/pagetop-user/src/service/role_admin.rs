//! Servicio de administración de roles: listado, CRUD, permisos y bloques de permisos.

use std::collections::{HashMap, HashSet};

use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use crate::actions::RoleRecord;
use crate::entity::{
    bundle_permission, permission_bundle, role, role_bundle, role_effective_permission,
    role_permission, user_role,
};
use crate::error::AuthError;
use crate::fields::FormFields;
use crate::service::{
    PageParams, SortField, grants, is_valid_machine_name, known_permission_keys, order,
    validate_label,
};
use crate::session;
use crate::trail::{self, RoleState};

// **< listado >************************************************************************************

#[derive(Clone, Debug)]
pub(crate) struct RoleListItem {
    pub id: i32,
    pub machine_name: String,
    pub label: String,
    pub locked: bool,
    pub user_count: u64,
    pub has_permissions: bool,
}

/// Devuelve todos los roles por su orden, sin paginar. Usado donde hace falta el catálogo completo
/// (p. ej. la lista de roles asignables en la administración de usuarios).
pub(crate) async fn list_roles() -> Result<Vec<RoleListItem>, AuthError> {
    let roles = role::Entity::find()
        .order_by(role::Column::DisplayOrder, query::Order::Asc)
        .all(dbconn())
        .await?;
    role_items(roles).await
}

/// Devuelve una página de roles. Usado por el listado de administración de roles.
pub(crate) async fn list_roles_page(
    params: &PageParams,
) -> Result<Paginated<RoleListItem>, AuthError> {
    let order = order(params.dir);
    let select = role::Entity::find();
    let select = match params.sort {
        SortField::DisplayOrder => select.order_by(role::Column::DisplayOrder, order),
        SortField::MachineName => select.order_by(role::Column::MachineName, order),
        SortField::Label => select.order_by(role::Column::Label, order),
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
    // Con algún permiso, propio o de sus bloques.
    let with_permissions: HashSet<i32> = role_effective_permission::Entity::find()
        .filter(role_effective_permission::Column::RoleId.is_in(role_ids))
        .select_only()
        .column(role_effective_permission::Column::RoleId)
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

// **< find_role / permisos y bloques de un rol >***************************************************

pub(crate) async fn find_role(role_id: i32) -> Result<role::Model, AuthError> {
    role::Entity::find_by_id(role_id)
        .one(dbconn())
        .await?
        .ok_or(AuthError::RoleNotFound)
}

/// Claves de los permisos propios del rol, los que no le llegan por un bloque.
pub(crate) async fn role_permission_keys(role_id: i32) -> Result<Vec<String>, AuthError> {
    let rows = role_permission::Entity::find()
        .filter(role_permission::Column::RoleId.eq(role_id))
        .all(dbconn())
        .await?;
    Ok(rows.into_iter().map(|r| r.permission_key).collect())
}

/// Un bloque de permisos incluido en un rol, con las claves de sus permisos.
pub(crate) struct RoleBundle {
    pub bundle: permission_bundle::Model,
    pub permission_keys: Vec<String>,
}

/// Bloques de permisos del rol, por su orden y su etiqueta, con sus permisos.
pub(crate) async fn role_bundles(role_id: i32) -> Result<Vec<RoleBundle>, AuthError> {
    let bundles = permission_bundle::Entity::find()
        .inner_join(role_bundle::Entity)
        .filter(role_bundle::Column::RoleId.eq(role_id))
        .order_by(permission_bundle::Column::DisplayOrder, query::Order::Asc)
        .order_by(permission_bundle::Column::Label, query::Order::Asc)
        .all(dbconn())
        .await?;
    let ids: Vec<i32> = bundles.iter().map(|bundle| bundle.id).collect();
    let mut keys: HashMap<i32, Vec<String>> = HashMap::new();
    for row in bundle_permission::Entity::find()
        .filter(bundle_permission::Column::BundleId.is_in(ids))
        .all(dbconn())
        .await?
    {
        keys.entry(row.bundle_id)
            .or_default()
            .push(row.permission_key);
    }
    Ok(bundles
        .into_iter()
        .map(|bundle| RoleBundle {
            permission_keys: keys.remove(&bundle.id).unwrap_or_default(),
            bundle,
        })
        .collect())
}

// **< create_role >********************************************************************************

pub(crate) struct NewRoleData<'a> {
    pub machine_name: &'a str,
    pub label: &'a str,
    pub description: Option<&'a str>,
    pub display_order: i32,
}

/// Crea un rol con los campos de otras extensiones de `fields` (ya comprobados), y entrega el alta
/// a los auditores como hecha por `acting_user_id` en su misma transacción.
pub(crate) async fn create_role(
    data: NewRoleData<'_>,
    fields: &FormFields<RoleRecord>,
    acting_user_id: i32,
) -> Result<i32, AuthError> {
    if !is_valid_machine_name(data.machine_name) {
        return Err(AuthError::InvalidMachineName);
    }
    let label = validate_label(data.label, AuthError::InvalidRoleLabel)?;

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
        display_order: Set(data.display_order),
        locked: Set(false),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let fields = fields.clone();
    transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            // Si otra petición ha ocupado el nombre técnico entretanto, lo detecta su índice único.
            // Sólo el de esta inserción: el de una extensión al guardar sus campos es otro error.
            let role_id = match role::Entity::insert(new_role).exec(txn).await {
                Ok(inserted) => inserted.last_insert_id,
                Err(err) if err.is_unique_violation() => {
                    return Err(AuthError::RoleMachineNameTaken);
                }
                Err(err) => return Err(err.into()),
            };
            fields.save(txn, &RoleRecord::new(role_id)).await?;
            let after = RoleState::read(txn, role_id).await?;
            let change = trail::role_change(None, Some(&after));
            trail::deliver(txn, Some(acting_user_id), change).await?;
            Ok(role_id)
        })
    })
    .await
    .map_err(flatten_txn_err)
}

// **< update_role >********************************************************************************

pub(crate) struct RoleUpdateData<'a> {
    pub label: &'a str,
    pub description: Option<&'a str>,
    pub display_order: i32,
}

/// Modifica un rol que no sea de sistema y los campos de otras extensiones de `fields` (ya
/// comprobados), y entrega lo que cambia a los auditores como hecho por `acting_user_id` en su
/// misma transacción.
pub(crate) async fn update_role(
    role_id: i32,
    data: RoleUpdateData<'_>,
    fields: &FormFields<RoleRecord>,
    acting_user_id: i32,
) -> Result<(), AuthError> {
    let label = validate_label(data.label, AuthError::InvalidRoleLabel)?.to_owned();
    let description = data.description.map(str::to_owned);
    let display_order = data.display_order;
    let fields = fields.clone();

    let now = Utc::now();
    transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            let before = RoleState::locked(txn, role_id).await?;
            if before.model().locked {
                return Err(AuthError::RoleLocked);
            }
            role::ActiveModel {
                id: Set(role_id),
                label: Set(label),
                description: Set(description),
                display_order: Set(display_order),
                updated_at: Set(now),
                ..Default::default()
            }
            .update(txn)
            .await?;
            fields.save(txn, &RoleRecord::new(role_id)).await?;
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
/// termine el borrado y después falla, en lugar de perderse. Antes toma el bloqueo común de los
/// permisos (ver [`grants::lock()`]), porque el borrado se lleva sus permisos efectivos: así no
/// falla un recálculo que otro administrador hace a la vez sobre el rol.
pub(crate) async fn delete_role(role_id: i32, acting_user_id: i32) -> Result<(), AuthError> {
    transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            grants::lock(txn).await?;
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

/// Reemplaza por completo los permisos propios y los bloques de permisos de un rol, y recalcula
/// sus permisos efectivos. Permitido aunque el rol esté bloqueado (`locked`): los roles de sistema
/// también necesitan permisos gestionables.
///
/// Sólo retira los permisos y los bloques que ya no están y añade los nuevos, así que los que se
/// conservan mantienen su `granted_at`. Lo que cambia se entrega a los auditores, como hecho por
/// `acting_user_id`, en la misma transacción. Falla con [`AuthError::BundleNotFound`] si alguno de
/// los bloques no existe.
pub(crate) async fn set_role_permissions(
    role_id: i32,
    permission_keys: &[String],
    bundle_ids: &[i32],
    acting_user_id: i32,
) -> Result<(), AuthError> {
    let keys = known_permission_keys(permission_keys)?;
    let mut bundle_ids = bundle_ids.to_vec();
    bundle_ids.sort_unstable();
    bundle_ids.dedup();

    let now = Utc::now();
    transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            grants::lock(txn).await?;
            let before = RoleState::locked(txn, role_id).await?;
            // Tras el bloqueo común, nadie borra entretanto los bloques que se comprueban.
            let found = permission_bundle::Entity::find()
                .filter(permission_bundle::Column::Id.is_in(bundle_ids.clone()))
                .count(txn)
                .await?;
            if found != bundle_ids.len() as u64 {
                return Err(AuthError::BundleNotFound);
            }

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

            let current: Vec<i32> = role_bundle::Entity::find()
                .select_only()
                .column(role_bundle::Column::BundleId)
                .filter(role_bundle::Column::RoleId.eq(role_id))
                .into_tuple()
                .all(txn)
                .await?;
            let removed: Vec<i32> = current
                .iter()
                .filter(|id| !bundle_ids.contains(id))
                .copied()
                .collect();
            if !removed.is_empty() {
                role_bundle::Entity::delete_many()
                    .filter(role_bundle::Column::RoleId.eq(role_id))
                    .filter(role_bundle::Column::BundleId.is_in(removed))
                    .exec(txn)
                    .await?;
            }
            let added: Vec<_> = bundle_ids
                .into_iter()
                .filter(|id| !current.contains(id))
                .map(|bundle_id| role_bundle::ActiveModel {
                    role_id: Set(role_id),
                    bundle_id: Set(bundle_id),
                    granted_at: Set(now),
                })
                .collect();
            if !added.is_empty() {
                role_bundle::Entity::insert_many(added)
                    .exec_without_returning(txn)
                    .await?;
            }

            grants::recompute(txn, &[role_id]).await?;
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
