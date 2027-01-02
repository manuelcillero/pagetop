//! Los cambios de las cuentas, de los roles y de los bloques de permisos para los auditores de la
//! aplicación (ver `pagetop_seaorm::db::audit`).
//!
//! Cada operación que escribe lee en su transacción lo que había, bloqueando antes la fila de la
//! cuenta, del rol o del bloque (así dos operaciones simultáneas sobre la misma cuenta se suceden,
//! y cada una entrega lo que de verdad cambió), y lo que queda tras escribir, y entrega las
//! diferencias antes de confirmar. Las que cambian quién tiene qué permisos toman antes el bloqueo
//! común (ver `service::grants::lock()`). Las cuentas bloquean siempre primero su fila, antes que
//! sus enlaces, sesiones o identidades, para que todas las operaciones sigan el mismo orden; sólo
//! bloquear una cuenta o revocarle el acceso total bloquea antes, en orden, las filas de todos los
//! administradores activos, para contarlos (ver `user_admin::ensure_not_last_administrator()`). Lo
//! que decide si se puede hacer una operación con la cuenta (si es de administrador, si está
//! vinculada a un proveedor) se comprueba tras bloquearla, para que no cambie entretanto.
//!
//! Para modificar una fila, el bloqueo no espera por las claves ajenas que la referencian (en
//! PostgreSQL, ver `modify_lock()`); para borrar un rol, sí (ver `RoleState::locked_for_delete()`).
//! SQLite no bloquea filas: las transacciones que escriben toman al abrirse la escritura de toda
//! la base de datos (ver `pagetop_seaorm::db::begin_write()`).
//!
//! De una cuenta se auditan sus datos, su estado, `is_admin`, sus roles (por su nombre técnico),
//! sus vínculos con proveedores y las columnas de los campos de otras extensiones (ver `fields`);
//! de su contraseña y de su clave de firma, sólo si la tiene y si cambia, nunca su *hash*. No se
//! auditan los inicios de sesión, las sesiones, los enlaces de un solo uso, el recuento de intentos
//! (tampoco el de la clave de firma, ni que se desactive por ellos) ni los instantes de acceso, que
//! no son cambios de la cuenta. De un rol se auditan sus datos, sus permisos, sus
//! bloques de permisos (por su nombre técnico) y las columnas de los campos de otras extensiones
//! (ver `fields`); de un bloque, sus datos y sus permisos. Los permisos efectivos de cada rol no se
//! auditan: salen de los dos historiales.

use pagetop_seaorm::db::*;

use serde_json::{Map, Value as Json};

use crate::account;
use crate::actions::{RoleRecord, UserRecord};
use crate::entity::{
    bundle_permission, permission_bundle, role, role_bundle, role_permission, user, user_identity,
    user_role,
};
use crate::error::AuthError;
use crate::fields;
use crate::password::UNUSABLE_HASH;

/// Entidad de los cambios de las cuentas, su tabla.
pub(crate) const USERS: &str = "users";

/// Entidad de los cambios de los roles, su tabla.
pub(crate) const ROLES: &str = "roles";

/// Entidad de los cambios de los bloques de permisos, su tabla.
pub(crate) const BUNDLES: &str = "permission_bundles";

/// Entrega a los auditores el cambio `change`, si lo hay, como hecho por el usuario `user_id`.
pub(crate) async fn deliver(
    txn: &DatabaseTransaction,
    user_id: Option<i32>,
    change: Option<audit::Change>,
) -> Result<(), DbErr> {
    audit::deliver(txn, user_id, change.into_iter().collect()).await
}

/// Bloqueo de la fila de una cuenta o de un rol antes de modificarla. En PostgreSQL, `FOR NO KEY
/// UPDATE`, el que toma el propio `UPDATE` de una fila cuya clave no cambia: dos operaciones sobre
/// la misma fila se siguen sucediendo, pero no esperan por las claves ajenas que la referencian
/// (`FOR KEY SHARE`). Con `FOR UPDATE`, una pista de auditoría con clave ajena hacia quien actúa
/// interbloquea a dos administradores que se modifican a la vez el uno al otro. Sólo un cambio del
/// nombre o del email (columnas con índice único) vuelve a tomar `FOR UPDATE`, en el propio
/// `UPDATE`. MySQL no tiene nada equivalente, y SQLite no bloquea filas (ver
/// [`begin_write()`]).
pub(crate) fn modify_lock(backend: DbBackend) -> query::LockType {
    match backend {
        DbBackend::Postgres => query::LockType::NoKeyUpdate,
        _ => query::LockType::Update,
    }
}

// Un cambio de la columna `column`, si sus valores difieren.
fn push(fields: &mut Vec<audit::FieldChange>, column: &str, before: Json, after: Json) {
    if before != after {
        fields.push(audit::FieldChange::new(column, before, after));
    }
}

// Un texto opcional: `null` si no lo hay.
fn optional(value: &Option<String>) -> Json {
    value.clone().map_or(Json::Null, Json::String)
}

// Un conjunto de nombres: `null` si está vacío, como cualquier otra columna sin valor.
fn names(values: &[String]) -> Json {
    if values.is_empty() {
        Json::Null
    } else {
        Json::from(values.to_vec())
    }
}

// **< Cuentas >************************************************************************************

/// Lo que se audita de una cuenta: sus columnas, sus roles, sus vínculos con proveedores y las
/// columnas de los campos de otras extensiones.
pub(crate) struct UserState {
    model: user::Model,
    // Nombres técnicos de sus roles, en orden.
    roles: Vec<String>,
    // Por proveedor, `{"linked": <identificador externo>}` o `{"pending": <persona esperada>}`.
    identities: Map<String, Json>,
    // Columnas de los campos de otras extensiones (`prefijo.columna`), en el orden de sus campos en
    // el formulario.
    fields: Vec<(&'static str, Json)>,
}

impl UserState {
    /// Estado de la cuenta `user_id`, tras bloquear su fila para modificarla hasta el final de la
    /// transacción. Falla con [`AuthError::UserNotFound`] si no existe.
    pub(crate) async fn locked(
        txn: &DatabaseTransaction,
        user_id: i32,
    ) -> Result<UserState, AuthError> {
        let model = user::Entity::find_by_id(user_id)
            .lock(modify_lock(txn.get_database_backend()))
            .one(txn)
            .await?
            .ok_or(AuthError::UserNotFound)?;
        Ok(Self::of(txn, model).await?)
    }

    /// Estado de la cuenta `user_id` tras escribir en la transacción, que ya la tiene bloqueada o
    /// acaba de crearla.
    pub(crate) async fn read(
        txn: &DatabaseTransaction,
        user_id: i32,
    ) -> Result<UserState, AuthError> {
        let model = user::Entity::find_by_id(user_id)
            .one(txn)
            .await?
            .ok_or(AuthError::UserNotFound)?;
        Ok(Self::of(txn, model).await?)
    }

    async fn of(txn: &DatabaseTransaction, model: user::Model) -> Result<UserState, DbErr> {
        let roles: Vec<String> = role::Entity::find()
            .select_only()
            .column(role::Column::MachineName)
            .inner_join(user_role::Entity)
            .filter(user_role::Column::UserId.eq(model.id))
            .order_by(role::Column::MachineName, query::Order::Asc)
            .into_tuple()
            .all(txn)
            .await?;
        let mut identities = Map::new();
        for identity in user_identity::Entity::find()
            .filter(user_identity::Column::UserId.eq(model.id))
            .order_by(user_identity::Column::Provider, query::Order::Asc)
            .all(txn)
            .await?
        {
            let (state, value) = if identity.pending {
                ("pending", identity.expected_key)
            } else {
                ("linked", identity.external_id)
            };
            let mut entry = Map::new();
            entry.insert(state.to_owned(), optional(&value));
            identities.insert(identity.provider, Json::Object(entry));
        }
        let fields = fields::audited_columns(txn, &UserRecord::new(model.id)).await?;
        Ok(UserState {
            model,
            roles,
            identities,
            fields,
        })
    }

    /// Estado de la cuenta.
    pub(crate) fn status(&self) -> account::Status {
        account::Status::from_i16(self.model.status)
    }

    /// Si la cuenta es de administrador.
    pub(crate) fn is_admin(&self) -> bool {
        self.model.is_admin
    }

    /// Si la cuenta está vinculada a algún proveedor (no basta con que pueda vincularse).
    pub(crate) fn is_linked(&self) -> bool {
        self.identities
            .values()
            .any(|state| state.get("linked").is_some())
    }

    /// Si la cuenta tiene contraseña local.
    fn has_password(&self) -> bool {
        self.model.password_hash != UNUSABLE_HASH
    }

    fn identities(&self) -> Json {
        if self.identities.is_empty() {
            Json::Null
        } else {
            Json::Object(self.identities.clone())
        }
    }
}

// Un instante, en UTC y con la precisión de la columna (microsegundos), para que se distingan dos
// que caen en el mismo segundo.
fn instant(value: Option<DateTimeUtc>) -> Json {
    value.map_or(Json::Null, |at| {
        Json::String(at.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string())
    })
}

/// Cambio de la cuenta de `before` (`None`, si es un alta) a `after`, o `None` si no cambia nada
/// de lo que se audita. Pasar a bloqueada es una desactivación, y de bloqueada a activa, una
/// reactivación; el resto de cambios de estado (aprobar una cuenta, verificar su email) son
/// modificaciones.
pub(crate) fn user_change(before: Option<&UserState>, after: &UserState) -> Option<audit::Change> {
    let new = &after.model;
    let old = before.map(|state| &state.model);
    let mut fields = Vec::new();

    let text = |value: &str| Json::String(value.to_owned());
    push(
        &mut fields,
        "username",
        old.map_or(Json::Null, |m| text(&m.username)),
        text(&new.username),
    );
    push(
        &mut fields,
        "email",
        old.map_or(Json::Null, |m| text(&m.email)),
        text(&new.email),
    );
    push(
        &mut fields,
        "email_verified_at",
        old.map_or(Json::Null, |m| instant(m.email_verified_at)),
        instant(new.email_verified_at),
    );
    for (column, before, after) in [
        (
            "display_name",
            old.map(|m| &m.display_name),
            &new.display_name,
        ),
        ("about", old.map(|m| &m.about), &new.about),
        ("language", old.map(|m| &m.language), &new.language),
        ("timezone", old.map(|m| &m.timezone), &new.timezone),
        ("theme", old.map(|m| &m.theme), &new.theme),
        (
            "table_density",
            old.map(|m| &m.table_density),
            &new.table_density,
        ),
    ] {
        push(
            &mut fields,
            column,
            before.map_or(Json::Null, optional),
            optional(after),
        );
    }
    let status = |m: &user::Model| text(account::Status::from_i16(m.status).as_str());
    push(
        &mut fields,
        "status",
        old.map_or(Json::Null, status),
        status(new),
    );
    // Una cuenta nueva sin acceso total no lo entrega: es lo que se supone de ella.
    push(
        &mut fields,
        "is_admin",
        old.map_or(Json::Null, |m| Json::Bool(m.is_admin)),
        match old {
            None if !new.is_admin => Json::Null,
            _ => Json::Bool(new.is_admin),
        },
    );
    // De la contraseña, sólo si la había, si la hay y si cambia; nunca su *hash*.
    let had_password = before.is_some_and(UserState::has_password);
    if old.is_none_or(|m| m.password_hash != new.password_hash)
        && (had_password || after.has_password())
    {
        fields.push(audit::FieldChange::redacted(
            "password",
            had_password,
            after.has_password(),
        ));
    }
    // De la clave de firma, igual: sólo si la había, si la hay y si cambia.
    let had_code = old.is_some_and(|m| m.signing_code_hash.is_some());
    let has_code = new.signing_code_hash.is_some();
    if old.is_none_or(|m| m.signing_code_hash != new.signing_code_hash) && (had_code || has_code) {
        fields.push(audit::FieldChange::redacted(
            "signing_code",
            had_code,
            has_code,
        ));
    }
    push(
        &mut fields,
        "roles",
        before.map_or(Json::Null, |state| names(&state.roles)),
        names(&after.roles),
    );
    push(
        &mut fields,
        "identities",
        before.map_or(Json::Null, UserState::identities),
        after.identities(),
    );
    let extra = |state: Option<&UserState>| state.map(|state| state.fields.clone());
    for (column, before, after) in paired_columns(extra(before), extra(Some(after))) {
        push(&mut fields, column, before, after);
    }

    if before.is_some() && fields.is_empty() {
        return None;
    }
    let action = match old.map(|m| account::Status::from_i16(m.status)) {
        None => audit::AuditAction::Create,
        Some(before) => match (before, account::Status::from_i16(new.status)) {
            (account::Status::Blocked, account::Status::Active) => audit::AuditAction::Reactivate,
            (before, account::Status::Blocked) if before != account::Status::Blocked => {
                audit::AuditAction::Deactivate
            }
            _ => audit::AuditAction::Update,
        },
    };
    Some(
        audit::Change::new(USERS, new.id.to_string(), action)
            .with_code(new.username.clone())
            .with_fields(fields),
    )
}

// **< Roles y bloques de permisos >****************************************************************

/// Lo que se audita de un rol: sus columnas, sus permisos, sus bloques de permisos y las columnas
/// de los campos de otras extensiones.
pub(crate) struct RoleState {
    model: role::Model,
    // Claves de sus permisos, en orden.
    permissions: Vec<String>,
    // Nombres técnicos de sus bloques, en orden.
    bundles: Vec<String>,
    // Columnas de los campos de otras extensiones (`prefijo.columna`), en el orden de sus campos
    // en el formulario.
    fields: Vec<(&'static str, Json)>,
}

impl RoleState {
    /// Estado del rol `role_id`, tras bloquear su fila para modificarla hasta el final de la
    /// transacción. Falla con [`AuthError::RoleNotFound`] si no existe.
    pub(crate) async fn locked(
        txn: &DatabaseTransaction,
        role_id: i32,
    ) -> Result<RoleState, AuthError> {
        let lock = modify_lock(txn.get_database_backend());
        Self::locked_with(txn, role_id, lock).await
    }

    /// Como [`locked()`](Self::locked), pero para borrar el rol: el bloqueo espera también por las
    /// claves ajenas que lo referencian, así que una asignación simultánea del rol termina antes
    /// de que se cuenten sus usuarios, o espera al borrado y después falla.
    pub(crate) async fn locked_for_delete(
        txn: &DatabaseTransaction,
        role_id: i32,
    ) -> Result<RoleState, AuthError> {
        Self::locked_with(txn, role_id, query::LockType::Update).await
    }

    async fn locked_with(
        txn: &DatabaseTransaction,
        role_id: i32,
        lock: query::LockType,
    ) -> Result<RoleState, AuthError> {
        let model = role::Entity::find_by_id(role_id)
            .lock(lock)
            .one(txn)
            .await?
            .ok_or(AuthError::RoleNotFound)?;
        Ok(Self::of(txn, model).await?)
    }

    /// Estado del rol `role_id` tras escribir en la transacción, que ya lo tiene bloqueado o acaba
    /// de crearlo.
    pub(crate) async fn read(
        txn: &DatabaseTransaction,
        role_id: i32,
    ) -> Result<RoleState, AuthError> {
        let model = role::Entity::find_by_id(role_id)
            .one(txn)
            .await?
            .ok_or(AuthError::RoleNotFound)?;
        Ok(Self::of(txn, model).await?)
    }

    async fn of(txn: &DatabaseTransaction, model: role::Model) -> Result<RoleState, DbErr> {
        let permissions: Vec<String> = role_permission::Entity::find()
            .select_only()
            .column(role_permission::Column::PermissionKey)
            .filter(role_permission::Column::RoleId.eq(model.id))
            .order_by(role_permission::Column::PermissionKey, query::Order::Asc)
            .into_tuple()
            .all(txn)
            .await?;
        let bundles: Vec<String> = permission_bundle::Entity::find()
            .select_only()
            .column(permission_bundle::Column::MachineName)
            .inner_join(role_bundle::Entity)
            .filter(role_bundle::Column::RoleId.eq(model.id))
            .order_by(permission_bundle::Column::MachineName, query::Order::Asc)
            .into_tuple()
            .all(txn)
            .await?;
        let fields = fields::audited_columns(txn, &RoleRecord::new(model.id)).await?;
        Ok(RoleState {
            model,
            permissions,
            bundles,
            fields,
        })
    }

    /// El rol tal como está guardado.
    pub(crate) fn model(&self) -> &role::Model {
        &self.model
    }

    /// Claves de los permisos propios del rol, en orden.
    pub(crate) fn permissions(&self) -> &[String] {
        &self.permissions
    }

    // Columnas que se auditan, en el orden en que se entregan.
    fn columns(&self) -> Columns {
        let model = &self.model;
        let mut columns: Columns = [
            ("machine_name", Json::String(model.machine_name.clone())),
            ("label", Json::String(model.label.clone())),
            ("description", optional(&model.description)),
            ("display_order", Json::from(model.display_order)),
            ("permissions", names(&self.permissions)),
            ("bundles", names(&self.bundles)),
        ]
        .into();
        columns.extend(self.fields.iter().cloned());
        columns
    }
}

/// Cambio del rol de `before` (`None`, si es un alta) a `after` (`None`, si es un borrado), o
/// `None` si no cambia nada de lo que se audita. Un borrado entrega lo que tenía el rol.
pub(crate) fn role_change(
    before: Option<&RoleState>,
    after: Option<&RoleState>,
) -> Option<audit::Change> {
    let (id, code) = match (before, after) {
        (_, Some(state)) | (Some(state), None) => (state.model.id, &state.model.machine_name),
        (None, None) => return None,
    };
    record_change(
        ROLES,
        id,
        code,
        before.map(RoleState::columns),
        after.map(RoleState::columns),
    )
}

/// Lo que se audita de un bloque de permisos: sus columnas y sus permisos.
pub(crate) struct BundleState {
    model: permission_bundle::Model,
    // Claves de sus permisos, en orden.
    permissions: Vec<String>,
}

impl BundleState {
    /// Estado del bloque `bundle_id`, tras bloquear su fila hasta el final de la transacción.
    /// Falla con [`AuthError::BundleNotFound`] si no existe.
    pub(crate) async fn locked(
        txn: &DatabaseTransaction,
        bundle_id: i32,
    ) -> Result<BundleState, AuthError> {
        let model = permission_bundle::Entity::find_by_id(bundle_id)
            .lock(modify_lock(txn.get_database_backend()))
            .one(txn)
            .await?
            .ok_or(AuthError::BundleNotFound)?;
        Ok(Self::of(txn, model).await?)
    }

    /// Estado del bloque `bundle_id` tras escribir en la transacción, que ya lo tiene bloqueado o
    /// acaba de crearlo.
    pub(crate) async fn read(
        txn: &DatabaseTransaction,
        bundle_id: i32,
    ) -> Result<BundleState, AuthError> {
        let model = permission_bundle::Entity::find_by_id(bundle_id)
            .one(txn)
            .await?
            .ok_or(AuthError::BundleNotFound)?;
        Ok(Self::of(txn, model).await?)
    }

    async fn of(
        txn: &DatabaseTransaction,
        model: permission_bundle::Model,
    ) -> Result<BundleState, DbErr> {
        let permissions: Vec<String> = bundle_permission::Entity::find()
            .select_only()
            .column(bundle_permission::Column::PermissionKey)
            .filter(bundle_permission::Column::BundleId.eq(model.id))
            .order_by(bundle_permission::Column::PermissionKey, query::Order::Asc)
            .into_tuple()
            .all(txn)
            .await?;
        Ok(BundleState { model, permissions })
    }

    /// Claves de los permisos del bloque, en orden.
    pub(crate) fn permissions(&self) -> &[String] {
        &self.permissions
    }

    // Columnas que se auditan, en el orden en que se entregan.
    fn columns(&self) -> Columns {
        let model = &self.model;
        [
            ("machine_name", Json::String(model.machine_name.clone())),
            ("label", Json::String(model.label.clone())),
            ("description", optional(&model.description)),
            ("display_order", Json::from(model.display_order)),
            ("permissions", names(&self.permissions)),
        ]
        .into()
    }
}

/// Cambio del bloque de `before` (`None`, si es un alta) a `after` (`None`, si es un borrado), o
/// `None` si no cambia nada de lo que se audita. Un borrado entrega lo que tenía el bloque.
pub(crate) fn bundle_change(
    before: Option<&BundleState>,
    after: Option<&BundleState>,
) -> Option<audit::Change> {
    let (id, code) = match (before, after) {
        (_, Some(state)) | (Some(state), None) => (state.model.id, &state.model.machine_name),
        (None, None) => return None,
    };
    record_change(
        BUNDLES,
        id,
        code,
        before.map(BundleState::columns),
        after.map(BundleState::columns),
    )
}

// Columnas auditadas de un rol o de un bloque, con su valor.
type Columns = Vec<(&'static str, Json)>;

// Cambio del registro `id` de `entity`, con su nombre técnico `code`, de las columnas `before`
// (`None`, si es un alta) a `after` (`None`, si es un borrado), emparejadas por su nombre (ver
// `paired_columns()`). El nombre técnico no cambia, así que sólo se entrega en el alta y en el
// borrado.
fn record_change(
    entity: &'static str,
    id: i32,
    code: &str,
    before: Option<Columns>,
    after: Option<Columns>,
) -> Option<audit::Change> {
    let action = match (&before, &after) {
        (None, Some(_)) => audit::AuditAction::Create,
        (Some(_), None) => audit::AuditAction::Delete,
        _ => audit::AuditAction::Update,
    };
    let mut fields = Vec::new();
    for (column, before, after) in paired_columns(before, after) {
        if column == "machine_name" && action == audit::AuditAction::Update {
            continue;
        }
        push(&mut fields, column, before, after);
    }

    if action == audit::AuditAction::Update && fields.is_empty() {
        return None;
    }
    Some(
        audit::Change::new(entity, id.to_string(), action)
            .with_code(code.to_owned())
            .with_fields(fields),
    )
}

// Las columnas de `before` y de `after` emparejadas por su nombre, con su valor antes y después:
// las de `before` en su orden, y después las que sólo están en `after`. Una que falta en una de las
// dos listas (o la lista entera, en un alta o un borrado) vale `null` en ella: las de los campos de
// otras extensiones no tienen por qué estar siempre, y un cambio suyo nunca se pierde.
fn paired_columns(
    before: Option<Columns>,
    after: Option<Columns>,
) -> Vec<(&'static str, Json, Json)> {
    let value = |state: &Option<Columns>, column: &str| {
        state
            .iter()
            .flatten()
            .find(|(name, _)| *name == column)
            .map_or(Json::Null, |(_, value)| value.clone())
    };
    let mut columns: Vec<&'static str> = Vec::new();
    for (column, _) in before.iter().flatten().chain(after.iter().flatten()) {
        if !columns.contains(column) {
            columns.push(*column);
        }
    }
    columns
        .into_iter()
        .map(|column| (column, value(&before, column), value(&after, column)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // The SQL that locks a row of `users` to modify it, for `backend`.
    fn modify_lock_sql(backend: DbBackend) -> String {
        let select = user::Entity::find_by_id(1).lock(modify_lock(backend));
        sea_orm::QueryTrait::build(&select, backend).to_string()
    }

    #[test]
    fn modifications_do_not_wait_for_foreign_keys_in_postgresql() {
        assert!(modify_lock_sql(DbBackend::Postgres).ends_with("FOR NO KEY UPDATE"));
        // MySQL has no such lock: the clause would be a syntax error there.
        assert!(modify_lock_sql(DbBackend::MySql).ends_with("FOR UPDATE"));
        assert!(!modify_lock_sql(DbBackend::MySql).contains("KEY"));
    }
}
