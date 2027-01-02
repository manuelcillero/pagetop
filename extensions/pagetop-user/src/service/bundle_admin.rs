//! Servicio de administración de bloques de permisos: listado, alta, edición y borrado.
//!
//! Un bloque es un conjunto de permisos con nombre que se incluye en roles; no se asigna a
//! usuarios ni contiene otros bloques. Cambiar sus permisos recalcula los permisos efectivos de los
//! roles que lo incluyen (ver [`grants`]).

use std::collections::HashMap;

use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use crate::entity::{bundle_permission, permission_bundle, role, role_bundle, user_role};
use crate::error::AuthError;
use crate::service::{
    PageParams, SortField, grants, is_valid_machine_name, known_permission_keys, order,
    validate_label,
};
use crate::session;
use crate::trail::{self, BundleState};
use crate::{ANONYMOUS_ROLE_ID, AUTHENTICATED_ROLE_ID};

// **< listado >************************************************************************************

#[derive(Clone, Debug)]
pub(crate) struct BundleListItem {
    pub id: i32,
    pub machine_name: String,
    pub label: String,
    pub permission_count: u64,
    pub role_count: u64,
}

/// Devuelve una página de bloques. Usado por el listado de administración de bloques.
pub(crate) async fn list_bundles_page(
    params: &PageParams,
) -> Result<Paginated<BundleListItem>, AuthError> {
    let order = order(params.dir);
    let select = permission_bundle::Entity::find();
    let select = match params.sort {
        SortField::DisplayOrder => select.order_by(permission_bundle::Column::DisplayOrder, order),
        SortField::MachineName => select.order_by(permission_bundle::Column::MachineName, order),
        SortField::Label => select.order_by(permission_bundle::Column::Label, order),
    };

    paginate(select, params.page, params.per_page)
        .await?
        .map_items(bundle_items)
        .await
}

async fn bundle_items(
    bundles: Vec<permission_bundle::Model>,
) -> Result<Vec<BundleListItem>, AuthError> {
    let ids: Vec<i32> = bundles.iter().map(|bundle| bundle.id).collect();
    let permissions = count_by_bundle(
        bundle_permission::Entity::find()
            .filter(bundle_permission::Column::BundleId.is_in(ids.clone()))
            .select_only()
            .column(bundle_permission::Column::BundleId)
            .column_as(bundle_permission::Column::BundleId.count(), "count")
            .group_by(bundle_permission::Column::BundleId),
    )
    .await?;
    let roles = count_by_bundle(
        role_bundle::Entity::find()
            .filter(role_bundle::Column::BundleId.is_in(ids))
            .select_only()
            .column(role_bundle::Column::BundleId)
            .column_as(role_bundle::Column::BundleId.count(), "count")
            .group_by(role_bundle::Column::BundleId),
    )
    .await?;

    Ok(bundles
        .into_iter()
        .map(|bundle| BundleListItem {
            permission_count: permissions.get(&bundle.id).copied().unwrap_or(0),
            role_count: roles.get(&bundle.id).copied().unwrap_or(0),
            id: bundle.id,
            machine_name: bundle.machine_name,
            label: bundle.label,
        })
        .collect())
}

// Recuento por bloque de la consulta `select`, que da el bloque y su recuento.
async fn count_by_bundle<E: EntityTrait>(select: Select<E>) -> Result<HashMap<i32, u64>, DbErr> {
    let counts: Vec<(i32, i64)> = select.into_tuple().all(dbconn()).await?;
    Ok(counts
        .into_iter()
        .map(|(bundle_id, count)| (bundle_id, count as u64))
        .collect())
}

/// Todos los bloques, por su orden y su etiqueta. Usado para elegir los de un rol.
pub(crate) async fn all_bundles() -> Result<Vec<permission_bundle::Model>, AuthError> {
    Ok(permission_bundle::Entity::find()
        .order_by(permission_bundle::Column::DisplayOrder, query::Order::Asc)
        .order_by(permission_bundle::Column::Label, query::Order::Asc)
        .all(dbconn())
        .await?)
}

// **< find_bundle / permisos y alcance de un bloque >**********************************************

pub(crate) async fn find_bundle(bundle_id: i32) -> Result<permission_bundle::Model, AuthError> {
    permission_bundle::Entity::find_by_id(bundle_id)
        .one(dbconn())
        .await?
        .ok_or(AuthError::BundleNotFound)
}

pub(crate) async fn bundle_permission_keys(bundle_id: i32) -> Result<Vec<String>, AuthError> {
    Ok(bundle_permission::Entity::find()
        .select_only()
        .column(bundle_permission::Column::PermissionKey)
        .filter(bundle_permission::Column::BundleId.eq(bundle_id))
        .into_tuple()
        .all(dbconn())
        .await?)
}

/// A quién llegan los permisos de un bloque.
pub(crate) struct BundleReach {
    /// Roles que incluyen el bloque, por su orden.
    pub roles: Vec<role::Model>,
    /// Cuentas con alguno de esos roles asignado.
    pub users: u64,
}

impl BundleReach {
    /// Si el bloque llega a todas las cuentas, porque lo incluye «authenticated».
    pub(crate) fn all_accounts(&self) -> bool {
        self.roles
            .iter()
            .any(|role| role.id == AUTHENTICATED_ROLE_ID)
    }

    /// Si el bloque llega también a quien no ha iniciado sesión, porque lo incluye «anonymous».
    pub(crate) fn anonymous(&self) -> bool {
        self.roles.iter().any(|role| role.id == ANONYMOUS_ROLE_ID)
    }
}

pub(crate) async fn bundle_reach(bundle_id: i32) -> Result<BundleReach, AuthError> {
    let roles = role::Entity::find()
        .inner_join(role_bundle::Entity)
        .filter(role_bundle::Column::BundleId.eq(bundle_id))
        .order_by(role::Column::DisplayOrder, query::Order::Asc)
        .all(dbconn())
        .await?;
    let ids: Vec<i32> = roles.iter().map(|role| role.id).collect();
    let users = user_role::Entity::find()
        .select_only()
        .column(user_role::Column::UserId)
        .distinct()
        .filter(user_role::Column::RoleId.is_in(ids))
        .count(dbconn())
        .await?;
    Ok(BundleReach { roles, users })
}

// **< create_bundle >******************************************************************************

pub(crate) struct NewBundleData<'a> {
    pub machine_name: &'a str,
    pub label: &'a str,
    pub description: Option<&'a str>,
    pub display_order: i32,
    pub permission_keys: &'a [String],
}

/// Crea un bloque con sus permisos, y entrega el alta a los auditores como hecha por
/// `acting_user_id` en su misma transacción. Un bloque nuevo no está en ningún rol: no cambia los
/// permisos de nadie.
pub(crate) async fn create_bundle(
    data: NewBundleData<'_>,
    acting_user_id: i32,
) -> Result<i32, AuthError> {
    if !is_valid_machine_name(data.machine_name) {
        return Err(AuthError::InvalidMachineName);
    }
    let label = validate_label(data.label, AuthError::InvalidBundleLabel)?;
    let keys = known_permission_keys(data.permission_keys)?;

    if permission_bundle::Entity::find()
        .filter(permission_bundle::Column::MachineName.eq(data.machine_name))
        .one(dbconn())
        .await?
        .is_some()
    {
        return Err(AuthError::BundleMachineNameTaken);
    }

    let now = Utc::now();
    let new_bundle = permission_bundle::ActiveModel {
        id: ActiveValue::NotSet,
        machine_name: Set(data.machine_name.to_owned()),
        label: Set(label.to_owned()),
        description: Set(data.description.map(str::to_owned)),
        display_order: Set(data.display_order),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let result = transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            let bundle_id = permission_bundle::Entity::insert(new_bundle)
                .exec(txn)
                .await?
                .last_insert_id;
            insert_permissions(txn, bundle_id, keys, now).await?;
            let after = BundleState::read(txn, bundle_id).await?;
            let change = trail::bundle_change(None, Some(&after));
            trail::deliver(txn, Some(acting_user_id), change).await?;
            Ok(bundle_id)
        })
    })
    .await
    .map_err(flatten_txn_err);
    // Si otra petición ha ocupado el nombre técnico entretanto, lo detecta su índice único.
    match result {
        Err(AuthError::Database(err)) if err.is_unique_violation() => {
            Err(AuthError::BundleMachineNameTaken)
        }
        result => result,
    }
}

async fn insert_permissions(
    txn: &DatabaseTransaction,
    bundle_id: i32,
    keys: Vec<String>,
    now: DateTimeUtc,
) -> Result<(), DbErr> {
    if keys.is_empty() {
        return Ok(());
    }
    let rows = keys.into_iter().map(|key| bundle_permission::ActiveModel {
        bundle_id: Set(bundle_id),
        permission_key: Set(key),
        granted_at: Set(now),
    });
    bundle_permission::Entity::insert_many(rows)
        .exec_without_returning(txn)
        .await?;
    Ok(())
}

// **< update_bundle >******************************************************************************

pub(crate) struct BundleUpdateData<'a> {
    pub label: &'a str,
    pub description: Option<&'a str>,
    pub display_order: i32,
    pub permission_keys: &'a [String],
}

/// Modifica un bloque y reemplaza sus permisos, y recalcula los permisos efectivos de los roles
/// que lo incluyen. Lo que cambia se entrega a los auditores, como hecho por `acting_user_id`, en
/// la misma transacción; los permisos efectivos de los roles no, porque salen del historial del
/// bloque y del de cada rol.
///
/// Los permisos que se conservan mantienen su `granted_at`.
pub(crate) async fn update_bundle(
    bundle_id: i32,
    data: BundleUpdateData<'_>,
    acting_user_id: i32,
) -> Result<(), AuthError> {
    let label = validate_label(data.label, AuthError::InvalidBundleLabel)?.to_owned();
    let description = data.description.map(str::to_owned);
    let display_order = data.display_order;
    let keys = known_permission_keys(data.permission_keys)?;

    let now = Utc::now();
    let roles = transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            grants::lock(txn).await?;
            let before = BundleState::locked(txn, bundle_id).await?;
            permission_bundle::ActiveModel {
                id: Set(bundle_id),
                label: Set(label),
                description: Set(description),
                display_order: Set(display_order),
                updated_at: Set(now),
                ..Default::default()
            }
            .update(txn)
            .await?;

            let removed: Vec<String> = before
                .permissions()
                .iter()
                .filter(|key| !keys.contains(key))
                .cloned()
                .collect();
            let added: Vec<String> = keys
                .into_iter()
                .filter(|key| !before.permissions().contains(key))
                .collect();
            let changes_permissions = !removed.is_empty() || !added.is_empty();
            if !removed.is_empty() {
                bundle_permission::Entity::delete_many()
                    .filter(bundle_permission::Column::BundleId.eq(bundle_id))
                    .filter(bundle_permission::Column::PermissionKey.is_in(removed))
                    .exec(txn)
                    .await?;
            }
            insert_permissions(txn, bundle_id, added, now).await?;

            // Sólo si cambian sus permisos llega el cambio a los roles que lo incluyen.
            let roles: Vec<i32> = if changes_permissions {
                role_bundle::Entity::find()
                    .select_only()
                    .column(role_bundle::Column::RoleId)
                    .filter(role_bundle::Column::BundleId.eq(bundle_id))
                    .into_tuple()
                    .all(txn)
                    .await?
            } else {
                Vec::new()
            };
            grants::recompute(txn, &roles).await?;
            let after = BundleState::read(txn, bundle_id).await?;
            let change = trail::bundle_change(Some(&before), Some(&after));
            trail::deliver(txn, Some(acting_user_id), change).await?;
            Ok(roles)
        })
    })
    .await
    .map_err(flatten_txn_err)?;

    if roles.contains(&ANONYMOUS_ROLE_ID) {
        session::invalidate_anonymous_permissions();
    }
    Ok(())
}

// **< delete_bundle >******************************************************************************

/// Elimina un bloque que no esté incluido en ningún rol, y entrega a los auditores, como hecho por
/// `acting_user_id` en su misma transacción, el borrado con lo que tenía el bloque.
///
/// Toma antes el bloqueo común de los permisos (ver [`grants::lock()`]): así nadie incluye el
/// bloque en un rol mientras se comprueba que no lo está.
pub(crate) async fn delete_bundle(bundle_id: i32, acting_user_id: i32) -> Result<(), AuthError> {
    transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            grants::lock(txn).await?;
            let before = BundleState::locked(txn, bundle_id).await?;
            let role_count = role_bundle::Entity::find()
                .filter(role_bundle::Column::BundleId.eq(bundle_id))
                .count(txn)
                .await?;
            if role_count > 0 {
                return Err(AuthError::BundleInUse);
            }
            permission_bundle::Entity::delete_by_id(bundle_id)
                .exec(txn)
                .await?;
            let change = trail::bundle_change(Some(&before), None);
            trail::deliver(txn, Some(acting_user_id), change).await?;
            Ok(())
        })
    })
    .await
    .map_err(flatten_txn_err)
}
