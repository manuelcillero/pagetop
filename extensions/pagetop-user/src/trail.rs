//! Los cambios de las cuentas y de los roles para los auditores de la aplicación (ver
//! `pagetop_seaorm::db::audit`).
//!
//! Cada operación que escribe lee en su transacción lo que había, bloqueando antes la fila de la
//! cuenta o del rol (así dos operaciones simultáneas sobre la misma cuenta se suceden, y cada una
//! entrega lo que de verdad cambió), y lo que queda tras escribir, y entrega las diferencias antes
//! de confirmar. Las cuentas bloquean siempre primero su fila, antes que sus enlaces, sesiones o
//! identidades, para que todas las operaciones sigan el mismo orden; sólo bloquear una cuenta o
//! revocarle el acceso total bloquea antes, en orden, las filas de todos los administradores
//! activos, para contarlos (ver `user_admin::ensure_not_last_administrator()`). Lo que decide si
//! se puede hacer una operación con la cuenta (si es de administrador, si está vinculada a un
//! proveedor) se comprueba tras bloquearla, para que no cambie entretanto.
//!
//! Para modificar una fila, el bloqueo no espera por las claves ajenas que la referencian (en
//! PostgreSQL, ver `modify_lock()`); para borrar un rol, sí (ver `RoleState::locked_for_delete()`).
//! SQLite no bloquea filas: las transacciones que escriben toman al abrirse la escritura de toda
//! la base de datos (ver `pagetop_seaorm::db::begin_write()`).
//!
//! De una cuenta se auditan sus datos, su estado, `is_admin`, sus roles (por su nombre técnico) y
//! sus vínculos con proveedores; de su contraseña, sólo si la tiene y si cambia, nunca su *hash*.
//! No se auditan los inicios de sesión, las sesiones, los enlaces de un solo uso, el recuento de
//! intentos ni los instantes de acceso, que no son cambios de la cuenta. De un rol se auditan sus
//! datos y sus permisos.

use pagetop_seaorm::db::*;

use serde_json::{Map, Value as Json};

use crate::account::UserStatus;
use crate::entity::{role, role_permission, user, user_identity, user_role};
use crate::error::AuthError;
use crate::password::UNUSABLE_HASH;

/// Entidad de los cambios de las cuentas, su tabla.
pub(crate) const USERS: &str = "users";

/// Entidad de los cambios de los roles, su tabla.
pub(crate) const ROLES: &str = "roles";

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

/// Lo que se audita de una cuenta: sus columnas, sus roles y sus vínculos con proveedores.
pub(crate) struct UserState {
    model: user::Model,
    // Nombres técnicos de sus roles, en orden.
    roles: Vec<String>,
    // Por proveedor, `{"linked": <identificador externo>}` o `{"pending": <persona esperada>}`.
    identities: Map<String, Json>,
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
        Ok(UserState {
            model,
            roles,
            identities,
        })
    }

    /// Estado de la cuenta.
    pub(crate) fn status(&self) -> UserStatus {
        UserStatus::from_i16(self.model.status)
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
    ] {
        push(
            &mut fields,
            column,
            before.map_or(Json::Null, optional),
            optional(after),
        );
    }
    let status = |m: &user::Model| text(UserStatus::from_i16(m.status).as_str());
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

    if before.is_some() && fields.is_empty() {
        return None;
    }
    let action = match old.map(|m| UserStatus::from_i16(m.status)) {
        None => audit::AuditAction::Create,
        Some(before) => match (before, UserStatus::from_i16(new.status)) {
            (UserStatus::Blocked, UserStatus::Active) => audit::AuditAction::Reactivate,
            (before, UserStatus::Blocked) if before != UserStatus::Blocked => {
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

// **< Roles >**************************************************************************************

/// Lo que se audita de un rol: sus columnas y sus permisos.
pub(crate) struct RoleState {
    model: role::Model,
    // Claves de sus permisos, en orden.
    permissions: Vec<String>,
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
        Ok(RoleState { model, permissions })
    }

    /// El rol tal como está guardado.
    pub(crate) fn model(&self) -> &role::Model {
        &self.model
    }

    /// Claves de los permisos del rol, en orden.
    pub(crate) fn permissions(&self) -> &[String] {
        &self.permissions
    }
}

/// Cambio del rol de `before` (`None`, si es un alta) a `after` (`None`, si es un borrado), o
/// `None` si no cambia nada de lo que se audita. Un borrado entrega lo que tenía el rol.
pub(crate) fn role_change(
    before: Option<&RoleState>,
    after: Option<&RoleState>,
) -> Option<audit::Change> {
    let (action, current) = match (before, after) {
        (None, Some(after)) => (audit::AuditAction::Create, after),
        (Some(before), None) => (audit::AuditAction::Delete, before),
        (Some(_), Some(after)) => (audit::AuditAction::Update, after),
        (None, None) => return None,
    };
    let value = |state: Option<&RoleState>, f: fn(&RoleState) -> Json| state.map_or(Json::Null, f);
    let mut fields = Vec::new();
    // El nombre técnico no cambia: sólo en el alta y en el borrado.
    if action != audit::AuditAction::Update {
        push(
            &mut fields,
            "machine_name",
            value(before, |s| Json::String(s.model.machine_name.clone())),
            value(after, |s| Json::String(s.model.machine_name.clone())),
        );
    }
    push(
        &mut fields,
        "label",
        value(before, |s| Json::String(s.model.label.clone())),
        value(after, |s| Json::String(s.model.label.clone())),
    );
    push(
        &mut fields,
        "description",
        value(before, |s| optional(&s.model.description)),
        value(after, |s| optional(&s.model.description)),
    );
    push(
        &mut fields,
        "weight",
        value(before, |s| Json::from(s.model.weight)),
        value(after, |s| Json::from(s.model.weight)),
    );
    push(
        &mut fields,
        "permissions",
        value(before, |s| names(&s.permissions)),
        value(after, |s| names(&s.permissions)),
    );

    if action == audit::AuditAction::Update && fields.is_empty() {
        return None;
    }
    Some(
        audit::Change::new(ROLES, current.model.id.to_string(), action)
            .with_code(current.model.machine_name.clone())
            .with_fields(fields),
    )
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
