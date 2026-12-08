//! Permisos efectivos de los roles: los suyos más los de sus bloques de permisos.
//!
//! Se guardan ya calculados en `role_effective_permissions`, la tabla que consulta la sesión en
//! cada petición, para que los bloques no le añadan ningún coste. Toda escritura que cambia quién
//! tiene qué (los permisos o los bloques de un rol, los permisos de un bloque, borrar un rol o un
//! bloque) empieza su transacción con [`lock()`] y recalcula en ella los roles afectados con
//! [`recompute()`].

use pagetop_seaorm::db::*;

use crate::ANONYMOUS_ROLE_ID;
use crate::entity::{
    bundle_permission, role, role_bundle, role_effective_permission, role_permission,
};
use crate::trail::modify_lock;

/// Bloqueo común de las escrituras que cambian quién tiene qué, como primera sentencia de su
/// transacción.
///
/// Sin él, quitar un permiso de un bloque mientras otro administrador incluye ese bloque en un rol
/// dejaría el permiso en el rol: cada uno recalcularía con lo que había antes de que el otro
/// confirmara. Bloquea la fila de «anonymous», que siempre existe, antes que la del rol o la del
/// bloque que se escribe. Va antes que cualquier otra lectura porque MySQL, en `REPEATABLE READ`,
/// fija lo que ve la transacción en su primera lectura sin bloqueo: así ya ve lo que confirmó quien
/// tenía el bloqueo. SQLite no bloquea filas, pero sus escrituras ya se suceden (ver
/// [`begin_write()`]).
pub(crate) async fn lock(txn: &DatabaseTransaction) -> Result<(), DbErr> {
    role::Entity::find_by_id(ANONYMOUS_ROLE_ID)
        .select_only()
        .column(role::Column::Id)
        .lock(modify_lock(txn.get_database_backend()))
        .into_tuple::<i32>()
        .one(txn)
        .await?;
    Ok(())
}

/// Recalcula los permisos efectivos de los roles `role_ids`, con dos sentencias sea cual sea el
/// número de roles.
pub(crate) async fn recompute(txn: &DatabaseTransaction, role_ids: &[i32]) -> Result<(), DbErr> {
    if role_ids.is_empty() {
        return Ok(());
    }

    role_effective_permission::Entity::delete_many()
        .filter(role_effective_permission::Column::RoleId.is_in(role_ids.to_vec()))
        .exec(txn)
        .await?;

    let mut own = query::Query::select()
        .column((role_permission::Entity, role_permission::Column::RoleId))
        .column((
            role_permission::Entity,
            role_permission::Column::PermissionKey,
        ))
        .from(role_permission::Entity)
        .and_where(role_permission::Column::RoleId.is_in(role_ids.to_vec()))
        .to_owned();
    let bundled = query::Query::select()
        .column((role_bundle::Entity, role_bundle::Column::RoleId))
        .column((
            bundle_permission::Entity,
            bundle_permission::Column::PermissionKey,
        ))
        .from(role_bundle::Entity)
        .inner_join(
            bundle_permission::Entity,
            query::Expr::col((
                bundle_permission::Entity,
                bundle_permission::Column::BundleId,
            ))
            .equals((role_bundle::Entity, role_bundle::Column::BundleId)),
        )
        .and_where(role_bundle::Column::RoleId.is_in(role_ids.to_vec()))
        .to_owned();

    // `UNION` quita los permisos que un rol tiene por más de una vía.
    own.union(query::UnionType::Distinct, bundled);
    let insert = query::Query::insert()
        .into_table(role_effective_permission::Entity)
        .columns([
            role_effective_permission::Column::RoleId,
            role_effective_permission::Column::PermissionKey,
        ])
        .select_from(own)
        .map_err(|err| DbErr::Custom(err.to_string()))?
        .to_owned();
    txn.execute(txn.get_database_backend().build(&insert))
        .await?;
    Ok(())
}
