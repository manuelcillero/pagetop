//! Contraseñas: su *hash* con Argon2id y su confirmación.
//!
//! [`confirm_password()`] comprueba la contraseña de una cuenta antes de una operación delicada.

use pagetop::prelude::*;

use argon2::{
    Argon2, ParamsBuilder, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::SaltString,
};
use rand_core::OsRng;

use std::sync::LazyLock;

use crate::account;
use crate::config;
use crate::error::AuthError;

// Lo que se guarda como contraseña de una cuenta sin contraseña local (las que gestiona un
// proveedor de autenticación). No es un *hash* PHC válido, así que `verify_password()` siempre
// devuelve `false`; y nunca se recalcula, porque `needs_rehash()` sólo se consulta tras verificar
// la contraseña.
pub(crate) const UNUSABLE_HASH: &str = "!external";

/// Genera el hash PHC de una contraseña usando Argon2id con los parámetros configurados.
pub fn hash_password(plain: &str) -> Result<String, AuthError> {
    let params = ParamsBuilder::new()
        .m_cost(config::SETTINGS.password.argon2_m_cost)
        .t_cost(config::SETTINGS.password.argon2_t_cost)
        .p_cost(config::SETTINGS.password.argon2_p_cost)
        .build()
        .map_err(|e| AuthError::PasswordHash(e.to_string()))?;

    let argon2 = Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let salt = SaltString::generate(&mut OsRng);
    argon2
        .hash_password(plain.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AuthError::PasswordHash(e.to_string()))
}

/// Verifica que `plain` corresponde al hash PHC almacenado.
///
/// Devuelve `false` si el hash está malformado o la contraseña no coincide.
pub fn verify_password(plain: &str, phc: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc) else {
        return false;
    };
    Argon2::default()
        .verify_password(plain.as_bytes(), &parsed)
        .is_ok()
}

// Versiones de `hash_password()` y `verify_password()` para las peticiones: el cálculo se hace en
// el *pool* de hilos bloqueantes de Tokio. Con los costes por defecto tarda decenas de
// milisegundos, que retendrían un hilo del *runtime* asíncrono y retrasarían las demás peticiones
// (p. ej. durante un intento de fuerza bruta contra el inicio de sesión).
//
// La copia de la contraseña que viaja al hilo va en un `SecretStr`, que la borra al terminar.
pub(crate) async fn hash_password_async(plain: &str) -> Result<String, AuthError> {
    let plain = util::SecretStr::new(plain);
    tokio::task::spawn_blocking(move || hash_password(plain.expose()))
        .await
        .map_err(|err| AuthError::PasswordHash(err.to_string()))?
}

pub(crate) async fn verify_password_async(plain: &str, phc: &str) -> bool {
    let (plain, phc) = (util::SecretStr::new(plain), phc.to_owned());
    tokio::task::spawn_blocking(move || verify_password(plain.expose(), &phc))
        .await
        .unwrap_or(false)
}

// Verifica la contraseña contra un *hash* que no corresponde a ninguna cuenta. Cuando no existe la
// cuenta, iguala el tiempo de respuesta al de una contraseña errónea: si no, la diferencia
// revelaría qué cuentas existen.
pub(crate) async fn verify_password_without_account(plain: &str) {
    static DUMMY_HASH: LazyLock<String> =
        LazyLock::new(|| hash_password("pagetop-user-dummy-password").unwrap_or_default());
    verify_password_async(plain, DUMMY_HASH.as_str()).await;
}

/// Comprueba que `password` es la contraseña de la cuenta `user_id`.
///
/// Sirve para que su titular confirme una operación delicada (p. ej. firmar un documento) aunque ya
/// tenga la sesión iniciada.
///
/// Se comprueba como al cambiar la contraseña o el email desde el perfil: con el proveedor de
/// autenticación que gestiona la cuenta, si lo hay
/// ([`AuthProvider::reauthenticate()`](crate::provider::AuthProvider::reauthenticate)), y si no con
/// su contraseña local. Los fallos cuentan para el bloqueo por intentos fallidos
/// ([`max_failed_logins`](crate::config::UserSettings::max_failed_logins)), como los del inicio de
/// sesión, y el propio intento cuenta mientras se comprueba, así que quien tenga una sesión robada
/// no puede probar contraseñas sin límite, tampoco a la vez; un acierto no pone a cero el recuento
/// de fallos. Sólo confirma una cuenta activa; como al iniciar sesión, que no lo está sólo se
/// revela con la contraseña correcta.
///
/// Anota cada intento en la cuenta con su propia conexión a la base de datos, así que se llama
/// antes de abrir la transacción de la operación que confirma, no dentro: si esa transacción tiene
/// bloqueada la cuenta (con SQLite, basta con que esté abierta), la anotación se quedaría esperando
/// a que terminara, y no terminaría mientras tanto.
///
/// Falla con [`AuthError::InvalidCredentials`] si la contraseña no es correcta,
/// [`AuthError::AccountLocked`] si la cuenta está bloqueada por intentos fallidos (o sus fallos
/// recientes y los intentos en curso ya suman el máximo), [`AuthError::AccountBlocked`],
/// [`AuthError::AccountPending`] o [`AuthError::AccountAwaitingApproval`] si no está activa,
/// [`AuthError::ExternalUnavailable`] si el proveedor no responde y [`AuthError::UserNotFound`] si
/// la cuenta no existe.
pub async fn confirm_password(user_id: i32, password: &util::SecretStr) -> Result<(), AuthError> {
    let user = crate::auth::checked_user(user_id, password).await?;
    match account::Status::from_i16(user.status) {
        account::Status::Active => Ok(()),
        account::Status::Blocked => Err(AuthError::AccountBlocked),
        account::Status::Pending => Err(AuthError::AccountPending),
        account::Status::AwaitingApproval => Err(AuthError::AccountAwaitingApproval),
    }
}

/// Indica si el hash necesita actualizarse.
///
/// No es de Argon2id o se cifró con otros parámetros de coste que los configurados.
pub fn needs_rehash(phc: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc) else {
        return true;
    };
    let cost = |name: &str| parsed.params.get_decimal(name);
    let password = &config::SETTINGS.password;
    parsed.algorithm != argon2::Algorithm::Argon2id.ident()
        || cost("m") != Some(password.argon2_m_cost)
        || cost("t") != Some(password.argon2_t_cost)
        || cost("p") != Some(password.argon2_p_cost)
}

/// Valida la longitud mínima, en caracteres, y devuelve error si no se cumple.
pub fn validate_strength(plain: &str) -> Result<(), AuthError> {
    let min = config::SETTINGS.password.min_length;
    if plain.chars().count() < min {
        Err(AuthError::PasswordTooShort(min))
    } else {
        Ok(())
    }
}

/// Comprueba que `password` y `confirm_password` coinciden.
pub fn passwords_match(password: &str, confirm_password: &str) -> Result<(), AuthError> {
    if password == confirm_password {
        Ok(())
    } else {
        Err(AuthError::PasswordMismatch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[pagetop::test]
    async fn the_unusable_hash_never_verifies() {
        assert!(PasswordHash::new(UNUSABLE_HASH).is_err());
        assert!(!verify_password("", UNUSABLE_HASH));
        assert!(!verify_password("!external", UNUSABLE_HASH));
    }
}
