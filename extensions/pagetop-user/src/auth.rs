//! Lógica de autenticación: login, logout, registro, cambio y restablecimiento de contraseña,
//! cambio y verificación de email, semilla inicial.

use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use crate::account;
use crate::config;
use crate::entity::{role_permission, user, user_identity};
use crate::error::AuthError;
use crate::identity::{self, Email, Username};
use crate::password;
use crate::permission::UserPermission;
use crate::provider::{
    self, AuthProvider, LoginAttempt, LoginVia, ProviderOutcome, ReauthOutcome, Source, UserRef,
};
use crate::service::grants;
use crate::service::user_admin::{
    ensure_email_available, ensure_username_available, find_user, taken_on_conflict,
};
use crate::session;
use crate::throttle;
use crate::token::{self, TokenKind};
use crate::trail::{self, UserState};

use std::net::IpAddr;
use std::sync::{Mutex, PoisonError};

// **< login >**************************************************************************************

// Topes de lo que se teclea para iniciar sesión. Más allá no hay ninguna cuenta posible (un email
// tiene como mucho 254 caracteres), y una contraseña enorme sólo serviría para hacer trabajar a
// Argon2 o al proveedor externo.
const MAX_IDENTIFIER_CHARS: usize = 255;
const MAX_PASSWORD_BYTES: usize = 1024;

// Plazo para `AuthProvider::after_login()`: su trabajo no debe retrasar el inicio de sesión.
const AFTER_LOGIN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Si lo tecleado puede ser una credencial: un identificador de hasta 255 caracteres sin
/// caracteres de control y una contraseña de hasta 1024 bytes sin NUL. Si no, se rechaza sin
/// consultar ninguna fuente.
pub(crate) fn acceptable_credentials(identifier: &str, password: &util::SecretStr) -> bool {
    identifier.chars().count() <= MAX_IDENTIFIER_CHARS
        && !identifier.chars().any(char::is_control)
        && acceptable_password(password)
}

// Si lo tecleado puede ser una contraseña: hasta 1024 bytes y sin NUL.
fn acceptable_password(password: &util::SecretStr) -> bool {
    password.len() <= MAX_PASSWORD_BYTES && !password.expose().contains('\0')
}

/// Sesión creada por [`login()`].
pub(crate) struct NewSession {
    /// Identificador de la sesión, para la *cookie*.
    pub(crate) sid: String,
    /// Si se ha aplicado «Recuérdame»: se pidió y la fuente que autenticó lo admite.
    pub(crate) remember: bool,
    /// La cuenta que ha entrado, leída al anotar su acceso.
    pub(crate) user: user::Model,
}

/// Comprueba las credenciales con las fuentes de
/// [`[user.login] sources`](crate::config::LoginSettings::sources) y, si alguna las acepta, crea
/// una sesión.
///
/// Acepta nombre de usuario o email como identificador. Las fuentes se prueban en orden: la
/// contraseña local (`"local"`) y los proveedores de autenticación activos; una cuenta vinculada a
/// un proveedor sólo se prueba con él. El primer acierto decide la cuenta, y entonces se comprueban
/// **su** bloqueo por intentos fallidos y **su** estado. Antes de probar ninguna fuente, el intento
/// se anota en la cuenta de lo tecleado, si la hay; si no, un proveedor lo anota en la cuenta que
/// reconozca antes de comprobar la contraseña
/// ([`LoginAttempt::count_against()`](provider::LoginAttempt::count_against)). Si la cuenta está
/// bloqueada, o ya tiene anotado el máximo de intentos (sus fallos recientes y los intentos en
/// curso), se rechaza sin comprobar la contraseña ([`AuthError::AccountLocked`]). Si ninguna
/// fuente acierta, el intento se queda como un fallo; si un proveedor no ha respondido, sólo cuando
/// otra fuente ha rechazado la contraseña. En cualquier otro caso, también si se interrumpe, el
/// intento se retira.
///
/// Sólo con la contraseña correcta se informa de que la cuenta está bloqueada
/// ([`AuthError::AccountBlocked`]), pendiente de verificar ([`AuthError::AccountPending`]) o de
/// aprobar ([`AuthError::AccountAwaitingApproval`]), o de que un proveedor deniega el acceso
/// ([`AuthError::ExternalRejected`]): sin ella, cualquiera sabría así qué cuentas existen y en qué
/// estado están. Por lo mismo, sin cuenta la contraseña se comprueba igual (si ninguna fuente lo ha
/// hecho, contra un *hash* de relleno), para que tarde casi lo mismo que una errónea (sólo le
/// faltan las dos escrituras del intento en la cuenta), y si un proveedor no está disponible se
/// responde [`AuthError::ExternalUnavailable`] exista o no la cuenta.
pub(crate) async fn login(
    identifier: &str,
    password: &util::SecretStr,
    remember: bool,
    client_ip: Option<IpAddr>,
) -> Result<NewSession, AuthError> {
    if !acceptable_credentials(identifier, password) {
        return Err(AuthError::InvalidCredentials);
    }
    let now = Utc::now();

    // Un nombre de usuario nunca contiene `@`, así que la entrada sólo puede ser uno de los dos.
    let filter = if identifier.contains('@') {
        user::Column::EmailKey.eq(identity::email_key(identifier))
    } else {
        user::Column::UsernameKey.eq(identity::username_key(identifier))
    };
    let local_model = user::Entity::find().filter(filter).one(dbconn()).await?;
    let mut pending = Mutex::new(match &local_model {
        Some(model) if model.locked_until.is_some_and(|until| until > now) => {
            return Err(AuthError::AccountLocked);
        }
        Some(model) => PendingAttempt::start(model.id).await?,
        None => PendingAttempt::none(),
    });
    let result = sign_in(
        identifier,
        password,
        remember,
        client_ip,
        now,
        local_model,
        &mut pending,
    )
    .await;
    pending
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
        .withdraw()
        .await;
    result
}

// Lo que sigue en `login()` a anotar el intento en la cuenta de lo tecleado: prueba las fuentes y,
// si alguna acierta, comprueba la cuenta y abre la sesión. Sin cuenta de lo tecleado, un proveedor
// puede anotarlo en la que reconozca (`LoginAttempt::count_against()`). El intento se queda como
// fallo si ninguna fuente acierta, y deja de estar en curso si entra su cuenta (su recuento vuelve
// a cero); si no, lo retira `login()`.
async fn sign_in(
    identifier: &str,
    password: &util::SecretStr,
    remember: bool,
    client_ip: Option<IpAddr>,
    now: DateTime<Utc>,
    local_model: Option<user::Model>,
    pending: &mut Mutex<PendingAttempt>,
) -> Result<NewSession, AuthError> {
    let local = local_model.as_ref().map(UserRef::from);
    let has_providers = provider::active_providers().next().is_some();
    let linked = match &local {
        Some(user) if has_providers => provider::linked_providers(user.id()).await?,
        _ => Vec::new(),
    };

    let fallback = config::SETTINGS.login.local_fallback;
    let mut released = false;
    if let Some(user) = local
        .as_ref()
        .filter(|_| provider::needs_release_check(fallback, local.as_ref()))
    {
        for p in provider::active_providers() {
            if p.releases(user).await {
                released = true;
                break;
            }
        }
    }
    let chain = provider::login_chain(
        provider::active_sources(),
        fallback,
        local.as_ref(),
        released,
    );

    let attempt = LoginAttempt::new(identifier, password, local.as_ref(), client_ip, &*pending);
    let mut password_checked = false;
    // Si alguna fuente ha comprobado la contraseña y no era la correcta. Una cuenta sin contraseña
    // local (la de un proveedor) no da ninguna por incorrecta con `"local"`: así, si el proveedor
    // no responde, sus intentos no cuentan para el bloqueo de la cuenta.
    let mut wrong_password = false;
    let mut unavailable = false;
    let mut success = None;
    for source in chain {
        match source {
            Source::Local => {
                let Some(model) = &local_model else {
                    continue;
                };
                // Sin contraseña local no se calcula Argon2: no cuenta como comprobada, para que
                // tarde lo mismo que una cuenta inexistente.
                let usable = model.password_hash != password::UNUSABLE_HASH;
                password_checked |= usable;
                if password::verify_password_async(password.expose(), &model.password_hash).await {
                    success = Some((model.id, None));
                    break;
                }
                wrong_password |= usable;
            }
            Source::Provider(p) => {
                if !linked.is_empty() && !linked.iter().any(|id| id == p.id()) {
                    continue;
                }
                password_checked = true;
                let outcome = p.authenticate(&attempt).await;
                // Sin anotar el intento en la cuenta que reconoce, el proveedor no debía comprobar
                // nada: diga lo que diga, no se revela si la contraseña era la correcta.
                if attempt.is_refused() {
                    return Err(AuthError::AccountLocked);
                }
                match outcome {
                    ProviderOutcome::NotFound => {}
                    ProviderOutcome::InvalidCredentials => wrong_password = true,
                    ProviderOutcome::Unavailable => unavailable = true,
                    ProviderOutcome::Rejected(reason) => {
                        return Err(AuthError::ExternalRejected(reason));
                    }
                    ProviderOutcome::Authenticated { user_id } => {
                        success = Some((user_id, Some(p)));
                        break;
                    }
                }
            }
        }
    }

    let pending = pending.get_mut().unwrap_or_else(PoisonError::into_inner);
    let Some((user_id, via)) = success else {
        // Con un proveedor que no responde, sólo cuenta si otra fuente la ha rechazado.
        if wrong_password || !unavailable {
            pending.fail().await?;
        }
        if !password_checked {
            password::verify_password_without_account(password.expose()).await;
        }
        return Err(if unavailable {
            AuthError::ExternalUnavailable
        } else {
            AuthError::InvalidCredentials
        });
    };

    // La cuenta que ha resultado, que con un proveedor puede no ser la de lo tecleado, o haber
    // cambiado al resolverla: se comprueban su bloqueo y su estado, no los de otra.
    let user_model = match (via, local_model) {
        (None, Some(model)) => model,
        _ => user::Entity::find_by_id(user_id)
            .one(dbconn())
            .await?
            .ok_or(AuthError::UserNotFound)?,
    };
    if user_model.locked_until.is_some_and(|until| until > now) {
        return Err(AuthError::AccountLocked);
    }
    match account::Status::from_i16(user_model.status) {
        account::Status::Blocked => return Err(AuthError::AccountBlocked),
        account::Status::Pending => return Err(AuthError::AccountPending),
        account::Status::AwaitingApproval => return Err(AuthError::AccountAwaitingApproval),
        account::Status::Active => {}
    }

    // Último acceso y recuento de fallos a cero. La contraseña local sólo se vuelve a cifrar si se
    // ha usado: es la única ocasión en que se conoce.
    let needs_rehash = via.is_none() && password::needs_rehash(&user_model.password_hash);
    let mut active = user_model.into_active_model();
    active.last_login_at = Set(Some(now));
    active.last_access_at = Set(Some(now));
    active.failed_login_count = Set(0);
    active.failed_login_at = Set(None);
    active.locked_until = Set(None);
    if needs_rehash {
        active.password_hash = Set(password::hash_password_async(password.expose()).await?);
    }
    let user = active.update(dbconn()).await?;
    if pending.is_counted_in(user_id) {
        pending.succeed();
    }

    let remember = remember && via.is_none_or(|p| p.allows_remember());
    let sid = session::create_session(user_id, remember)
        .await
        .map_err(AuthError::Database)?;

    if has_providers {
        let (providers, login_via): (Vec<&'static dyn AuthProvider>, _) = match via {
            Some(p) => (vec![p], LoginVia::Provider),
            None => (
                provider::active_providers()
                    .filter(|p| linked.iter().any(|id| id == p.id()))
                    .collect(),
                LoginVia::Local,
            ),
        };
        for p in providers {
            if tokio::time::timeout(AFTER_LOGIN_TIMEOUT, p.after_login(user_id, login_via))
                .await
                .is_err()
            {
                trace::warn!(
                    "Provider \"{}\" took too long after the login of user {user_id}",
                    p.id()
                );
            }
        }
        // La sesión ya está creada: un fallo aquí no debe impedir el inicio de sesión.
        if let Err(err) = user_identity::Entity::update_many()
            .col_expr(user_identity::Column::LastLoginAt, query::Expr::value(now))
            .filter(user_identity::Column::UserId.eq(user_id))
            .filter(user_identity::Column::Pending.eq(false))
            .exec(dbconn())
            .await
        {
            trace::error!("Cannot record the login of user {user_id} in its identities: {err}");
        }
    }

    Ok(NewSession {
        sid,
        remember,
        user,
    })
}

// **< logout >*************************************************************************************

/// Destruye la sesión indicada.
pub async fn logout(sid: &str) -> Result<(), AuthError> {
    session::destroy_session(sid)
        .await
        .map_err(AuthError::Database)
}

// **< register >***********************************************************************************

/// Registra un nuevo usuario. Devuelve el `user_id` asignado.
///
/// Valida: username según la política de identidad y email (ver
/// [`IdentityPolicy`](crate::config::IdentityPolicy)), longitud de contraseña, coincidencia de
/// confirmación, y que ni el username (o uno que se confunda con él) ni el email estén en uso.
///
/// El alta se entrega a los auditores en su misma transacción, como hecha por la propia cuenta.
pub async fn register(
    username: &str,
    email: &str,
    plain_password: &str,
    confirm_password: &str,
) -> Result<i32, AuthError> {
    let username = identity::username(username, config::SETTINGS.identity_policy, None)?;
    let email = identity::email(email)?;
    password::validate_strength(plain_password)?;
    password::passwords_match(plain_password, confirm_password)?;
    ensure_username_available(dbconn(), &username, None).await?;
    ensure_email_available(dbconn(), &email, None).await?;

    let hash = password::hash_password_async(plain_password).await?;
    let now = Utc::now();
    let status = if config::SETTINGS.require_email_verification {
        account::Status::Pending
    } else {
        account::Status::Active
    };

    let mut new_user = user::ActiveModel {
        id: ActiveValue::NotSet,
        email_verified_at: Set(None),
        password_hash: Set(hash),
        status: Set(status.as_i16()),
        language: Set(None),
        timezone: Set(None),
        theme: Set(None),
        display_name: Set(None),
        about: Set(None),
        last_login_at: Set(None),
        last_access_at: Set(None),
        failed_login_count: Set(0),
        locked_until: Set(None),
        is_admin: Set(false),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    };
    username.set_on(&mut new_user);
    email.set_on(&mut new_user);
    let result = transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            let user_id = user::Entity::insert(new_user)
                .exec(txn)
                .await?
                .last_insert_id;
            let after = UserState::read(txn, user_id).await?;
            trail::deliver(txn, Some(user_id), trail::user_change(None, &after)).await?;
            Ok(user_id)
        })
    })
    .await
    .map_err(flatten_txn_err);
    match result {
        Err(err) => Err(taken_on_conflict(dbconn(), err, Some(&username), &email, None).await),
        ok => ok,
    }
}

// **< change_own_password >************************************************************************

/// Cambia la contraseña del propio usuario tras comprobar la actual, y cierra el resto de sus
/// sesiones abiertas conservando la indicada en `current_sid` (la de quien hace el cambio). Anula
/// los enlaces de recuperación que tuviera sin usar. Todo en una sola transacción, en la que se
/// entrega el cambio a los auditores: si algo falla, la contraseña no cambia. Devuelve la cuenta,
/// para avisar del cambio a su dirección.
///
/// Devuelve [`AuthError::InvalidCredentials`] si la contraseña actual no es correcta, y
/// [`AuthError::AccountLocked`] si la cuenta está bloqueada por intentos fallidos (ver
/// `checked_user()`).
pub(crate) async fn change_own_password(
    user_id: i32,
    current_password: &util::SecretStr,
    new_password: &util::SecretStr,
    current_sid: Option<&str>,
) -> Result<user::Model, AuthError> {
    let user_model = checked_user(user_id, current_password).await?;
    password::validate_strength(new_password.expose())?;
    let hash = password::hash_password_async(new_password.expose()).await?;

    let keep_sid = current_sid.map(str::to_owned);
    transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            let before = UserState::locked(txn, user_id).await?;
            user::ActiveModel {
                id: Set(user_id),
                password_hash: Set(hash),
                updated_at: Set(Utc::now()),
                ..Default::default()
            }
            .update(txn)
            .await?;
            match keep_sid {
                Some(sid) => session::destroy_other_sessions(txn, user_id, &sid).await?,
                None => session::destroy_user_sessions(txn, user_id).await?,
            }
            // Un enlace de recuperación pedido antes no debe deshacer el cambio.
            token::revoke_tokens(txn, user_id, TokenKind::PasswordReset).await?;
            let after = UserState::read(txn, user_id).await?;
            let change = trail::user_change(Some(&before), &after);
            trail::deliver(txn, Some(user_id), change).await?;
            Ok(())
        })
    })
    .await
    .map_err(flatten_txn_err)?;
    Ok(user_model)
}

// Cuenta del usuario, si `password` es su contraseña actual; si no,
// `AuthError::InvalidCredentials`.
//
// Los fallos cuentan para el bloqueo por intentos fallidos, como en `login()`: el intento se anota
// en la cuenta antes de comprobar la contraseña, y con la cuenta bloqueada (o con el máximo de
// intentos ya anotado) se rechaza también la correcta (`AuthError::AccountLocked`). Si no, quien
// tuviera una sesión robada podría adivinar la contraseña desde estos formularios sin límite, y
// pedirla no protegería el cambio de la contraseña ni el del email.
//
// Si la cuenta la gestiona un proveedor, la comprueba él (`AuthProvider::reauthenticate()`; en un
// directorio LDAP, un *bind* con el DN de la persona), con el mismo recuento de fallos. Si el
// proveedor la libera (`AuthProvider::releases()`), se trata como local y vale su contraseña local,
// igual que al iniciar sesión. Por ejemplo, un administrador excluye una cuenta del directorio y
// le da una contraseña local: su titular entra con ella y, al cambiar su email, confirma con esa
// misma contraseña, no con la del directorio, que ya no gestiona su cuenta. Una cuenta liberada sin
// contraseña local no puede confirmar nada (cada intento cuenta como un fallo) hasta que un
// administrador le dé una.
//
// Lo que no podría ser una contraseña al iniciar sesión (ver `acceptable_credentials()`) es
// `AuthError::InvalidCredentials` sin anotar el intento ni llegar a Argon2 o al proveedor.
pub(crate) async fn checked_user(
    user_id: i32,
    password: &util::SecretStr,
) -> Result<user::Model, AuthError> {
    let user_model = user::Entity::find_by_id(user_id)
        .one(dbconn())
        .await?
        .ok_or(AuthError::UserNotFound)?;
    let now = Utc::now();
    if user_model.locked_until.is_some_and(|until| until > now) {
        return Err(AuthError::AccountLocked);
    }
    if !acceptable_password(password) {
        return Err(AuthError::InvalidCredentials);
    }
    let mut pending = PendingAttempt::start(user_id).await?;
    match matches_password(&user_model, password).await {
        Ok(true) => {
            pending.withdraw().await;
            Ok(user_model)
        }
        Ok(false) => {
            pending.fail().await?;
            Err(AuthError::InvalidCredentials)
        }
        Err(err) => {
            pending.withdraw().await;
            Err(err)
        }
    }
}

// Si `password` es la contraseña de la cuenta, según el proveedor que la gestiona o, si no lo hay
// o la libera, según la local.
async fn matches_password(
    user_model: &user::Model,
    password: &util::SecretStr,
) -> Result<bool, AuthError> {
    let user_ref = UserRef::from(user_model);
    Ok(match provider::managing_provider(user_model.id).await? {
        Some(p) if !p.releases(&user_ref).await => {
            match p.reauthenticate(&user_ref, password).await {
                ReauthOutcome::Valid => true,
                ReauthOutcome::Invalid => false,
                ReauthOutcome::Unavailable => return Err(AuthError::ExternalUnavailable),
            }
        }
        _ => password::verify_password_async(password.expose(), &user_model.password_hash).await,
    })
}

// **< request_email_change / confirm_email_change >************************************************

/// Pide cambiar la dirección de email del propio usuario tras comprobar su contraseña actual.
///
/// La nueva dirección no se aplica todavía: queda pendiente (`pending_email`) hasta que se confirme
/// con el enlace de un solo uso que se envía a ella ([`confirm_email_change()`]), y así nadie puede
/// asignar a su cuenta una dirección que no es suya. El enlace sólo vale para esa dirección: si se
/// pide otro cambio, el anterior ya no puede aplicar la nueva. Pedir la contraseña impide que quien
/// sólo ha conseguido una sesión abierta se quede la cuenta cambiando la dirección y recuperando
/// después la contraseña. Devuelve la cuenta antes del cambio, la nueva dirección y el token en
/// claro.
///
/// Falla con [`AuthError::InvalidCredentials`] si la contraseña no es correcta,
/// [`AuthError::AccountLocked`] si la cuenta está bloqueada por intentos fallidos,
/// [`AuthError::TooManyRequests`] si la cuenta ya ha pedido [`max_email_changes`] cambios en
/// [`email_change_window_secs`], [`AuthError::SameEmail`] si la dirección es la actual (sin
/// distinguir mayúsculas) y [`AuthError::EmailTaken`] si la usa otra cuenta.
///
/// [`max_email_changes`]: crate::config::UserSettings::max_email_changes
/// [`email_change_window_secs`]: crate::config::UserSettings::email_change_window_secs
pub(crate) async fn request_email_change(
    user_id: i32,
    current_password: &util::SecretStr,
    new_email: &str,
) -> Result<(user::Model, String, String), AuthError> {
    let user_model = checked_user(user_id, current_password).await?;
    let email = identity::email(new_email)?;
    if *email.key() == user_model.email_key {
        return Err(AuthError::SameEmail);
    }
    ensure_email_available(dbconn(), &email, Some(user_id)).await?;

    // Después de la contraseña (quien no la tenga no sabe nada del límite) y antes de guardar la
    // dirección: rechazado, el cambio pendiente y su enlace siguen como estaban.
    let token = match token::create_bound_token(user_id, TokenKind::EmailChange, email.key()).await
    {
        Err(AuthError::TooManyRequests) => {
            trace::warn!("Email change limit reached for user {user_id}");
            return Err(AuthError::TooManyRequests);
        }
        result => result?,
    };
    let new_email = email.value().to_owned();
    user::ActiveModel {
        id: Set(user_id),
        pending_email: Set(Some(new_email.clone())),
        updated_at: Set(Utc::now()),
        ..Default::default()
    }
    .update(dbconn())
    .await?;
    Ok((user_model, new_email, token))
}

/// Aplica la dirección pendiente del usuario si el token es válido para ella, y la da por
/// verificada: quien abre el enlace ha demostrado recibir los correos de esa dirección. Anula los
/// enlaces enviados a la dirección anterior (ver [`revoke_address_tokens()`]). Todo en una sola
/// transacción, en la que se entrega el cambio a los auditores como hecho por la propia cuenta
/// (el enlace la identifica): si algo falla, la dirección no cambia y el enlace sigue valiendo.
///
/// Falla con [`AuthError::InvalidToken`] si el token no es válido, ya no hay ningún cambio
/// pendiente o el pendiente es otro, y con [`AuthError::EmailTaken`] si otra cuenta ha empezado a
/// usar la dirección mientras tanto.
pub(crate) async fn confirm_email_change(user_id: i32, plain_token: &str) -> Result<(), AuthError> {
    let email = pending_email(user_id).await?;

    let now = Utc::now();
    let mut model = user::ActiveModel {
        id: Set(user_id),
        email_verified_at: Set(Some(now)),
        pending_email: Set(None),
        updated_at: Set(now),
        ..Default::default()
    };
    email.set_on(&mut model);
    let (plain, binding) = (plain_token.to_owned(), email.key().to_owned());
    // Si otra cuenta ya usa la dirección, lo detecta el índice único al guardar, y
    // `taken_on_conflict()` lo traduce cuando la transacción ya se ha deshecho.
    let result = transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            let before = linked_account(txn, user_id).await?;
            token::consume_bound_token(txn, user_id, &plain, TokenKind::EmailChange, &binding)
                .await?;
            model.update(txn).await?;
            revoke_address_tokens(txn, user_id).await?;
            let after = UserState::read(txn, user_id).await?;
            let change = trail::user_change(Some(&before), &after);
            trail::deliver(txn, Some(user_id), change).await?;
            Ok(())
        })
    })
    .await
    .map_err(flatten_txn_err);
    match result {
        Err(err) => Err(taken_on_conflict(dbconn(), err, None, &email, Some(user_id)).await),
        ok => ok,
    }
}

/// Indica, sin consumirlo, si el token sirve para confirmar el cambio de dirección pendiente del
/// usuario (ver [`confirm_email_change()`]).
pub(crate) async fn is_valid_email_change_token(
    user_id: i32,
    plain_token: &str,
) -> Result<bool, AuthError> {
    let email = match pending_email(user_id).await {
        Ok(email) => email,
        Err(AuthError::InvalidToken) => return Ok(false),
        Err(err) => return Err(err),
    };
    token::is_valid_bound_token(user_id, plain_token, TokenKind::EmailChange, email.key()).await
}

// Dirección pendiente de confirmar del usuario, o `AuthError::InvalidToken` si no tiene ninguna.
async fn pending_email(user_id: i32) -> Result<Email, AuthError> {
    let user_model = user::Entity::find_by_id(user_id)
        .one(dbconn())
        .await?
        .ok_or(AuthError::InvalidToken)?;
    let pending = user_model.pending_email.ok_or(AuthError::InvalidToken)?;
    identity::email(&pending)
}

/// Anula los enlaces de recuperación de contraseña y de verificación que el usuario tenga sin
/// usar. Se llama cuando cambia su dirección, con la transacción de ese cambio: se enviaron a la
/// anterior, y quien siga recibiendo sus correos (p. ej. la empresa que la gestionaba) no debe
/// poder usarlos para quedarse la cuenta.
pub(crate) async fn revoke_address_tokens(
    txn: &DatabaseTransaction,
    user_id: i32,
) -> Result<(), AuthError> {
    token::revoke_tokens(txn, user_id, TokenKind::PasswordReset).await?;
    token::revoke_tokens(txn, user_id, TokenKind::EmailVerification).await
}

/// Descarta el cambio de dirección pendiente del usuario, si lo hay, y anula su enlace, con la
/// transacción del cambio que lo descarta.
///
/// Se llama al restablecer la contraseña, porque el aviso de cambio de dirección pide hacerlo a
/// quien no lo ha pedido, para que la cuenta conserve su dirección; y cuando un administrador fija
/// otra dirección.
pub(crate) async fn cancel_email_change(
    txn: &DatabaseTransaction,
    user_id: i32,
) -> Result<(), AuthError> {
    user::Entity::update_many()
        .col_expr(
            user::Column::PendingEmail,
            query::Expr::value(Option::<String>::None),
        )
        .filter(user::Column::Id.eq(user_id))
        .filter(user::Column::PendingEmail.is_not_null())
        .exec(txn)
        .await?;
    token::revoke_tokens(txn, user_id, TokenKind::EmailChange).await
}

// **< reset_password / verify_email >**************************************************************

/// Aplica la nueva contraseña con el enlace de recuperación `plain_token` del usuario.
///
/// La contraseña se valida antes de consumir el token: si no es válida, el mismo enlace sirve para
/// intentarlo de nuevo. Al aplicarla se cierran todas las sesiones del usuario, se levanta el
/// bloqueo temporal por intentos fallidos, porque quien abre el enlace ha demostrado ser el titular
/// de la dirección, y se descarta el cambio de dirección pendiente, si lo hay: el aviso de ese
/// cambio pide restablecer la contraseña a quien no lo ha pedido. Todo en una sola transacción, en
/// la que se entrega el cambio a los auditores como hecho por la propia cuenta (el enlace la
/// identifica): si algo falla, la contraseña no cambia y el enlace sigue valiendo.
///
/// Falla con [`AuthError::InvalidToken`] si el token no es válido.
pub(crate) async fn reset_password(
    user_id: i32,
    plain_token: &str,
    new_password: &util::SecretStr,
    confirm_password: &util::SecretStr,
) -> Result<(), AuthError> {
    password::passwords_match(new_password.expose(), confirm_password.expose())?;
    password::validate_strength(new_password.expose())?;
    let hash = password::hash_password_async(new_password.expose()).await?;

    let plain = plain_token.to_owned();
    transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            let before = linked_account(txn, user_id).await?;
            token::consume_token(txn, user_id, &plain, TokenKind::PasswordReset).await?;
            user::ActiveModel {
                id: Set(user_id),
                password_hash: Set(hash),
                failed_login_count: Set(0),
                failed_login_at: Set(None),
                locked_until: Set(None),
                updated_at: Set(Utc::now()),
                ..Default::default()
            }
            .update(txn)
            .await?;
            session::destroy_user_sessions(txn, user_id).await?;
            cancel_email_change(txn, user_id).await?;
            let after = UserState::read(txn, user_id).await?;
            let change = trail::user_change(Some(&before), &after);
            trail::deliver(txn, Some(user_id), change).await?;
            Ok(())
        })
    })
    .await
    .map_err(flatten_txn_err)?;

    if let Ok(user) = find_user(user_id).await {
        throttle::forget_account(&user.username, &user.email);
    }
    Ok(())
}

/// Confirma la dirección de email del usuario con el enlace de verificación `plain_token`, y activa
/// la cuenta si estaba pendiente de esta verificación; una cuenta bloqueada sigue bloqueada. Todo
/// en una sola transacción, en la que se entrega el cambio a los auditores como hecho por la
/// propia cuenta (el enlace la identifica): si algo falla, el enlace sigue valiendo.
///
/// Falla con [`AuthError::InvalidToken`] si el token no es válido.
pub(crate) async fn verify_email(user_id: i32, plain_token: &str) -> Result<(), AuthError> {
    let plain = plain_token.to_owned();
    transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            let before = linked_account(txn, user_id).await?;
            token::consume_token(txn, user_id, &plain, TokenKind::EmailVerification).await?;
            let now = Utc::now();
            user::Entity::update_many()
                .col_expr(user::Column::EmailVerifiedAt, query::Expr::value(now))
                .col_expr(user::Column::UpdatedAt, query::Expr::value(now))
                .filter(user::Column::Id.eq(user_id))
                .exec(txn)
                .await?;
            user::Entity::update_many()
                .col_expr(
                    user::Column::Status,
                    query::Expr::value(account::Status::Active.as_i16()),
                )
                .filter(user::Column::Id.eq(user_id))
                .filter(user::Column::Status.eq(account::Status::Pending.as_i16()))
                .exec(txn)
                .await?;
            let after = UserState::read(txn, user_id).await?;
            let change = trail::user_change(Some(&before), &after);
            trail::deliver(txn, Some(user_id), change).await?;
            Ok(())
        })
    })
    .await
    .map_err(flatten_txn_err)
}

// Cuenta a la que pertenece un enlace, bloqueada antes de consumirlo (como todas las operaciones,
// primero la cuenta y después sus enlaces), para auditar lo que cambia. Sin cuenta, el enlace no es
// válido.
async fn linked_account(txn: &DatabaseTransaction, user_id: i32) -> Result<UserState, AuthError> {
    match UserState::locked(txn, user_id).await {
        Err(AuthError::UserNotFound) => Err(AuthError::InvalidToken),
        result => result,
    }
}

// **< Intentos fallidos >**************************************************************************

// Lo que limita las contraseñas que se comprueban de una cuenta: los intentos anotados, que son
// sus fallos recientes más los intentos en curso (`count`), cuándo se anotó el último (`at`) y
// hasta cuándo está bloqueada. Cada intento se anota antes de comprobar la contraseña (`start()`),
// se queda como fallo si no acierta (`fail()`) y se retira si acierta o no se ha podido comprobar
// (`withdraw()`). Así, con intentos simultáneos, nunca se comprueban más contraseñas que
// `max_failed_logins` antes del bloqueo: anotados al terminar, todos los que ya estaban en curso al
// bloquearse llegaban a comprobarse. Es el criterio del límite por IP (`throttle::allow_login()`).
#[derive(Clone, Copy, Debug, PartialEq)]
struct AccountAttempts {
    count: i32,
    at: Option<DateTime<Utc>>,
    locked_until: Option<DateTime<Utc>>,
}

#[derive(Clone, Copy)]
struct AttemptPolicy {
    max: i32,
    window: Duration,
    locked_for: Duration,
}

impl AttemptPolicy {
    fn configured() -> Self {
        AttemptPolicy {
            max: config::SETTINGS.max_failed_logins,
            window: Duration::seconds(config::SETTINGS.failed_login_window_secs),
            locked_for: Duration::seconds(config::SETTINGS.locked_for_secs),
        }
    }
}

impl AccountAttempts {
    fn of(model: &user::Model) -> Self {
        AccountAttempts {
            count: model.failed_login_count,
            at: model.failed_login_at,
            locked_until: model.locked_until,
        }
    }

    fn is_locked(&self, now: DateTime<Utc>) -> bool {
        self.locked_until.is_some_and(|until| until > now)
    }

    // Intentos anotados en `now`: los anteriores sólo cuentan si el último se anotó hace menos de
    // la ventana; si no, el recuento empieza de nuevo.
    fn current(&self, now: DateTime<Utc>, policy: AttemptPolicy) -> i32 {
        match self.at {
            Some(at) if now - at < policy.window => self.count,
            _ => 0,
        }
    }

    // Anota un intento en curso, o falla con `AuthError::AccountLocked` si la cuenta está bloqueada
    // o ya tiene anotado el máximo (por fallos o por otros intentos en curso). Con un máximo de `0`
    // no hay límite.
    fn start(
        self,
        now: DateTime<Utc>,
        policy: AttemptPolicy,
    ) -> Result<AccountAttempts, AuthError> {
        let count = self.current(now, policy);
        if self.is_locked(now) || (policy.max > 0 && count >= policy.max) {
            return Err(AuthError::AccountLocked);
        }
        Ok(AccountAttempts {
            count: count.saturating_add(1),
            at: Some(now),
            locked_until: None,
        })
    }

    // Un intento en curso ha fallado: se queda como fallo y, al llegar al máximo, la cuenta se
    // bloquea y el recuento vuelve a cero, para que pasado el bloqueo vuelvan a admitirse todos los
    // intentos. Si ya la ha bloqueado otro intento, se queda como está.
    fn fail(self, now: DateTime<Utc>, policy: AttemptPolicy) -> Option<AccountAttempts> {
        if self.is_locked(now) {
            return None;
        }
        let count = self.current(now, policy).max(1);
        Some(if policy.max > 0 && count >= policy.max {
            AccountAttempts {
                count: 0,
                at: Some(now),
                locked_until: Some(now + policy.locked_for),
            }
        } else {
            AccountAttempts {
                count,
                at: Some(now),
                locked_until: None,
            }
        })
    }

    // Retira un intento en curso que ha acertado o no se ha podido comprobar. Si la cuenta se ha
    // bloqueado entretanto, su recuento ya volvió a cero.
    fn withdraw(self, now: DateTime<Utc>, policy: AttemptPolicy) -> Option<AccountAttempts> {
        let count = self.current(now, policy);
        if self.is_locked(now) || count == 0 {
            return None;
        }
        Some(AccountAttempts {
            count: count - 1,
            at: if count > 1 { self.at } else { None },
            locked_until: None,
        })
    }
}

// Aplica `next` a los intentos de la cuenta `user_id`, leídos con su fila bloqueada: con intentos
// simultáneos, cada uno parte de lo que han dejado los demás, no de lo que se leyó al empezar.
// `next` devuelve los nuevos, `None` para dejarlos como están o un error que no cambia nada. Sin
// cuenta, no hace nada.
async fn update_attempts<F>(user_id: i32, next: F) -> Result<(), AuthError>
where
    F: FnOnce(AccountAttempts) -> Result<Option<AccountAttempts>, AuthError> + Send + 'static,
{
    transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            let Some(model) = user::Entity::find_by_id(user_id)
                .lock(trail::modify_lock(txn.get_database_backend()))
                .one(txn)
                .await?
            else {
                return Ok(());
            };
            if let Some(attempts) = next(AccountAttempts::of(&model))? {
                user::ActiveModel {
                    id: Set(user_id),
                    failed_login_count: Set(attempts.count),
                    failed_login_at: Set(attempts.at),
                    locked_until: Set(attempts.locked_until),
                    ..Default::default()
                }
                .update(txn)
                .await?;
            }
            Ok(())
        })
    })
    .await
    .map_err(flatten_txn_err)
}

// Intento en curso anotado en una cuenta, hasta que se queda como fallo o se retira. Si se
// interrumpe antes (p. ej. se cierra la conexión y se descarta la petición), se retira al soltarlo:
// quien lo interrumpe no llega a saber si acertó, y unos cuantos reenvíos del formulario no deben
// agotar los intentos de la cuenta, como si hubieran fallado.
pub(crate) struct PendingAttempt {
    // La cuenta en la que está anotado, mientras lo está.
    user_id: Option<i32>,
    // `LoginAttempt::count_against()` no ha podido anotarlo (la cuenta está bloqueada o ya tiene
    // anotado el máximo): el intento termina con `AuthError::AccountLocked`.
    refused: bool,
}

impl PendingAttempt {
    // Sin anotar, mientras no se anote en ninguna cuenta.
    pub(crate) fn none() -> Self {
        PendingAttempt {
            user_id: None,
            refused: false,
        }
    }

    // El que `LoginAttempt::count_against()` no ha podido anotar.
    pub(crate) fn refused() -> Self {
        PendingAttempt {
            user_id: None,
            refused: true,
        }
    }

    // Anota un intento en curso en la cuenta `user_id`, o falla con `AuthError::AccountLocked` si
    // está bloqueada o ya tiene anotado el máximo.
    pub(crate) async fn start(user_id: i32) -> Result<Self, AuthError> {
        let (now, policy) = (Utc::now(), AttemptPolicy::configured());
        update_attempts(user_id, move |attempts| {
            attempts.start(now, policy).map(Some)
        })
        .await?;
        Ok(PendingAttempt {
            user_id: Some(user_id),
            refused: false,
        })
    }

    // El intento ha fallado: se queda como fallo, también si no se puede anotar.
    async fn fail(&mut self) -> Result<(), AuthError> {
        let Some(user_id) = self.user_id.take() else {
            return Ok(());
        };
        let (now, policy) = (Utc::now(), AttemptPolicy::configured());
        update_attempts(user_id, move |attempts| Ok(attempts.fail(now, policy))).await
    }

    pub(crate) fn is_counted(&self) -> bool {
        self.user_id.is_some()
    }

    pub(crate) fn is_refused(&self) -> bool {
        self.refused
    }

    fn is_counted_in(&self, user_id: i32) -> bool {
        self.user_id == Some(user_id)
    }

    // El intento ha acertado y la cuenta ha entrado, con su recuento ya a cero: no queda nada que
    // retirar.
    fn succeed(&mut self) {
        self.user_id = None;
    }

    // Si no se puede retirar, se queda como un fallo más, que caduca con la ventana. Se retira en
    // su propia tarea, como al soltarlo: si la petición se interrumpe mientras tanto, la retirada
    // sigue.
    async fn withdraw(&mut self) {
        if let Some(user_id) = self.user_id.take() {
            let _ = tokio::spawn(withdraw_attempt(user_id)).await;
        }
    }
}

impl Drop for PendingAttempt {
    fn drop(&mut self) {
        if let Some(user_id) = self.user_id.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            runtime.spawn(withdraw_attempt(user_id));
        }
    }
}

async fn withdraw_attempt(user_id: i32) {
    let (now, policy) = (Utc::now(), AttemptPolicy::configured());
    let withdrawn = update_attempts(user_id, move |attempts| Ok(attempts.withdraw(now, policy)));
    if let Err(err) = withdrawn.await {
        trace::error!("Cannot withdraw a login attempt of user {user_id}: {err}");
    }
}

// **< seed_initial_data >**************************************************************************

/// Prepara una instalación nueva si no existe ningún usuario en la base de datos.
///
/// Se llama desde `Extension::initialize()`. Si la tabla está vacía, crea el administrador
/// con las credenciales configuradas en `[user.seed]`. La contraseña se genera aleatoriamente
/// si no está configurada, y se imprime por stdout una sola vez para que el operador la recoja.
///
/// Concede además al rol «authenticated» los permisos que todo usuario espera tener sobre su
/// propia cuenta: editar su perfil y cambiar su contraseña. Sólo en la instalación nueva; después
/// los gestiona el administrador desde la interfaz.
///
/// Falla con [`AuthError::InvalidSetting`] si el nombre de usuario o el email configurados no son
/// válidos, aunque ya existan usuarios, como cualquier otro ajuste no válido.
pub(crate) async fn seed_initial_data() -> Result<(), AuthError> {
    let cfg = &config::SETTINGS.seed;
    let username = identity::username(&cfg.admin_username, config::SETTINGS.identity_policy, None)
        .map_err(|err| invalid_setting("user.seed.admin_username", err))?;
    let email = identity::email(&cfg.admin_email)
        .map_err(|err| invalid_setting("user.seed.admin_email", err))?;
    do_seed(username, email).await;
    Ok(())
}

fn invalid_setting(key: &'static str, source: AuthError) -> AuthError {
    AuthError::InvalidSetting {
        key,
        source: Box::new(source),
    }
}

async fn do_seed(username: Username, email: Email) {
    let count = user::Entity::find().count(dbconn()).await.unwrap_or(1);
    if count > 0 {
        return;
    }

    let cfg = &config::SETTINGS.seed;
    let (admin_password, generated) = match &cfg.admin_password {
        Some(p) if !p.is_empty() => (p.clone(), false),
        _ => {
            // Generar contraseña aleatoria de 20 caracteres.
            use base64ct::{Base64UrlUnpadded, Encoding};
            use rand_core::{OsRng, RngCore};
            let mut bytes = [0u8; 15];
            OsRng.fill_bytes(&mut bytes);
            (
                util::SecretStr::new(Base64UrlUnpadded::encode_string(&bytes)),
                true,
            )
        }
    };

    let hash = match password::hash_password(admin_password.expose()) {
        Ok(h) => h,
        Err(e) => {
            eprintln!(
                "pagetop-user seed error: failed to hash admin password: {}",
                e
            );
            return;
        }
    };

    let now = Utc::now();
    let admin_username = username.value().to_owned();
    let mut new_admin = user::ActiveModel {
        id: ActiveValue::NotSet,
        email_verified_at: Set(Some(now)),
        password_hash: Set(hash),
        status: Set(account::Status::Active.as_i16()),
        language: Set(None),
        timezone: Set(None),
        theme: Set(None),
        display_name: Set(Some("Administrator".into())),
        about: Set(None),
        last_login_at: Set(None),
        last_access_at: Set(None),
        failed_login_count: Set(0),
        locked_until: Set(None),
        is_admin: Set(true),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    };
    username.set_on(&mut new_admin);
    email.set_on(&mut new_admin);

    let defaults = [
        UserPermission::EditOwnProfile,
        UserPermission::ChangeOwnPassword,
    ];
    let rows = defaults.map(|perm| role_permission::ActiveModel {
        role_id: Set(crate::AUTHENTICATED_ROLE_ID),
        permission_key: Set(perm.key().into_owned()),
        granted_at: Set(now),
    });
    // En una sola transacción: si falla, no queda ningún usuario y el siguiente arranque lo vuelve
    // a intentar. Los permisos que el rol ya tenga (una base de datos que se ha quedado sin
    // usuarios) no la hacen fallar. Como cualquier otro cambio de permisos, toma antes el bloqueo
    // común y recalcula los permisos efectivos del rol.
    let result = transaction_write::<_, _, DbErr>(|txn| {
        Box::pin(async move {
            grants::lock(txn).await?;
            user::Entity::insert(new_admin).exec(txn).await?;
            // `do_nothing()` genera en MySQL un SQL no válido (`ON DUPLICATE KEY IGNORE`);
            // `do_nothing_on()` es igual en el resto de motores.
            role_permission::Entity::insert_many(rows)
                .on_conflict(
                    query::OnConflict::columns([
                        role_permission::Column::RoleId,
                        role_permission::Column::PermissionKey,
                    ])
                    .do_nothing_on([role_permission::Column::RoleId])
                    .to_owned(),
                )
                .exec_without_returning(txn)
                .await?;
            grants::recompute(txn, &[crate::AUTHENTICATED_ROLE_ID]).await?;
            Ok(())
        })
    })
    .await;
    match result {
        Ok(()) => {
            if generated {
                println!(
                    "\npagetop-user: admin account created.\n  username: {}\n  password: {}\n",
                    admin_username,
                    admin_password.expose()
                );
            }
        }
        Err(e) => eprintln!("pagetop-user seed error: {}", e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + secs, 0).unwrap()
    }

    const POLICY: AttemptPolicy = AttemptPolicy {
        max: 3,
        window: Duration::seconds(900),
        locked_for: Duration::seconds(600),
    };

    fn attempts(count: i32, at_secs: Option<i64>) -> AccountAttempts {
        AccountAttempts {
            count,
            at: at_secs.map(at),
            locked_until: None,
        }
    }

    fn locked_until(secs: i64) -> AccountAttempts {
        AccountAttempts {
            count: 0,
            at: Some(at(0)),
            locked_until: Some(at(secs)),
        }
    }

    #[pagetop::test]
    async fn attempts_are_counted_within_the_window() {
        assert_eq!(
            attempts(0, None).start(at(0), POLICY).ok(),
            Some(attempts(1, Some(0)))
        );
        assert_eq!(
            attempts(1, Some(0)).start(at(100), POLICY).ok(),
            Some(attempts(2, Some(100)))
        );
        // After the window, the count starts again.
        assert_eq!(
            attempts(2, Some(0)).start(at(900), POLICY).ok(),
            Some(attempts(1, Some(900)))
        );
    }

    #[pagetop::test]
    async fn no_attempt_is_checked_beyond_the_maximum() {
        // The maximum already counted, by failures or by attempts in progress.
        assert!(matches!(
            attempts(3, Some(0)).start(at(1), POLICY),
            Err(AuthError::AccountLocked)
        ));
        assert!(matches!(
            locked_until(600).start(at(1), POLICY),
            Err(AuthError::AccountLocked)
        ));
        // Once the lock expires, every attempt is allowed again.
        assert!(locked_until(600).start(at(600), POLICY).is_ok());
    }

    #[pagetop::test]
    async fn reaching_the_maximum_locks_and_resets_the_count() {
        assert_eq!(
            attempts(2, Some(0)).fail(at(100), POLICY),
            Some(attempts(2, Some(100)))
        );
        assert_eq!(
            attempts(3, Some(0)).fail(at(100), POLICY),
            Some(AccountAttempts {
                count: 0,
                at: Some(at(100)),
                locked_until: Some(at(700)),
            })
        );
        // Already locked by another attempt: the lock stays as it is.
        assert_eq!(locked_until(600).fail(at(100), POLICY), None);
    }

    #[pagetop::test]
    async fn an_attempt_is_withdrawn_unless_the_account_was_locked() {
        assert_eq!(
            attempts(2, Some(0)).withdraw(at(1), POLICY),
            Some(attempts(1, Some(0)))
        );
        assert_eq!(
            attempts(1, Some(0)).withdraw(at(1), POLICY),
            Some(attempts(0, None))
        );
        assert_eq!(attempts(0, None).withdraw(at(1), POLICY), None);
        assert_eq!(locked_until(600).withdraw(at(1), POLICY), None);
    }

    #[pagetop::test]
    async fn zero_maximum_never_locks() {
        let policy = AttemptPolicy { max: 0, ..POLICY };
        assert!(attempts(9, Some(0)).start(at(1), policy).is_ok());
        assert_eq!(
            attempts(9, Some(0)).fail(at(1), policy),
            Some(attempts(9, Some(1)))
        );
    }
}
