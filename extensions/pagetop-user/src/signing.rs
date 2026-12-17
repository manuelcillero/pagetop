//! Firma de operaciones.
//!
//! Algunas operaciones deben quedar firmadas por quien las hace: el registro de una entrevista, la
//! validación de un resultado... En un equipo que comparten varias personas, la sesión abierta
//! puede no ser de quien está delante, así que la firma se confirma con la propia operación: el
//! campo [`SigningField`] va al final de su formulario, en lugar del botón de guardar, y su
//! *handler* llama a [`confirm()`] antes de guardar nada. El campo funciona sin JavaScript y con
//! cualquier tema.
//!
//! El campo muestra quién firma (el usuario de la sesión, «Firma: Ana García») y pide, según
//! [`[user.signing]`](crate::config::SigningSettings):
//!
//! - **Su clave de firma**, con las claves activadas (`enabled = true`): de 4 a 16 letras (A-Z) o
//!   cifras (0-9), sin distinguir mayúsculas (el mínimo se puede subir con `min_length`), más fácil
//!   de teclear que la contraseña. Si se teclea mal, el formulario vuelve con lo escrito, el error
//!   y los intentos que quedan; tras `max_failures` fallos seguidos la clave se desactiva. Si la
//!   cuenta aún no tiene clave, o se ha desactivado, el campo pide la contraseña y una clave nueva
//!   dos veces, y al firmar se crea. También se crea o se cambia desde el perfil, siempre con la
//!   contraseña: así quien encuentre la sesión abierta puede gastar los intentos de otro, pero no
//!   crearle una clave. Crearla o cambiarla se avisa por correo a la dirección de la cuenta, como
//!   un cambio de contraseña.
//! - **Su contraseña**, sin ellas.
//!
//! Con «No soy Ana García», el formulario vuelve con lo escrito y el campo pide el usuario y la
//! contraseña de quien va a firmar, Luis por ejemplo. Si son correctos y Luis puede hacer la
//! operación, se guarda con su firma y la sesión pasa a ser de Luis. Si no son correctos, el campo
//! vuelve a pedirlos; si Luis no puede hacer la operación, vuelve a pedir la firma de Ana. En los
//! dos casos no se guarda nada y la sesión no cambia. Cuenta como un inicio de sesión, con sus
//! mismos límites de intentos, y no depende de `switch_user` de `[user.login]`, que activa el
//! cambio de usuario del menú de la cuenta. Tras pulsar «No soy Ana García», «Soy Ana García» ocupa
//! su lugar y vuelve a pedir la firma de Ana, sin comprobar ni guardar nada.
//!
//! De la clave de firma se guarda sólo su *hash*, con la cuenta y como el de la contraseña
//! (Argon2id, con los costes de `[user.password]`; si cambian, se vuelve a calcular la siguiente
//! vez que se firma con ella). Crearla o cambiarla se audita como un campo más de la cuenta
//! (`signing_code`), sin su valor ni su *hash*. Sus fallos no cuentan para el bloqueo de la cuenta,
//! y desactivarse por ellos no se audita, como el recuento de intentos de la contraseña.
//!
//! Un acierto pone los fallos a cero, así que quien encuentre la sesión abierta podría probar
//! alguna clave de vez en cuando sin llegar a desactivarla. Por eso, tras acertar con una clave que
//! tenía fallos, se avisa de cuántos a quien firma: en la página siguiente ([`Signer::respond()`]
//! añade el mensaje) o, si no puede hacer la operación, en el formulario que vuelve con el error de
//! [`Signer::not_allowed()`]. Si no son suyos, puede cambiarla desde el perfil. Si la operación no
//! llega a guardarse por otro motivo, el aviso se pierde.
//!
//! Para que no se entere sólo al volver a firmar, también se le avisa cada vez que se abre una
//! sesión suya (al iniciar sesión, al cambiar de usuario o al firmar en lugar de otra persona),
//! hasta que acierte o elija otra clave: de cuántos fallos tiene la clave o, si la han desactivado,
//! de que debe elegir una nueva.
//!
//! La clave no depende de la contraseña: cambiar la contraseña, restablecerla (con el enlace de
//! recuperación o un administrador) o pasar la cuenta a un proveedor de autenticación no cambia la
//! clave, igual que cambiar la clave no cambia la contraseña. Por eso el aviso de una clave nueva
//! pide a quien no la ha creado que cambie las dos: primero la contraseña, que alguien conoce, y
//! después la clave, que hasta entonces seguiría valiendo en una sesión suya abierta.
//!
//! # Ejemplo
//!
//! El formulario añade [`SigningInput`] a sus datos con `#[serde(flatten)]`. El *handler* confirma
//! la firma, comprueba que quien firma puede hacer la operación y, tras guardarla,
//! [`Signer::respond()`] lleva a la página siguiente (si ha firmado otra persona, ya con su
//! sesión):
//!
//! ```rust,no_run
//! use pagetop::prelude::*;
//! use pagetop_user::prelude::*;
//! use pagetop_user::signing::{self, SigningError, SigningInput};
//!
//! use serde::Deserialize;
//!
//! #[derive(Clone, Copy, Debug)]
//! enum NotePermission {
//!     WriteNotes,
//! }
//!
//! impl Permission for NotePermission {
//!     fn key(&self) -> CowStr {
//!         "notes:write".into()
//!     }
//! }
//!
//! #[derive(AutoDefault, Deserialize)]
//! struct NoteForm {
//!     text: String,
//!     #[serde(flatten)]
//!     signing: SigningInput,
//! }
//!
//! // Pinta el formulario, vacío o con lo escrito y el error de la firma.
//! async fn note_page(
//!     request: HttpRequest,
//!     form: &NoteForm,
//!     error: Option<SigningError>,
//! ) -> Response {
//!     let signing = SigningField::new()
//!         .with_meaning(Lc::n("author of the note"))
//!         .with_input(&form.signing)
//!         .with_error(error);
//!     let note = Form::new()
//!         .with_method(form::Method::Post)
//!         .with_child(
//!             form::Textarea::new()
//!                 .with_name("text")
//!                 .with_label(Lc::n("Note"))
//!                 .with_value(&form.text),
//!         )
//!         .with_child(signing);
//!     Page::new(request).with_child(note).render().await.into_response()
//! }
//!
//! async fn note_post(request: HttpRequest, web::Form(form): web::Form<NoteForm>) -> Response {
//!     let signer = match signing::confirm(&request, &form.signing).await {
//!         Ok(signer) => signer,
//!         Err(err) => return note_page(request, &form, Some(err)).await,
//!     };
//!     if !signer.has_permission(&NotePermission::WriteNotes) {
//!         return note_page(request, &form, Some(signer.not_allowed())).await;
//!     }
//!     // ... guarda la nota con `signer.user_id()` como autor ...
//!     let cx = Context::new(request.clone());
//!     signer
//!         .respond(&request, cx.route("/notes"))
//!         .await
//!         .with_message(&cx, MessageLevel::Info, Lc::n("Note saved."))
//! }
//! ```
//!
//! Varios registros a la vez se firman con una sola confirmación: basta con guardarlos todos con
//! el mismo `Signer`.
//!
//! # Firmar los cambios de un catálogo
//!
//! Los formularios de un catálogo de `pagetop-catalog` los pinta la extensión, no la aplicación.
//! Para que sus cambios se firmen, la aplicación implementa [`audit::Confirmation`], que pide la
//! firma en esos formularios y la confirma antes de guardar, y la declara en el catálogo con
//! `Catalog::with_confirmation(SignedChange)`. Quien firma y en calidad de qué lo hace llegan al
//! auditor con los cambios:
//!
//! ```rust,no_run
//! use pagetop::prelude::*;
//! use pagetop_seaorm::db::*;
//! use pagetop_user::prelude::*;
//! use pagetop_user::signing::{self, SigningError, SigningInput};
//!
//! use std::collections::HashMap;
//!
//! // Lo que recibe el auditor: `set.confirmation_data::<Signature>()`.
//! struct Signature {
//!     signed_by: i32,
//!     meaning: &'static str,
//! }
//!
//! struct SignedChange;
//!
//! fn signing_field(
//!     change: &audit::PendingChange,
//!     input: &SigningInput,
//!     error: Option<SigningError>,
//! ) -> Child {
//!     Child::with(
//!         SigningField::new()
//!             .with_meaning(Lc::n("author of the change"))
//!             .with_submit(match change.action() {
//!                 audit::AuditAction::Delete => Lc::n("Sign and delete"),
//!                 _ => Lc::none(),
//!             })
//!             .with_input(input)
//!             .with_error(error),
//!     )
//! }
//!
//! #[async_trait]
//! impl audit::Confirmation for SignedChange {
//!     fn control(
//!         &self,
//!         change: &audit::PendingChange,
//!         values: &HashMap<String, String>,
//!     ) -> Child {
//!         signing_field(change, &SigningInput::from_values(values), None)
//!     }
//!
//!     async fn confirm(
//!         &self,
//!         request: &HttpRequest,
//!         change: &audit::PendingChange,
//!         values: &HashMap<String, String>,
//!     ) -> Result<audit::Confirmed, Child> {
//!         let input = SigningInput::from_values(values);
//!         let signer = match signing::confirm(request, &input).await {
//!             Ok(signer) => signer,
//!             Err(err) => return Err(signing_field(change, &input, Some(err))),
//!         };
//!         if !signer.has_permission(change.permission()) {
//!             return Err(signing_field(change, &input, Some(signer.not_allowed())));
//!         }
//!         let signed_by = signer.user_id();
//!         Ok(audit::Confirmed::new(signed_by)
//!             .with_data(Signature {
//!                 signed_by,
//!                 meaning: "author",
//!             })
//!             .with_response(|request, to| async move { signer.respond(&request, to).await }))
//!     }
//! }
//! ```
//!
//! El cambio queda a nombre de quien firma, que tras «No soy ...» no es el usuario de la sesión:
//! por eso se comprueba su permiso, y por eso responde el `Signer`, que abre su sesión al terminar.
//! Si el cambio no llega a guardarse, se suelta y la sesión no cambia.
//!
//! [`audit::Confirmation`]: pagetop_seaorm::db::audit::Confirmation
//!
//! # Entrar en una pantalla
//!
//! La clave de firma también puede pedirse para entrar en una pantalla, en lugar de en cada
//! operación: quien entra se identifica una vez, y lo que hace después se atribuye a su sesión,
//! como siempre. No es una firma: lo que deba firmarse dentro lleva su propio campo de firma, que
//! la vuelve a pedir.
//!
//! La página de entrada lleva sólo el campo, con [`Purpose::Enter`]. Su *handler* confirma quién
//! entra como al firmar, y en vez de guardar una operación deja una marca en su sesión con
//! [`Signer::set_session_value()`]: en la de la petición o, tras «No soy ...», en la nueva de quien
//! entra, que así no tiene que identificarse dos veces. Las rutas de la pantalla se agrupan bajo un
//! prefijo con `routes.nest()`, con una capa que sin la marca lleva a la entrada, para que ninguna
//! se quede sin comprobarla.
//!
//! La marca dura lo que la sesión, que se cierra tras `idle_secs` de `[user.session]` sin usarla
//! (en toda la aplicación, no sólo en la pantalla), o tras `remember_idle_secs` si se inició con
//! «Recuérdame». Si la pantalla debe pedir la clave más a menudo, la marca puede ser el instante de
//! la entrada, que su capa compara con el actual. Cambiar de usuario abre otra sesión, sin ella.
//!
//! ```rust,no_run
//! use pagetop::prelude::*;
//! use pagetop_user::prelude::*;
//! use pagetop_user::signing::{self, Purpose, SigningError, SigningInput};
//!
//! #[derive(Clone, Copy, Debug)]
//! enum DonationPermission {
//!     Record,
//! }
//!
//! impl Permission for DonationPermission {
//!     fn key(&self) -> CowStr {
//!         "donations:record".into()
//!     }
//! }
//!
//! // Marca que deja en la sesión entrar en la pantalla.
//! const ENTERED: &str = "myapp.donations";
//!
//! struct Donations;
//!
//! #[async_trait]
//! impl Extension for Donations {
//!     fn configure_router(&self, routes: Routes) -> Routes {
//!         let screen = Router::new()
//!             .route("/", web::get(donations_page))
//!             .layer(web::middleware::from_fn(require_entry));
//!         routes
//!             .route(
//!                 "/donations-entry",
//!                 Access::Authenticated,
//!                 web::get(entry_get).post(entry_post),
//!             )
//!             .nest("/donations", Access::Permission(&DonationPermission::Record), screen)
//!     }
//! }
//!
//! // Sin la marca, cualquier ruta de la pantalla lleva a la entrada.
//! async fn require_entry(request: web::Request, next: web::middleware::Next) -> Response {
//!     let entered = request
//!         .extensions()
//!         .get::<Account>()
//!         .and_then(|account| account.session_value::<bool>(ENTERED))
//!         .unwrap_or(false);
//!     if entered {
//!         next.run(request).await
//!     } else {
//!         Redirect::see_other("/donations-entry")
//!     }
//! }
//!
//! async fn entry_page(
//!     request: HttpRequest,
//!     input: &SigningInput,
//!     error: Option<SigningError>,
//! ) -> Response {
//!     let signing = SigningField::new()
//!         .with_purpose(Purpose::Enter)
//!         .with_input(input)
//!         .with_error(error);
//!     let entry = Form::new()
//!         .with_method(form::Method::Post)
//!         .with_child(signing);
//!     Page::new(request).with_child(entry).render().await.into_response()
//! }
//!
//! async fn entry_get(request: HttpRequest) -> Response {
//!     entry_page(request, &SigningInput::default(), None).await
//! }
//!
//! async fn entry_post(
//!     request: HttpRequest,
//!     web::Form(input): web::Form<SigningInput>,
//! ) -> Response {
//!     let signer = match signing::confirm(&request, &input).await {
//!         Ok(signer) => signer,
//!         Err(err) => return entry_page(request, &input, Some(err)).await,
//!     };
//!     if !signer.has_permission(&DonationPermission::Record) {
//!         return entry_page(request, &input, Some(signer.not_allowed())).await;
//!     }
//!     if let Err(err) = signer.set_session_value(&request, ENTERED, true).await {
//!         return entry_page(request, &input, Some(err.into())).await;
//!     }
//!     signer.respond(&request, "/donations").await
//! }
//! # async fn donations_page() -> &'static str { "" }
//! ```
//!
//! # Niveles de comprobación
//!
//! Cada pantalla u operación puede pedir más o menos según lo crítica que sea:
//!
//! | Nivel                | Qué se pide                       | Qué asegura                                                                       | Cómo                                                                       |
//! |----------------------|-----------------------------------|-----------------------------------------------------------------------------------|----------------------------------------------------------------------------|
//! | Sesión               | Nada                              | Lo que se hace se atribuye al usuario de la sesión (en la auditoría, por ejemplo) | Sin campo de firma                                                         |
//! | Entrada              | La clave al entrar en la pantalla | Quien abre la pantalla es el usuario de la sesión, y lo de dentro se le atribuye  | [`Purpose::Enter`] (ver [Entrar en una pantalla](#entrar-en-una-pantalla)) |
//! | Firma                | La clave en cada operación        | Quien guarda es quien firma, en ese momento                                       | [`SigningField`] y [`confirm()`]                                           |
//! | Firma con contraseña | La contraseña en cada operación   | Que vuelve a autenticarse por completo                                            | [`Credential::Password`], en el campo y en [`confirm_with()`]              |
//!
//! Sin claves de firma (`enabled = false`), la entrada y los dos niveles de firma piden la
//! contraseña. Los niveles se combinan: una pantalla puede pedir la clave al entrar y otra vez en
//! las operaciones que se firman.
//!
//! El nivel de cada operación lo decide la aplicación, y lo fija su código al pintar el campo y al
//! confirmar la firma: ningún ajuste de la extensión lo cambia. Si la aplicación quiere que se
//! pueda ajustar, lee un ajuste propio y lo pasa a los dos.
//!
//! [`SigningField`]: crate::component::SigningField

use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use serde::Deserialize;
use serde_json::Value;
use thiserror::Error;

use std::collections::HashMap;

use crate::LOCALES_USER;
use crate::account::Account;
use crate::auth::NewSession;
use crate::config;
use crate::entity::user;
use crate::error::AuthError;
use crate::handlers;
use crate::mail::{Notice, send_external_notice, send_notice};
use crate::password;
use crate::provider;
use crate::session;
use crate::trail::{self, UserState};

// Longitud máxima de una clave de firma, y el mayor valor de `[user.signing] min_length`.
pub(crate) const MAX_LENGTH: usize = 16;

// Límites de validez de `[user.signing] min_length` y `max_failures`.
const MIN_LENGTH_FLOOR: usize = 4;
const MAX_FAILURES_RANGE: (u32, u32) = (1, 10);

// **< Purpose >************************************************************************************

/// Para qué se pide la clave de firma o la contraseña.
///
/// Sólo cambia los textos del campo de firma ([`SigningField`](crate::component::SigningField)):
/// [`confirm()`] comprueba lo mismo en los dos casos.
#[derive(AutoDefault, Clone, Copy, Debug, Eq, PartialEq)]
pub enum Purpose {
    /// Firmar la operación del formulario: «Firma: Ana García», «Firmar y guardar».
    #[default]
    Sign,
    /// Entrar en una pantalla: «Entrar como Ana García», «Entrar» (ver [Entrar en una
    /// pantalla](self#entrar-en-una-pantalla)).
    Enter,
}

// **< Credential >*********************************************************************************

/// Qué se pide para confirmar quién firma o entra.
///
/// Lo pide el campo de firma ([`SigningField::with_credential()`]) y lo exige [`confirm_with()`]:
/// los dos deben recibir la misma credencial.
///
/// [`SigningField::with_credential()`]: crate::component::SigningField::with_credential
#[derive(AutoDefault, Clone, Copy, Debug, Eq, PartialEq)]
pub enum Credential {
    /// La clave de firma, con las claves activadas (`[user.signing] enabled`); sin ellas, la
    /// contraseña. Es lo que exige [`confirm()`].
    #[default]
    Code,
    /// La contraseña, aunque estén activadas las claves de firma: para las operaciones que exigen
    /// volver a autenticarse por completo (ver [Niveles de
    /// comprobación](self#niveles-de-comprobación)).
    Password,
}

// **< SigningInput >*******************************************************************************

/// Lo que envía el campo de firma con el formulario.
///
/// La aplicación lo añade a los datos del formulario de la operación con `#[serde(flatten)]` (ver
/// el ejemplo del [módulo](self)), y lo pasa a [`confirm()`] y, si hay que volver a pintar el
/// formulario, a [`SigningField::with_input()`](crate::component::SigningField::with_input). Sus
/// campos se llaman `signing.*`, para no chocar con los del formulario. Las claves y las
/// contraseñas son [`util::SecretStr`]: no se escriben en las trazas.
#[derive(AutoDefault, Clone, Debug, Deserialize)]
pub struct SigningInput {
    // Botón «No soy ...».
    #[serde(rename = "signing.other")]
    other: Option<String>,
    // Botón «Soy ...», que tras «No soy ...» vuelve a pedir la firma del usuario de la sesión.
    #[serde(rename = "signing.cancel")]
    cancel: Option<String>,
    // Credenciales de otra persona, tras «No soy ...».
    #[serde(rename = "signing.username")]
    username: Option<String>,
    #[serde(rename = "signing.password")]
    password: Option<util::SecretStr>,
    // Clave de firma.
    #[serde(rename = "signing.code")]
    code: Option<util::SecretStr>,
    // Clave nueva, con la contraseña, si no hay una que se pueda usar.
    #[serde(rename = "signing.new_code")]
    new_code: Option<util::SecretStr>,
    #[serde(rename = "signing.confirm_code")]
    confirm_code: Option<util::SecretStr>,
}

impl SigningInput {
    /// Lo que ha enviado el campo de firma, leído de los valores de un formulario por su nombre.
    ///
    /// Es la forma de obtenerlo cuando el formulario no es de la aplicación, sino de una extensión
    /// que entrega sus valores así, como al confirmar los cambios de un catálogo (ver [Firmar los
    /// cambios de un catálogo](self#firmar-los-cambios-de-un-catálogo)). Los valores de los demás
    /// campos no cuentan.
    pub fn from_values(values: &HashMap<String, String>) -> Self {
        let text = |name: &str| values.get(name).cloned();
        let secret = |name: &str| text(name).map(util::SecretStr::new);
        SigningInput {
            other: text("signing.other"),
            cancel: text("signing.cancel"),
            username: text("signing.username"),
            password: secret("signing.password"),
            code: secret("signing.code"),
            new_code: secret("signing.new_code"),
            confirm_code: secret("signing.confirm_code"),
        }
    }

    // Si lo enviado pide las credenciales de otra persona: se ha pulsado «No soy ...» o se han
    // enviado ya, y no se ha pulsado «Soy ...».
    pub(crate) fn other_requested(&self) -> bool {
        self.cancel.is_none() && (self.other.is_some() || self.username.is_some())
    }

    // El usuario que se ha escrito tras «No soy ...», si se ha enviado ese formulario.
    pub(crate) fn username(&self) -> Option<&str> {
        self.username.as_deref()
    }
}

// **< SigningError >*******************************************************************************

/// Por qué no se ha firmado la operación.
///
/// Lo devuelve [`confirm()`] si no confirma quién firma, y [`Signer::not_allowed()`] si quien firma
/// no puede hacer la operación.
///
/// En todos los casos no se guarda nada: la aplicación vuelve a pintar el formulario con lo escrito
/// y pasa el error al campo de firma ([`SigningField::with_error()`]), que muestra el mensaje y
/// pide lo que corresponda.
///
/// [`SigningField::with_error()`]: crate::component::SigningField::with_error
#[derive(Debug, Error)]
pub enum SigningError {
    /// Se ha pulsado «No soy ...»: el campo pide ahora el usuario y la contraseña de quien firma.
    #[error("another person is going to sign")]
    OtherSigner,

    /// Se ha pulsado «Soy ...» tras «No soy ...»: el campo vuelve a pedir la firma del usuario de
    /// la sesión.
    #[error("the session user is going to sign")]
    SessionSigner,

    /// La clave de firma no es correcta; quedan los intentos indicados antes de que se desactive.
    #[error("wrong signing code, {0} attempts left")]
    WrongCode(u32),

    /// La cuenta no tiene una clave de firma que se pueda usar: aún no la ha creado, o se ha
    /// desactivado tras demasiados fallos (también con este intento). El campo pide la contraseña
    /// y una clave nueva. También llega si los intentos en curso, sumados a los fallos, ya llegan
    /// al límite (varios envíos a la vez): la clave vuelve a valer si los que están en curso
    /// aciertan o se retiran.
    #[error("the account has no usable signing code")]
    NewCodeRequired,

    /// Quien ha firmado no puede hacer la operación (ver [`Signer::not_allowed()`]). La sesión no
    /// cambia, y el campo vuelve a pedir la firma de su usuario.
    #[error("the signer is not allowed to do this operation")]
    NotAllowed {
        /// Nombre de quien ha firmado, para el mensaje.
        name: String,
        /// Fallos que tenía su clave de firma al acertar, de los que avisa el campo.
        failed_attempts: u32,
    },

    /// La contraseña no es correcta, la cuenta está bloqueada, la clave nueva no es válida...
    #[error(transparent)]
    Auth(#[from] AuthError),
}

// **< Signer >*************************************************************************************

/// Quien firma una operación, confirmado por [`confirm()`].
///
/// Es el usuario de la sesión o, tras «No soy ...», la persona que se ha identificado. En este
/// caso ya tiene una sesión abierta, que sólo llega al navegador con [`respond()`](Self::respond):
/// si la operación no se guarda (no puede hacerla, falla al guardar...), basta con no llamarlo, y
/// la sesión se cierra al soltar el `Signer`.
pub struct Signer {
    account: Account,
    // La sesión de quien firma, si no es el usuario de la sesión de la petición.
    session: Option<NewSession>,
    // Fallos que tenía su clave de firma al acertar con ella.
    failed_attempts: u32,
}

impl Signer {
    /// Identificador de la cuenta que firma, para registrarlo con la operación.
    pub fn user_id(&self) -> i32 {
        self.account.id()
    }

    /// Si quien firma tiene el permiso indicado, como
    /// [`Account::has_permission()`](crate::account::Account::has_permission).
    ///
    /// El acceso de la ruta sólo se ha comprobado para el usuario de la sesión, no para otra
    /// persona que firme en su lugar: el *handler* comprueba siempre con el `Signer` el permiso de
    /// la operación.
    pub fn has_permission(&self, perm: PermissionRef) -> bool {
        self.account.has_permission(perm)
    }

    /// El error para volver a pintar el formulario cuando quien firma no puede hacer la operación.
    /// Si era otra persona, su sesión se cierra, y la de la petición sigue como estaba. Si su clave
    /// de firma tenía fallos al acertar, el campo avisa de ellos, como lo haría
    /// [`respond()`](Self::respond) en la página siguiente.
    pub fn not_allowed(self) -> SigningError {
        // Si ha firmado otra persona, no se avisa aquí de los fallos de su clave: la sesión sigue
        // siendo de otro usuario. Se le avisará cuando se abra una suya.
        SigningError::NotAllowed {
            name: self.account.display().to_owned(),
            failed_attempts: self.failed_attempts,
        }
    }

    /// Guarda `value` con la clave `key` en los datos de la sesión de quien firma, como
    /// [`session::set_value()`](crate::session::set_value): en la de la petición o, si ha firmado
    /// otra persona, en la que se le ha abierto, que llega al navegador con
    /// [`respond()`](Self::respond).
    ///
    /// Sirve para recordar en su sesión lo que acaba de confirmar, como que ha entrado en una
    /// pantalla (ver [Entrar en una pantalla](self#entrar-en-una-pantalla)). Se llama antes de
    /// `respond()`, y falla como `session::set_value()`.
    pub async fn set_session_value(
        &self,
        request: &HttpRequest,
        key: impl Into<String>,
        value: impl Into<Value>,
    ) -> Result<(), AuthError> {
        let Some(new_session) = &self.session else {
            return session::set_value(request, key, value).await;
        };
        if request.method().is_safe() {
            return Err(AuthError::SessionWriteFromSafeMethod);
        }
        let (sid, user_id) = (new_session.sid.clone(), self.account.id());
        session::write_session_value(sid, user_id, key.into(), Some(value.into())).await
    }

    /// Respuesta tras guardar la operación firmada: lleva a `to`, con una redirección `303` o, con
    /// HTMX, con `HX-Redirect`, para que el navegador cargue la página entera en lugar de ponerla
    /// en el elemento que envió el formulario.
    ///
    /// Si ha firmado otra persona, abre en el navegador su sesión y cierra la anterior, como al
    /// cambiar de usuario, y la página siguiente se pinta ya para ella. Se llama sólo después de
    /// comprobar que puede hacer la operación y de guardarla.
    ///
    /// La respuesta admite mensajes para la página siguiente (ver
    /// [`ResponseExt::with_message()`](pagetop::response::ResponseExt::with_message)). Lleva ya uno
    /// que avisa a quien firma de los fallos de su clave de firma, si los tenía al acertar con ella
    /// o si ha firmado en lugar de otra persona y la suya los tiene (ver el [módulo](self)).
    pub async fn respond(mut self, request: &HttpRequest, to: impl Into<RoutePath>) -> Response {
        let response = match self.session.take() {
            Some(session) => handlers::auth::open_session(request, to, &session).await,
            None => handlers::auth::redirect(request, to),
        };
        if self.failed_attempts == 0 {
            return response;
        }
        let cx = Context::new(request.clone());
        let warning = failures_warning(self.failed_attempts);
        response.with_message(&cx, MessageLevel::Warning, warning)
    }

    // Cierra la sesión que se abrió para firmar y que ya no se va a usar.
    async fn close(&mut self) {
        if let Some(session) = self.session.take() {
            close_session(session).await;
        }
    }
}

impl Drop for Signer {
    fn drop(&mut self) {
        if let Some(session) = self.session.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            runtime.spawn(close_session(session));
        }
    }
}

async fn close_session(session: NewSession) {
    if let Err(err) = session::destroy_session(&session.sid).await {
        trace::error!("Cannot close an unused signing session: {err}");
    }
}

// Aviso de los fallos que tiene la clave de firma desde la última vez que se acertó con ella.
pub(crate) fn failures_warning(failed_attempts: u32) -> Lc {
    Lc::t("msg-signing-code-failures", &LOCALES_USER).with_number("n", failed_attempts)
}

// Aviso para `user` al abrir una sesión suya: los fallos que tiene su clave de firma o, si la han
// desactivado, que elija otra. `Lc::none()` si no hay nada que avisar, o sin claves de firma.
pub(crate) fn sign_in_warning(user: &user::Model) -> Lc {
    if !config::SETTINGS.signing.enabled {
        return Lc::none();
    }
    match (CodeState::of_user(user), user.signing_code_failures) {
        (CodeState::Disabled, _) => Lc::t("msg-signing-code-disabled", &LOCALES_USER),
        (CodeState::Usable, failures @ 1..) => failures_warning(failures.unsigned_abs()),
        _ => Lc::none(),
    }
}

// **< confirm >************************************************************************************

/// Confirma quién firma la operación con lo que ha enviado el campo de firma.
///
/// Se llama en el *handler* después de comprobar el resto del formulario y antes de abrir la
/// transacción de la operación, no dentro: anota los intentos en la cuenta con su propia conexión a
/// la base de datos (ver [`confirm_password()`](crate::password::confirm_password)).
///
/// Según lo enviado, comprueba la clave de firma del usuario de la sesión, su contraseña (sin
/// claves de firma), su contraseña y su clave nueva (que se guarda ya, aunque la operación no
/// llegue a guardarse), o el usuario y la contraseña de otra persona, que cuentan como un inicio de
/// sesión. Si alguien escribe ahí las del propio usuario de la sesión, firma éste.
///
/// Falla con [`SigningError::OtherSigner`] si se ha pulsado «No soy ...»,
/// [`SigningError::SessionSigner`] si después se ha pulsado «Soy ...», [`SigningError::WrongCode`]
/// si la clave no es correcta, [`SigningError::NewCodeRequired`] si no hay una clave que se pueda
/// usar, y [`SigningError::Auth`] con el error de la contraseña o del inicio de sesión (como
/// [`AuthError::InvalidCredentials`] o [`AuthError::AccountLocked`]), de una clave que no cumple
/// las reglas, la tecleada o la nueva ([`AuthError::InvalidSigningCode`]), de una nueva que no
/// coincide con su confirmación ([`AuthError::SigningCodeMismatch`]), si la petición no tiene
/// sesión ([`AuthError::NoSession`]) o si no puede cambiar estado, como un `GET`
/// ([`AuthError::SigningFromSafeMethod`]).
pub async fn confirm(request: &HttpRequest, input: &SigningInput) -> Result<Signer, SigningError> {
    confirm_with(request, input, Credential::Code).await
}

/// Como [`confirm()`], pero exige la credencial indicada.
///
/// Con [`Credential::Password`] comprueba la contraseña aunque estén activadas las claves de firma,
/// y una clave enviada en su lugar no vale.
///
/// El campo de firma del formulario recibe la misma ([`SigningField::with_credential()`]), para
/// pedir lo que aquí se exige.
///
/// [`SigningField::with_credential()`]: crate::component::SigningField::with_credential
pub async fn confirm_with(
    request: &HttpRequest,
    input: &SigningInput,
    credential: Credential,
) -> Result<Signer, SigningError> {
    if request.method().is_safe() {
        return Err(AuthError::SigningFromSafeMethod.into());
    }
    let account = request.extension::<Account>().ok_or(AuthError::NoSession)?;
    if input.cancel.is_some() {
        return Err(SigningError::SessionSigner);
    }
    if input.other.is_some() {
        return Err(SigningError::OtherSigner);
    }
    let empty = util::SecretStr::default();
    let password = input.password.as_ref().unwrap_or(&empty);
    if let Some(username) = &input.username {
        return other_signer(request, account, username, password).await;
    }

    let user_id = account.id();
    let mut failed_attempts = 0;
    if !config::SETTINGS.signing.enabled || credential == Credential::Password {
        password::confirm_password(user_id, password).await?;
    } else if let Some(new_code) = &input.new_code {
        let confirm_code = input.confirm_code.as_ref().unwrap_or(&empty);
        set_code(request, user_id, password, new_code, confirm_code).await?;
    } else {
        failed_attempts = check_code(user_id, input.code.as_ref().unwrap_or(&empty)).await?;
    }
    Ok(Signer {
        account: account.clone(),
        session: None,
        failed_attempts,
    })
}

// Firma otra persona, tras «No soy ...»: inicia sesión con sus credenciales, sin «Recuérdame» y con
// los límites de intentos de cualquier inicio de sesión. La sesión no llega al navegador hasta
// `Signer::respond()`.
async fn other_signer(
    request: &HttpRequest,
    account: &Account,
    username: &str,
    password: &util::SecretStr,
) -> Result<Signer, SigningError> {
    let new_session = handlers::auth::sign_in(request, username, password, false).await?;
    let sid = new_session.sid.clone();
    // Desde aquí, si no se usa la sesión, se cierra al soltar el `Signer`.
    let mut signer = Signer {
        account: account.clone(),
        session: Some(new_session),
        failed_attempts: 0,
    };
    let (_, other, _) = session::load_user_from_session(&sid).await;
    match other {
        Some(other) if other.id() == account.id() => {
            signer.close().await;
            Ok(signer)
        }
        Some(other) => {
            signer.account = other;
            Ok(signer)
        }
        None => Err(AuthError::NoSession.into()),
    }
}

// **< Claves de firma >****************************************************************************

// Si la cuenta tiene una clave de firma que se pueda usar.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CodeState {
    // Aún no la ha creado.
    Missing,
    // Se ha desactivado tras `max_failures` fallos seguidos.
    Disabled,
    Usable,
}

impl CodeState {
    // Estado de la clave de firma de una cuenta ya leída.
    pub(crate) fn of_user(user: &user::Model) -> Self {
        CodeState::of(user.signing_code_hash.is_some(), user.signing_code_failures)
    }

    fn of(has_code: bool, failures: i32) -> Self {
        if !has_code {
            CodeState::Missing
        } else if failures < max_failures() {
            CodeState::Usable
        } else {
            CodeState::Disabled
        }
    }
}

// Estado de la clave de firma de la cuenta `user_id`. Un error de la base de datos queda en las
// trazas.
pub(crate) async fn code_state(user_id: i32) -> Result<CodeState, DbErr> {
    let row: Option<(Option<String>, i32)> = user::Entity::find_by_id(user_id)
        .select_only()
        .column(user::Column::SigningCodeHash)
        .column(user::Column::SigningCodeFailures)
        .into_tuple()
        .one(dbconn())
        .await
        .inspect_err(|err| {
            trace::error!("Cannot read the signing code of user {user_id}: {err}")
        })?;
    Ok(row.map_or(CodeState::Missing, |(hash, failures)| {
        CodeState::of(hash.is_some(), failures)
    }))
}

// Crea o cambia la clave de firma de la cuenta `user_id`, con su contraseña actual, que cuenta para
// el bloqueo por intentos fallidos (ver `password::confirm_password()`). La clave nueva se
// comprueba antes que la contraseña: un error al teclearla no gasta un intento. La clave empieza
// sin fallos, el cambio se entrega a los auditores como un campo de la cuenta, en su misma
// transacción, y se avisa a la dirección de la cuenta, como al cambiar la contraseña: quien sepa
// la contraseña podría crear una clave sin que su titular lo supiera. El aviso le pide cambiar la
// contraseña y después la clave, que no depende de ella; si la contraseña se gestiona fuera de la
// aplicación, lleva a cambiarla allí.
pub(crate) async fn set_code(
    request: &HttpRequest,
    user_id: i32,
    password: &util::SecretStr,
    new_code: &util::SecretStr,
    confirm_code: &util::SecretStr,
) -> Result<(), AuthError> {
    let min = config::SETTINGS.signing.min_length;
    let code = normalized(new_code, min)?;
    if !normalized(confirm_code, min).is_ok_and(|confirm| confirm.expose() == code.expose()) {
        return Err(AuthError::SigningCodeMismatch);
    }
    password::confirm_password(user_id, password).await?;
    let hash = password::hash_password_async(code.expose()).await?;

    let user = transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            let before = UserState::locked(txn, user_id).await?;
            let user = user::ActiveModel {
                id: Set(user_id),
                signing_code_hash: Set(Some(hash)),
                signing_code_failures: Set(0),
                updated_at: Set(Utc::now()),
                ..Default::default()
            }
            .update(txn)
            .await?;
            let after = UserState::read(txn, user_id).await?;
            let change = trail::user_change(Some(&before), &after);
            trail::deliver(txn, Some(user_id), change).await?;
            Ok(user)
        })
    })
    .await
    .map_err(flatten_txn_err)?;
    // El aviso se prepara en su propia tarea, como la retirada de un intento: si la petición se
    // interrumpe mientras se mira quién gestiona la contraseña, la clave ya está guardada y el
    // aviso debe salir igual.
    let request = request.clone();
    let _ = tokio::spawn(async move {
        match provider::reset_forbidden(&user).await {
            Some((provider, help)) => {
                let notice = Notice::SigningCodeSavedExternally;
                send_external_notice(&request, notice, &user, provider, help);
            }
            None => send_notice(&request, Notice::SigningCodeSaved, &user),
        }
    })
    .await;
    Ok(())
}

// Comprueba la clave de firma de la cuenta `user_id`. El intento se anota antes de comprobarla, con
// la fila de la cuenta bloqueada, y se rechaza sin comprobarla si ya suma `max_failures` entre
// fallos e intentos en curso: así nunca se comprueban más claves, tampoco con intentos simultáneos,
// como con la contraseña (ver `auth::PendingAttempt`). Un acierto pone el recuento a cero y
// devuelve los fallos que tenía, para avisar de ellos a quien firma.
async fn check_code(user_id: i32, code: &util::SecretStr) -> Result<u32, SigningError> {
    // Una clave guardada sigue valiendo aunque después se haya subido `min_length`; y ninguna tiene
    // menos de `MIN_LENGTH_FLOOR` caracteres, así que lo que no llega no gasta un intento.
    let code = normalized(code, MIN_LENGTH_FLOOR)?;
    let max = max_failures();
    let (mut attempt, hash) = CodeAttempt::start(user_id, max).await?;
    if password::verify_password_async(code.expose(), &hash).await {
        let failed_attempts = attempt.succeed().await?;
        if password::needs_rehash(&hash) {
            rehash_code(user_id, &code, &hash).await;
        }
        return Ok(failed_attempts);
    }
    let failures = attempt.fail().await?;
    match u32::try_from(max - failures) {
        Ok(remaining) if remaining > 0 => Err(SigningError::WrongCode(remaining)),
        _ => Err(SigningError::NewCodeRequired),
    }
}

// Vuelve a cifrar la clave de firma de la cuenta `user_id` con los costes configurados, como la
// contraseña al iniciar sesión: es la única ocasión en que se conoce. Sólo sustituye el *hash*
// comprobado, `old_hash`, así que no pisa una clave que se haya cambiado entretanto. Un fallo no
// impide firmar, porque la clave sigue valiendo con el *hash* anterior: se registra en las trazas y
// se vuelve a intentar en el siguiente acierto.
async fn rehash_code(user_id: i32, code: &util::SecretStr, old_hash: &str) {
    let rehashed = async {
        let hash = password::hash_password_async(code.expose()).await?;
        user::Entity::update_many()
            .col_expr(user::Column::SigningCodeHash, query::Expr::value(hash))
            .filter(user::Column::Id.eq(user_id))
            .filter(user::Column::SigningCodeHash.eq(old_hash))
            .exec(dbconn())
            .await?;
        Ok::<_, AuthError>(())
    };
    if let Err(err) = rehashed.await {
        trace::error!("Cannot rehash the signing code of user {user_id}: {err}");
    }
}

// La clave tal como se guarda y se compara: sin espacios alrededor y en mayúsculas, que así no se
// distinguen de las minúsculas. Falla si no tiene de `min` a `MAX_LENGTH` letras de la A a la Z o
// dígitos; el error indica siempre la longitud mínima configurada.
fn normalized(code: &util::SecretStr, min: usize) -> Result<util::SecretStr, AuthError> {
    let code = util::SecretStr::new(code.expose().trim().to_ascii_uppercase());
    if (min..=MAX_LENGTH).contains(&code.len())
        && code
            .expose()
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        Ok(code)
    } else {
        Err(AuthError::InvalidSigningCode {
            min: config::SETTINGS.signing.min_length,
            max: MAX_LENGTH,
        })
    }
}

fn max_failures() -> i32 {
    i32::try_from(config::SETTINGS.signing.max_failures).unwrap_or(i32::MAX)
}

// **< Intentos de la clave de firma >**************************************************************

// Intento en curso de comprobar la clave de firma de una cuenta, anotado en sus fallos hasta que
// acierta o se queda como fallo. Si se interrumpe antes, se retira al soltarlo, como
// `auth::PendingAttempt`: unos cuantos reenvíos del formulario no deben desactivar la clave.
struct CodeAttempt {
    // La cuenta en la que está anotado, mientras lo está.
    user_id: Option<i32>,
}

impl CodeAttempt {
    // Anota un intento en curso y devuelve, con él, el *hash* de la clave. Falla con
    // `SigningError::NewCodeRequired` si la cuenta no tiene clave, o si sus fallos y los intentos
    // en curso ya suman `max`.
    async fn start(user_id: i32, max: i32) -> Result<(Self, String), SigningError> {
        let hash = update_failures(user_id, move |code| match code {
            Some(code) if code.failures < max => (Some(code.failures + 1), Some(code.hash.clone())),
            _ => (None, None),
        })
        .await?
        .ok_or(SigningError::NewCodeRequired)?;
        let attempt = CodeAttempt {
            user_id: Some(user_id),
        };
        Ok((attempt, hash))
    }

    // El intento ha acertado: los fallos vuelven a cero. Devuelve los que había, sin contar este
    // intento (sí los que sigan en curso, que aún pueden fallar). Sigue anotado hasta que se guarda
    // el acierto, para que se retire si no se puede guardar o si la petición se interrumpe antes,
    // como al iniciar sesión.
    async fn succeed(&mut self) -> Result<u32, AuthError> {
        let Some(user_id) = self.user_id else {
            return Ok(0);
        };
        let failed = update_failures(user_id, |code| {
            let failed = code.map_or(0, |code| code.failures - 1);
            (Some(0), u32::try_from(failed).unwrap_or(0))
        })
        .await?;
        self.user_id = None;
        Ok(failed)
    }

    // El intento ha fallado: se queda como fallo. Devuelve los fallos y los intentos en curso que
    // suma ahora la clave. Si otro intento ha acertado entretanto, éste es el único fallo.
    async fn fail(&mut self) -> Result<i32, AuthError> {
        let Some(user_id) = self.user_id.take() else {
            return Ok(0);
        };
        update_failures(user_id, |code| {
            let failures = code.map_or(0, |code| code.failures.max(1));
            (Some(failures), failures)
        })
        .await
    }
}

impl Drop for CodeAttempt {
    fn drop(&mut self) {
        if let Some(user_id) = self.user_id.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            runtime.spawn(withdraw_attempt(user_id));
        }
    }
}

// Retira un intento en curso que no ha terminado. Si no se puede, se queda como un fallo más.
async fn withdraw_attempt(user_id: i32) {
    let withdrawn = update_failures(user_id, |code| {
        (code.map(|code| (code.failures - 1).max(0)), ())
    });
    if let Err(err) = withdrawn.await {
        trace::error!("Cannot withdraw a signing code attempt of user {user_id}: {err}");
    }
}

// La clave de firma de una cuenta, tal como está guardada.
struct StoredCode {
    hash: String,
    // Fallos seguidos más intentos en curso.
    failures: i32,
}

// Aplica `next` a la clave de firma de la cuenta `user_id`, leída con la fila de la cuenta
// bloqueada, como los intentos de la contraseña: con intentos simultáneos, cada uno parte de lo que
// han dejado los demás. `next` recibe la clave, si la hay, y devuelve sus nuevos fallos (`None`
// para dejarlos como están) y lo que se devuelve.
async fn update_failures<T, F>(user_id: i32, next: F) -> Result<T, AuthError>
where
    F: FnOnce(Option<&StoredCode>) -> (Option<i32>, T) + Send + 'static,
    T: Send + 'static,
{
    transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            let row: Option<(Option<String>, i32)> = user::Entity::find_by_id(user_id)
                .select_only()
                .column(user::Column::SigningCodeHash)
                .column(user::Column::SigningCodeFailures)
                .lock(trail::modify_lock(txn.get_database_backend()))
                .into_tuple()
                .one(txn)
                .await?;
            let code = row.and_then(|(hash, failures)| {
                Some(StoredCode {
                    hash: hash?,
                    failures,
                })
            });
            let (failures, result) = next(code.as_ref());
            if let (Some(failures), Some(_)) = (failures, code) {
                user::Entity::update_many()
                    .col_expr(
                        user::Column::SigningCodeFailures,
                        query::Expr::value(failures),
                    )
                    .filter(user::Column::Id.eq(user_id))
                    .exec(txn)
                    .await?;
            }
            Ok(result)
        })
    })
    .await
    .map_err(flatten_txn_err)
}

// **< Ajustes >************************************************************************************

// Comprueba al arrancar los límites de `[user.signing]`.
pub(crate) fn check_settings() -> Result<(), AuthError> {
    let cfg = &config::SETTINGS.signing;
    check_range(
        "user.signing.min_length",
        u64::try_from(cfg.min_length).unwrap_or(u64::MAX),
        MIN_LENGTH_FLOOR as u64,
        MAX_LENGTH as u64,
    )?;
    check_range(
        "user.signing.max_failures",
        u64::from(cfg.max_failures),
        u64::from(MAX_FAILURES_RANGE.0),
        u64::from(MAX_FAILURES_RANGE.1),
    )
}

fn check_range(key: &'static str, value: u64, min: u64, max: u64) -> Result<(), AuthError> {
    if (min..=max).contains(&value) {
        return Ok(());
    }
    Err(AuthError::InvalidSetting {
        key,
        source: Box::new(AuthError::OutOfRange { value, min, max }),
    })
}

#[cfg(test)]
mod tests {
    use super::{MAX_FAILURES_RANGE, MAX_LENGTH, MIN_LENGTH_FLOOR, SigningInput, check_range};

    use std::collections::HashMap;

    // Both ways of reading the field give the same input: each value under its own name.
    #[test]
    fn the_input_is_the_same_from_a_form_or_from_its_values() {
        let names = [
            "signing.other",
            "signing.cancel",
            "signing.username",
            "signing.password",
            "signing.code",
            "signing.new_code",
            "signing.confirm_code",
        ];
        let describe = |input: &SigningInput| {
            let secret =
                |s: &Option<pagetop::util::SecretStr>| s.as_ref().map(|s| s.expose().to_owned());
            [
                input.other.clone(),
                input.cancel.clone(),
                input.username.clone(),
                secret(&input.password),
                secret(&input.code),
                secret(&input.new_code),
                secret(&input.confirm_code),
            ]
        };
        for (i, name) in names.iter().enumerate() {
            let values = HashMap::from([
                ((*name).to_owned(), "x".to_owned()),
                ("code".to_owned(), "a column of the catalog".to_owned()),
            ]);
            let from_values = describe(&SigningInput::from_values(&values));
            let json = serde_json::json!({ *name: "x" });
            let from_form = describe(&serde_json::from_value(json).unwrap());
            let mut expected: [Option<String>; 7] = Default::default();
            expected[i] = Some("x".to_owned());
            assert_eq!(from_values, expected, "{name}");
            assert_eq!(from_form, expected, "{name}");
        }
    }

    #[test]
    fn out_of_range_settings_name_the_key_and_the_range() {
        let (min, max) = (MIN_LENGTH_FLOOR as u64, MAX_LENGTH as u64);
        let err = check_range("user.signing.min_length", 3, min, max).unwrap_err();
        assert_eq!(
            err.to_string(),
            "invalid setting \"user.signing.min_length\""
        );
        let source = std::error::Error::source(&err).map(ToString::to_string);
        assert_eq!(source.as_deref(), Some("3 is not between 4 and 16"));
        assert!(check_range("user.signing.min_length", 4, min, max).is_ok());
        assert!(check_range("user.signing.min_length", 16, min, max).is_ok());
        assert!(check_range("user.signing.min_length", 17, min, max).is_err());

        let (min, max) = (MAX_FAILURES_RANGE.0.into(), MAX_FAILURES_RANGE.1.into());
        assert!(check_range("user.signing.max_failures", 0, min, max).is_err());
        assert!(check_range("user.signing.max_failures", 1, min, max).is_ok());
        assert!(check_range("user.signing.max_failures", 10, min, max).is_ok());
        assert!(check_range("user.signing.max_failures", 11, min, max).is_err());
    }
}
