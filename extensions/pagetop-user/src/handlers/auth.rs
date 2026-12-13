//! Handlers HTTP para autenticación y gestión de cuenta.

use serde::Deserialize;

use pagetop::prelude::*;
use pagetop_htmx::prelude::*;
use pagetop_seaorm::db::*;

use crate::auth;
use crate::component::{LoginForm, PasswordResetConfirmForm, PasswordResetForm, RegisterForm};
use crate::config;
use crate::error::AuthError;
use crate::handlers::admin::map_auth_error;
use crate::handlers::{confirm_page, message_page, no_referrer};
use crate::mail::{Notice, send_external_notice, send_token_mail};
use crate::provider::{self, RejectReason};
use crate::session;
use crate::signing;
use crate::throttle;
use crate::token::{TokenKind, create_token, is_valid_token, revoke_tokens};
use crate::{LOCALES_USER, LOGIN_PATH, PROFILE_PATH};

// **< Tipos de formularios >***********************************************************************

#[derive(Deserialize)]
pub struct LoginFormData {
    // Acepta también `ident`, el nombre de campo usado en el modo de login estricto
    // (ver `[user.login]`).
    #[serde(alias = "ident")]
    username: String,
    // Acepta también `token`, el nombre de campo usado en el modo de login estricto.
    #[serde(alias = "token")]
    password: util::SecretStr,
    #[serde(default)]
    remember: bool,
}

#[derive(Deserialize)]
pub struct RegisterFormData {
    username: String,
    email: String,
    password: util::SecretStr,
    confirm_password: util::SecretStr,
}

#[derive(Deserialize)]
pub struct PasswordResetFormData {
    email: String,
}

#[derive(Deserialize)]
pub struct PasswordResetConfirmFormData {
    password: util::SecretStr,
    confirm_password: util::SecretStr,
}

// **< login_get >**********************************************************************************

/// GET /user/login - Formulario de inicio de sesión.
pub async fn login_get(
    request: HttpRequest,
    web::Query(waypoint): web::Query<Waypoint>,
) -> Response {
    // Un usuario ya autenticado no debe volver a ver el formulario de login: se le redirige al
    // waypoint transportado si lo hay (p. ej. llegó aquí desde un enlace obsoleto o una pestaña
    // duplicada), o a su perfil en caso contrario.
    if is_authenticated(&request) {
        let cx = Context::new(request.clone());
        return Redirect::see_other(waypoint.or(cx.route(PROFILE_PATH)));
    }
    let login = LoginForm::new().with_waypoint(waypoint);
    login_page(request, Lc::t("title-login", &LOCALES_USER), login).await
}

// **< login_post >*********************************************************************************

/// POST /user/login - Procesa las credenciales y abre la sesión.
pub async fn login_post(
    request: HttpRequest,
    web::Query(waypoint): web::Query<Waypoint>,
    web::Form(form): web::Form<LoginFormData>,
) -> Response {
    match sign_in(&request, &form.username, &form.password, form.remember).await {
        Ok(session) => enter(&request, &waypoint, &session).await,
        Err(err) => {
            let login = login_error(LoginForm::new(), form, &err).with_waypoint(waypoint);
            login_page(request, Lc::t("title-login", &LOCALES_USER), login).await
        }
    }
}

// **< switch_get / switch_post >*******************************************************************

/// GET /user/switch - Formulario para entrar con otra cuenta sin cerrar antes la sesión, si lo
/// permite `[user.login] switch_user`. Sin sesión, lleva al inicio de sesión, que acaba en la
/// portada, como el cambio.
pub async fn switch_get(
    request: HttpRequest,
    web::Query(waypoint): web::Query<Waypoint>,
) -> Response {
    if !config::SETTINGS.login.switch_user {
        return ErrorPage::NotFound(request).into_response();
    }
    if !is_authenticated(&request) {
        // Sin el `waypoint`: quien entra va a cambiar de usuario, no a seguir en la página.
        let cx = Context::new(request.clone());
        return Redirect::see_other(cx.route(LOGIN_PATH)).into_response();
    }
    let switch = LoginForm::new().switching().with_waypoint(waypoint);
    login_page(request, Lc::t("title-switch-user", &LOCALES_USER), switch).await
}

/// POST /user/switch - Abre la sesión de otra cuenta y cierra la anterior, como el inicio de
/// sesión pero sin «Recuérdame». Si falla, la sesión anterior sigue abierta. Si ya no la había
/// (caducó con el formulario abierto), es un inicio de sesión más, que también acaba en la portada.
pub async fn switch_post(
    request: HttpRequest,
    web::Query(waypoint): web::Query<Waypoint>,
    web::Form(form): web::Form<LoginFormData>,
) -> Response {
    if !config::SETTINGS.login.switch_user {
        return ErrorPage::NotFound(request).into_response();
    }
    match sign_in(&request, &form.username, &form.password, false).await {
        // A la portada, no a la página del anterior: el nuevo usuario podría no tener acceso a
        // ella, o vería sin pedirlo lo que el anterior tenía abierto. El `waypoint` sólo sirve
        // para cancelar.
        Ok(session) => enter(&request, &Waypoint::default(), &session).await,
        Err(err) if is_authenticated(&request) => {
            let switch = login_error(LoginForm::new().switching(), form, &err);
            let title = Lc::t("title-switch-user", &LOCALES_USER);
            login_page(request, title, switch.with_waypoint(waypoint)).await
        }
        // Sin el `waypoint`, como en `switch_get()`: quien entra puede no ser quien abrió el
        // formulario.
        Err(err) => {
            let login = login_error(LoginForm::new(), form, &err);
            login_page(request, Lc::t("title-login", &LOCALES_USER), login).await
        }
    }
}

// Comprueba las credenciales y, si son correctas, abre una sesión (con «Recuérdame» si `remember`).
// Los límites por dirección IP y por identificador se aplican antes de comprobar nada. También
// firma otra persona con él (ver `signing::confirm()`): cuenta como un inicio de sesión.
pub(crate) async fn sign_in(
    request: &HttpRequest,
    username: &str,
    password: &util::SecretStr,
    remember: bool,
) -> Result<auth::NewSession, AuthError> {
    if !auth::acceptable_credentials(username, password) {
        return Err(AuthError::InvalidCredentials);
    }
    // Una dirección o un identificador que ya han fallado demasiadas veces no llegan a comprobar la
    // contraseña (ni Argon2 ni un proveedor externo).
    let keys = throttle::LoginKeys::new(request, username);
    if !throttle::allow_login(&keys) {
        return Err(AuthError::TooManyRequests);
    }
    let result = auth::login(username, password, remember, request.client_ip()).await;
    // Sólo se retira el intento si la contraseña era correcta: un acceso, o un rechazo que sólo se
    // revela con ella. Si el intento no ha servido para probar la contraseña, no cuenta para el
    // identificador, pero sí para la dirección IP: un proveedor que no ha respondido (no es culpa
    // de quien entra), o una cuenta bloqueada o con el máximo de intentos ya anotado, que se
    // rechaza diga lo que diga (contarlo alargaría el límite del identificador más allá del
    // bloqueo de la cuenta).
    match &result {
        Ok(_)
        | Err(
            AuthError::ExternalRejected(_)
            | AuthError::AccountBlocked
            | AuthError::AccountPending
            | AuthError::AccountAwaitingApproval,
        ) => throttle::forget_login(&keys),
        Err(AuthError::AccountLocked | AuthError::ExternalUnavailable) => {
            throttle::forget_identifier(&keys)
        }
        Err(_) => {}
    }
    result
}

// Entra con la sesión recién abierta y lleva al `waypoint`, o a la portada.
async fn enter(request: &HttpRequest, waypoint: &Waypoint, session: &auth::NewSession) -> Response {
    let cx = Context::new(request.clone());
    open_session(request, waypoint.or(cx.route("/")), session).await
}

// Lleva a `to` con la sesión recién abierta, tras cerrar la que tuviera ya el navegador, si la
// había. Sin cerrarla, la anterior seguiría abierta en la base de datos hasta caducar, aunque el
// navegador ya no la use. La página siguiente avisa a quien entra de los fallos de su clave de
// firma, si los hay.
pub(crate) async fn open_session(
    request: &HttpRequest,
    to: impl Into<RoutePath>,
    session: &auth::NewSession,
) -> Response {
    if let Some(previous) = session::extract_sid(Some(request.headers()))
        && let Err(err) = auth::logout(previous).await
    {
        trace::error!("Cannot close the previous session after signing in: {err}");
    }
    let to = to.into();
    let cx = next_page_context(request, &to, session);
    let cookie = session::build_cookie(&session.sid, session.remember);
    let warning = signing::sign_in_warning(&session.user);
    redirect_with_cookie(request, to, &cookie).with_message(&cx, MessageLevel::Warning, warning)
}

// Contexto para traducir los mensajes que mostrará la página `to` tras abrir `session`, con el
// idioma que tendrá esa página para quien entra: el de la petición es aún el de un visitante
// anónimo o el del usuario anterior.
fn next_page_context(request: &HttpRequest, to: &RoutePath, session: &auth::NewSession) -> Context {
    let (mut parts, ()) = web::http::Request::new(()).into_parts();
    parts.uri = to.to_string().parse().unwrap_or_default();
    parts.headers = request.headers().clone();
    parts
        .extensions
        .insert(CurrentUser::anonymous().with_language(session.user.language.as_deref()));
    Context::new(HttpRequest::from_parts(&parts))
}

// El formulario de inicio de sesión (o de cambio de usuario) tras un intento fallido: con el
// identificador enviado, el mensaje que corresponde al error y, si la contraseña ha caducado, el
// enlace de ayuda del proveedor.
fn login_error(login: LoginForm, form: LoginFormData, err: &AuthError) -> LoginForm {
    let help = match err {
        AuthError::ExternalRejected(RejectReason::PasswordExpired { help_link }) => {
            help_link.clone()
        }
        _ => None,
    };
    login
        .with_username(form.username)
        .with_error(Lc::t(login_error_key(err), &LOCALES_USER))
        .with_help_link(help)
}

// Clave de la traducción del mensaje de un inicio de sesión fallido.
pub(crate) fn login_error_key(err: &AuthError) -> &'static str {
    match err {
        AuthError::AccountBlocked => "error-account-blocked",
        AuthError::AccountPending => "error-account-pending",
        AuthError::AccountAwaitingApproval => "error-account-awaiting-approval",
        AuthError::AccountLocked => "error-account-locked",
        AuthError::TooManyRequests => "error-too-many-requests",
        AuthError::ExternalUnavailable => "error-external-unavailable",
        AuthError::ExternalRejected(reason) => match reason {
            RejectReason::Disallowed => "error-login-disallowed",
            RejectReason::NotRegistered => "error-login-not-registered",
            RejectReason::AwaitingApproval => "error-account-awaiting-approval",
            RejectReason::Conflict => "error-login-conflict",
            RejectReason::PasswordExpired { .. } => "error-password-expired",
        },
        _ => "error-invalid-credentials",
    }
}

async fn login_page(request: HttpRequest, title: Lc, form: LoginForm) -> Response {
    Page::new(request)
        .with_title(title)
        .with_child(form)
        .render()
        .await
        .into_response()
}

fn is_authenticated(request: &HttpRequest) -> bool {
    request
        .extension::<CurrentUser>()
        .is_some_and(CurrentUser::is_authenticated)
}

// **< logout_post >********************************************************************************

/// POST /user/logout - Cierra la sesión y redirige al login.
pub async fn logout_post(request: HttpRequest) -> Response {
    let cx = Context::new(request.clone());
    if let Some(sid) = session::extract_sid(Some(request.headers())) {
        auth::logout(sid).await.ok();
    }
    redirect_with_cookie(&request, cx.route(LOGIN_PATH), &session::expiry_cookie())
}

// **< register_get >*******************************************************************************

/// GET /user/register - Formulario de registro de cuenta.
pub async fn register_get(request: HttpRequest) -> Result<Markup, ErrorPage> {
    if !config::SETTINGS.allow_registration {
        return Err(ErrorPage::NotFound(request));
    }
    Page::new(request)
        .with_title(Lc::t("title-register", &LOCALES_USER))
        .with_child(RegisterForm::new())
        .render()
        .await
}

// **< register_post >******************************************************************************

/// POST /user/register - Registra un nuevo usuario.
pub async fn register_post(
    request: HttpRequest,
    web::Form(form): web::Form<RegisterFormData>,
) -> Response {
    if !config::SETTINGS.allow_registration {
        return ErrorPage::NotFound(request).into_response();
    }
    let cx = Context::new(request.clone());
    let result = if throttle::allow(&request) {
        auth::register(
            &form.username,
            &form.email,
            form.password.expose(),
            form.confirm_password.expose(),
        )
        .await
    } else {
        Err(AuthError::TooManyRequests)
    };
    match result {
        Ok(user_id) if config::SETTINGS.require_email_verification => {
            send_verification_mail(&request, user_id).await;
            let title = Lc::t("title-register", &LOCALES_USER);
            message_page(
                request,
                title,
                Lc::t("msg-verification-sent", &LOCALES_USER),
            )
            .await
        }
        Ok(_) => Redirect::see_other(cx.route(LOGIN_PATH)).with_message(
            &cx,
            MessageLevel::Info,
            Lc::t("msg-account-created", &LOCALES_USER),
        ),
        Err(err) => Page::new(request)
            .with_title(Lc::t("title-register", &LOCALES_USER))
            .with_child(
                RegisterForm::new()
                    .with_username(form.username)
                    .with_email(form.email)
                    .with_error(map_auth_error(&err)),
            )
            .render()
            .await
            .into_response(),
    }
}

// **< password_reset_get >*************************************************************************

/// GET /user/password/reset - Formulario de solicitud de restablecimiento.
pub async fn password_reset_get(request: HttpRequest) -> Result<Markup, ErrorPage> {
    Page::new(request)
        .with_title(Lc::t("title-password-reset", &LOCALES_USER))
        .with_child(PasswordResetForm::new())
        .render()
        .await
}

// **< password_reset_post >************************************************************************

/// POST /user/password/reset - Inicia el flujo de restablecimiento de contraseña.
pub async fn password_reset_post(
    request: HttpRequest,
    web::Form(form): web::Form<PasswordResetFormData>,
) -> Response {
    // Respondemos igual exista o no el email para no revelar qué emails están registrados, también
    // en el tiempo de respuesta: la búsqueda, el token y el correo se resuelven en segundo plano.
    // Sólo a cuentas activas: una pendiente o bloqueada no podría iniciar sesión con la nueva
    // contraseña. Superado el límite de solicitudes de la dirección IP, tampoco se envía nada.
    let title = Lc::t("title-password-reset", &LOCALES_USER);
    let sent = Lc::t("msg-password-reset-sent", &LOCALES_USER);
    if !throttle::allow(&request) {
        return message_page(request, title, sent).await;
    }
    let mail_request = request.clone();
    tokio::spawn(async move {
        use crate::account::UserStatus;
        use crate::entity::user;
        use crate::identity::email_key;
        let found = user::Entity::find()
            .filter(user::Column::EmailKey.eq(email_key(&form.email)))
            .filter(user::Column::Status.eq(UserStatus::Active.as_i16()))
            .one(dbconn())
            .await;
        let user_model = match found {
            Ok(Some(user_model)) => user_model,
            Ok(None) => return,
            Err(err) => {
                trace::error!("Cannot look up account for password reset: {err}");
                return;
            }
        };
        // Una cuenta cuya contraseña se gestiona fuera recibe un aviso en lugar del enlace. El
        // token se crea igualmente y se anula enseguida, para que el aviso cuente para el mismo
        // límite de solicitudes por cuenta.
        let forbidden = provider::reset_forbidden(&user_model).await;
        match create_token(user_model.id, TokenKind::PasswordReset).await {
            Ok(token) => match forbidden {
                None => {
                    send_token_mail(&mail_request, TokenKind::PasswordReset, &user_model, &token);
                }
                Some((label, help)) => {
                    if let Err(err) =
                        revoke_tokens(dbconn(), user_model.id, TokenKind::PasswordReset).await
                    {
                        trace::error!("Cannot revoke a password reset token: {err}");
                        return;
                    }
                    let notice = Notice::PasswordManagedExternally;
                    send_external_notice(&mail_request, notice, &user_model, label, help);
                }
            },
            Err(AuthError::TooManyRequests) => {
                trace::warn!("Password reset limit reached for user {}", user_model.id);
            }
            Err(err) => trace::error!("Cannot create password reset token: {err}"),
        }
    });
    message_page(request, title, sent).await
}

// **< password_reset_confirm_get >*****************************************************************

/// GET /user/password/reset/{uid}/{token} - Formulario para introducir la nueva contraseña.
pub async fn password_reset_confirm_get(
    request: HttpRequest,
    web::Path((uid, token)): web::Path<(i32, String)>,
) -> Result<Response, ErrorPage> {
    if !is_valid_token(uid, &token, TokenKind::PasswordReset)
        .await
        .unwrap_or(false)
        || reset_forbidden(uid).await
    {
        return Err(ErrorPage::NotFound(request));
    }
    let page = Page::new(request)
        .with_title(Lc::t("title-new-password", &LOCALES_USER))
        .with_child(PasswordResetConfirmForm::new())
        .render()
        .await?;
    Ok(no_referrer(page.into_response()))
}

// **< password_reset_confirm_post >****************************************************************

/// POST /user/password/reset/{uid}/{token} - Aplica la nueva contraseña (ver
/// `auth::reset_password()`).
pub async fn password_reset_confirm_post(
    request: HttpRequest,
    web::Path((uid, token)): web::Path<(i32, String)>,
    web::Form(form): web::Form<PasswordResetConfirmFormData>,
) -> Response {
    let cx = Context::new(request.clone());
    // Un enlace anterior a que un proveedor gestionara la cuenta ya no vale.
    let result = if reset_forbidden(uid).await {
        Err(AuthError::InvalidToken)
    } else {
        auth::reset_password(uid, &token, &form.password, &form.confirm_password).await
    };
    match result {
        Ok(()) => Redirect::see_other(cx.route(LOGIN_PATH)).with_message(
            &cx,
            MessageLevel::Info,
            Lc::t("msg-password-reset-done", &LOCALES_USER),
        ),
        Err(err) => {
            let error = match err {
                AuthError::InvalidToken => Lc::t("error-token-invalid", &LOCALES_USER),
                err => map_auth_error(&err),
            };
            no_referrer(
                Page::new(request)
                    .with_title(Lc::t("title-new-password", &LOCALES_USER))
                    .with_child(PasswordResetConfirmForm::new().with_error(error))
                    .render()
                    .await
                    .into_response(),
            )
        }
    }
}

// **< verify_email_get / verify_email_post >*******************************************************

/// GET /user/verify/{uid}/{token} - Pide confirmar la dirección de email con un botón.
///
/// Abrir el enlace no verifica nada: los servidores de correo y los antivirus abren por su cuenta
/// los enlaces de los correos para analizarlos, y así quedaría verificada una cuenta creada con la
/// dirección de otra persona sin que ésta haya hecho nada. Sólo el envío del formulario
/// ([`verify_email_post()`]) consume el token.
pub async fn verify_email_get(
    request: HttpRequest,
    web::Path((uid, token)): web::Path<(i32, String)>,
) -> Result<Response, ErrorPage> {
    if !is_valid_token(uid, &token, TokenKind::EmailVerification)
        .await
        .unwrap_or(false)
    {
        return Err(ErrorPage::NotFound(request));
    }
    Ok(no_referrer(
        confirm_page(
            request,
            Lc::t("title-verify-email", &LOCALES_USER),
            Lc::t("msg-verify-email", &LOCALES_USER),
            Lc::t("btn-verify-email", &LOCALES_USER),
        )
        .await,
    ))
}

/// POST /user/verify/{uid}/{token} - Confirma la dirección de email (ver `auth::verify_email()`).
pub async fn verify_email_post(
    request: HttpRequest,
    web::Path((uid, token)): web::Path<(i32, String)>,
) -> Response {
    let cx = Context::new(request.clone());
    match auth::verify_email(uid, &token).await {
        Ok(()) => Redirect::see_other(cx.route(LOGIN_PATH)).with_message(
            &cx,
            MessageLevel::Info,
            Lc::t("msg-email-verified", &LOCALES_USER),
        ),
        Err(AuthError::Database(err)) => {
            trace::error!("Cannot verify the email of user {uid}: {err}");
            ErrorPage::InternalError(request).into_response()
        }
        Err(_) => ErrorPage::NotFound(request).into_response(),
    }
}

// **< HELPERS >************************************************************************************

// Si la cuenta no puede recuperar su contraseña por correo porque la gestiona un proveedor. Ante un
// error de la base de datos, se considera que no puede.
async fn reset_forbidden(user_id: i32) -> bool {
    use crate::service::user_admin::find_user;
    match find_user(user_id).await {
        Ok(user) => provider::reset_forbidden(&user).await.is_some(),
        Err(AuthError::UserNotFound) => false,
        Err(_) => true,
    }
}

// Envía el correo para verificar la dirección de la cuenta recién creada. Un fallo no impide el
// registro: la cuenta queda pendiente y un administrador puede activarla.
//
// La dirección todavía no está verificada: cualquiera puede registrarse con la de otra persona y
// hacer que le llegue este correo, que sale del dominio de la aplicación y con su diseño, así que
// pasa los filtros y resulta creíble. Por eso no incluye nada que elija quien se registra, ni
// siquiera el nombre de usuario: bastaría para colar un texto o un enlace engañoso (*phishing*).
async fn send_verification_mail(request: &HttpRequest, user_id: i32) {
    use crate::entity::user;
    let user = match user::Entity::find_by_id(user_id).one(dbconn()).await {
        Ok(Some(user)) => user,
        Ok(None) => return,
        Err(err) => {
            trace::error!("Cannot load new user {user_id} to send verification email: {err}");
            return;
        }
    };
    match create_token(user_id, TokenKind::EmailVerification).await {
        Ok(token) => send_token_mail(request, TokenKind::EmailVerification, &user, &token),
        Err(err) => trace::error!("Cannot create email verification token: {err}"),
    }
}

// Lleva a `to` tras un envío. En HTMX, con `HX-Redirect`, que fuerza una navegación real: un `303`
// lo seguiría el propio HTMX con las cabeceras de la página anterior, que declaran a su usuario, y
// la insertaría en el elemento que hizo la petición.
pub(crate) fn redirect(request: &HttpRequest, to: impl Into<RoutePath>) -> Response {
    if request.is_htmx() {
        HtmxResponse::empty().redirect(to).into_response()
    } else {
        Redirect::see_other(to)
    }
}

// Lleva a `to` con una *cookie* de sesión nueva o caducada, y la página siguiente es ya de otro
// usuario (ver `redirect()`).
fn redirect_with_cookie(request: &HttpRequest, to: impl Into<RoutePath>, cookie: &str) -> Response {
    let mut response = redirect(request, to);
    match cookie.parse() {
        Ok(value) => {
            response
                .headers_mut()
                .insert(web::http::header::SET_COOKIE, value);
        }
        Err(_) => trace::warn!("Invalid session cookie, header discarded"),
    }
    response
}
