//! Campo de firma de las operaciones (ver el módulo `signing`).

use pagetop::prelude::*;

use crate::account::Account;
use crate::component::error_banner;
use crate::error::AuthError;
use crate::handlers::admin::map_auth_error;
use crate::handlers::auth::login_error_key;
use crate::signing::{
    self, CodeState, Credential, MAX_LENGTH, Purpose, SigningError, SigningInput,
};
use crate::{LOCALES_USER, config};

/// Campo de firma de una operación, para el formulario que la guarda.
///
/// Va al final del formulario, en lugar de su botón de guardar: muestra quién firma, pide su
/// credencial y trae sus propios botones. Con la sesión de Ana abierta, por ejemplo:
///
/// ```text
/// Firma: Ana García, responsable de la entrevista
/// Clave de firma: [______]
/// [Firmar y guardar]  [No soy Ana García]
/// ```
///
/// Quien firma es el usuario de la sesión, con su nombre visible (o su nombre de usuario, si no lo
/// tiene); la aplicación sólo añade en calidad de qué firma
/// ([`with_meaning()`](Self::with_meaning)). Lo que pide depende de
/// [`[user.signing]`](crate::config::SigningSettings) y de la cuenta:
///
/// - **Su clave de firma**, si tiene una que se pueda usar.
/// - **Su contraseña**, sin claves de firma o con [`Credential::Password`]
///   ([`with_credential()`](Self::with_credential)).
/// - **Su contraseña y una clave nueva**, dos veces, si aún no tiene clave o se le ha desactivado
///   tras demasiados fallos. La clave se crea al firmar.
/// - **El usuario y la contraseña de quien va a firmar**, tras «No soy Ana García».
///
/// «Firmar y guardar» envía el formulario con la credencial. «No soy Ana García» lo envía sin
/// guardar nada (y sin que el navegador lo valide), para que vuelva con lo escrito y pida las
/// credenciales de otra persona. Si firma entonces Luis y puede hacer la operación, se guarda con
/// su firma y la sesión pasa a ser de Luis; si no puede, vuelve a pedir la firma de Ana. En lugar
/// de «No soy Ana García», el campo trae entonces «Soy Ana García», que también envía sin guardar
/// nada y vuelve a pedir la firma de Ana.
///
/// El campo no comprueba nada: sólo pinta y envía. El *handler* confirma la firma con
/// [`signing::confirm()`], comprueba con el [`Signer`](signing::Signer) que devuelve que quien
/// firma puede hacer la operación y, tras guardarla, responde con
/// [`Signer::respond()`](signing::Signer::respond). Si algo falla, vuelve a pintar el formulario
/// con lo escrito ([`with_input()`](Self::with_input)) y el error
/// ([`with_error()`](Self::with_error)). El módulo [`signing`] lo explica con un ejemplo.
///
/// Con [`Purpose::Enter`] ([`with_purpose()`](Self::with_purpose)) pide lo mismo para entrar en
/// una pantalla, con sus textos: «Entrar como Ana García», «Entrar» (ver [Entrar en una
/// pantalla](crate::signing#entrar-en-una-pantalla)).
///
/// Funciona sin JavaScript y sólo se muestra con una sesión iniciada. Las claves y las contraseñas
/// nunca se vuelven a pintar.
#[derive(AutoDefault, Clone, Debug, Getters)]
pub struct SigningField {
    /// Devuelve identificador, clases CSS, atributos HTML y valores extra del componente.
    props: Props,
    /// Devuelve en calidad de qué se firma.
    meaning: Lc,
    /// Devuelve para qué se pide la firma.
    #[getters(copy)]
    purpose: Purpose,
    /// Devuelve qué se pide para confirmar la firma.
    #[getters(copy)]
    credential: Credential,
    /// Devuelve el texto propio del botón que firma, si tiene.
    submit: Lc,
    // Usuario escrito tras «No soy ...», para volver a pintarlo.
    #[getters(skip)]
    username: Option<String>,
    // Si lo enviado pide las credenciales de otra persona (ver `SigningInput::other_requested()`):
    // se piden también si el formulario vuelve por un error de sus otros campos, sin llegar a
    // confirmar la firma.
    #[getters(skip)]
    other_requested: bool,
    // Si se piden las credenciales de otra persona, cuando el error lo decide; si no, se piden si
    // lo enviado las pide.
    #[getters(skip)]
    asks_other: Option<bool>,
    #[getters(skip)]
    problem: Problem,
}

// El mensaje del error con el que vuelve el formulario.
#[derive(AutoDefault, Clone, Debug)]
enum Problem {
    #[default]
    None,
    // El mismo, pida lo que pida el campo.
    Message(Lc),
    // Quien firma no puede hacer la operación; su nombre y los fallos que tenía su clave de firma
    // al acertar. El mensaje depende de para qué se pide la firma, que puede establecerse después
    // del error.
    NotAllowed {
        name: String,
        failed_attempts: u32,
    },
    // Un error de las credenciales, cuyo mensaje depende de si eran las de otra persona.
    Auth {
        session: Lc,
        other: Lc,
    },
}

// Lo que pide el campo.
enum Ask {
    Code,
    Password,
    NewCode(CodeState),
    Other,
}

#[async_trait]
impl Component for SigningField {
    fn new() -> Self {
        Self::default()
    }

    fn id(&self) -> Option<String> {
        self.props.get_id()
    }

    fn setup(&mut self, _cx: &mut Context) {
        self.alter_prop(PropsOp::prepend_classes("user-signing"));
    }

    fn is_renderable(&self, cx: &Context) -> bool {
        cx.request()
            .is_some_and(|request| request.extension::<Account>().is_some())
    }

    async fn prepare(&self, cx: &mut Context) -> Result<Markup, ComponentError> {
        let Some(account) = cx
            .request()
            .and_then(|request| request.extension::<Account>())
            .cloned()
        else {
            return Ok(html! {});
        };
        // La contraseña aunque haya claves de firma, para explicar por qué no se pide la clave.
        let password_required =
            config::SETTINGS.signing.enabled && self.credential() == Credential::Password;
        let ask = if self.asks_other.unwrap_or(self.other_requested) {
            Ask::Other
        } else if !config::SETTINGS.signing.enabled || password_required {
            Ask::Password
        } else {
            match signing::code_state(account.id()).await {
                Ok(CodeState::Usable) => Ask::Code,
                Ok(state) => Ask::NewCode(state),
                Err(_) => return Err(ComponentError::new("cannot read the signing code")),
            }
        };
        let name = account.display().to_owned();
        // Tras un error o «No soy ...», el campo es lo que hay que rellenar.
        let focus = !matches!(self.problem, Problem::None) || self.asks_other.is_some();

        let texts = Texts::of(self.purpose());
        let legend = match (&ask, self.meaning().lookup(cx)) {
            (Ask::Other, _) => Lc::t(texts.other, &LOCALES_USER),
            (_, Some(meaning)) => Lc::t(texts.as_meaning, &LOCALES_USER)
                .with_arg("name", name.clone())
                .with_arg("meaning", meaning),
            (_, None) => Lc::t(texts.as_name, &LOCALES_USER).with_arg("name", name.clone()),
        };
        let lengths = |key: &'static str| {
            Lc::t(key, &LOCALES_USER)
                .with_arg("min", config::SETTINGS.signing.min_length.to_string())
                .with_arg("max", MAX_LENGTH.to_string())
        };
        let help = match &ask {
            Ask::Password if password_required => Lc::t("signing-help-password", &LOCALES_USER),
            Ask::Code | Ask::Password => Lc::none(),
            Ask::NewCode(CodeState::Disabled) => lengths("signing-help-disabled"),
            Ask::NewCode(_) => lengths("signing-help-new"),
            Ask::Other => Lc::t(texts.help_other, &LOCALES_USER).with_arg("name", name.clone()),
        };
        let errors = match &self.problem {
            Problem::None => vec![],
            Problem::Message(message) => vec![message.clone()],
            // Quien no puede hacer la operación ha acertado con su clave: los fallos que tenía se
            // avisan junto al error, como en la página siguiente tras guardarla (ver
            // `Signer::respond()`). No con un mensaje de la página: en un fragmento HTMX, un
            // `Messages` que se pinte antes que el campo no lo mostraría.
            Problem::NotAllowed {
                name,
                failed_attempts,
            } => {
                let mut errors =
                    vec![Lc::t(texts.not_allowed, &LOCALES_USER).with_arg("name", name.clone())];
                if *failed_attempts > 0 {
                    errors.push(signing::failures_warning(*failed_attempts));
                }
                errors
            }
            Problem::Auth { other, .. } if matches!(ask, Ask::Other) => vec![other.clone()],
            Problem::Auth { session, .. } => vec![session.clone()],
        };

        let mut fieldset = form::Fieldset::new()
            .with_legend(legend)
            .with_help(help)
            .with_child(error_banner(errors));
        match ask {
            Ask::Code => {
                fieldset = fieldset.with_child(
                    secret("signing.code", Lc::t("field-signing-code", &LOCALES_USER))
                        .with_autofocus(focus),
                );
            }
            Ask::Password => {
                fieldset = fieldset.with_child(password().with_autofocus(focus));
            }
            Ask::NewCode(_) => {
                fieldset = fieldset
                    .with_child(password().with_autofocus(focus))
                    .with_child(
                        secret(
                            "signing.new_code",
                            Lc::t("field-signing-new-code", &LOCALES_USER),
                        )
                        .with_minlength(u16::try_from(config::SETTINGS.signing.min_length).ok()),
                    )
                    .with_child(secret(
                        "signing.confirm_code",
                        Lc::t("field-signing-confirm-code", &LOCALES_USER),
                    ));
            }
            Ask::Other => {
                let mut username = form::input::Field::text()
                    .with_name("signing.username")
                    .with_label(Lc::t("field-username", &LOCALES_USER))
                    .with_autocomplete(Some(form::Autocomplete::Off))
                    .with_autofocus(focus)
                    .with_required(true);
                if let Some(value) = &self.username {
                    username = username.with_value(value);
                }
                fieldset = fieldset.with_child(username).with_child(password());
            }
        }

        // Sin validar el formulario: no se guarda nada, sólo vuelve para que firme otro, o de nuevo
        // el usuario de la sesión.
        let (switch, switch_name) = match ask {
            Ask::Other => ("btn-sign-cancel", "signing.cancel"),
            _ => ("btn-sign-other", "signing.other"),
        };
        let switch = Lc::t(switch, &LOCALES_USER).with_arg("name", name);
        let submit = if self.submit().is_none() {
            Lc::t(texts.submit, &LOCALES_USER)
        } else {
            self.submit().clone()
        };
        let buttons = Flex::buttons()
            .with_child(Button::submit(submit).with_style(button::Style::Solid(Intent::Primary)))
            .with_child(
                Button::submit(switch)
                    .with_name(switch_name)
                    .with_value("1")
                    .with_style(button::Style::Outline(Intent::Neutral))
                    .with_prop(PropsOp::set("formnovalidate", "")),
            );

        let fieldset = fieldset.with_child(buttons).render(cx).await;
        Ok(html! {
            div (self.props().unpack(cx)) { (fieldset) }
        })
    }
}

#[builder_impl]
impl SigningField {
    // **< SigningField BUILDER >*******************************************************************

    /// Establece el identificador único del componente; igual a
    /// `with_prop(PropsOp::set_id(id))`.
    pub fn with_id(mut self, id: impl Into<CowStr>) -> Self {
        self.props.alter_prop(PropsOp::set_id(id));
        self
    }

    /// Modifica el identificador, las clases CSS o los atributos HTML del componente.
    pub fn with_prop(mut self, op: impl Into<PropsOp>) -> Self {
        self.props.alter_prop(op);
        self
    }

    /// Establece en calidad de qué se firma, para mostrarlo junto al nombre: «Firma: Ana García,
    /// responsable de la entrevista».
    pub fn with_meaning(mut self, meaning: Lc) -> Self {
        self.meaning = meaning;
        self
    }

    /// Establece para qué se pide la firma: para firmar la operación del formulario
    /// ([`Purpose::Sign`], por defecto) o para entrar en una pantalla ([`Purpose::Enter`]).
    pub fn with_purpose(mut self, purpose: Purpose) -> Self {
        self.purpose = purpose;
        self
    }

    /// Establece qué se pide para confirmar la firma: la clave de firma, o la contraseña sin claves
    /// ([`Credential::Code`], por defecto), o siempre la contraseña ([`Credential::Password`]). El
    /// *handler* pasa la misma a [`signing::confirm_with()`], que es quien la exige.
    pub fn with_credential(mut self, credential: Credential) -> Self {
        self.credential = credential;
        self
    }

    /// Cambia el texto del botón que firma, si lo que se firma no es guardar el formulario («Firmar
    /// y borrar»); con [`Lc::none()`] vuelve al predeterminado, el de la clave `btn-sign-and-save`
    /// o, con [`Purpose::Enter`], `btn-enter`.
    pub fn with_submit(mut self, label: Lc) -> Self {
        self.submit = label;
        self
    }

    /// Vuelve a pintar lo que se había enviado: tras «No soy ...», pide las credenciales de otra
    /// persona, con el usuario que se hubiera escrito, y tras «Soy ...», de nuevo la firma del
    /// usuario de la sesión, también si el formulario vuelve por un error de sus otros campos antes
    /// de confirmar la firma.
    pub fn with_input(mut self, input: &SigningInput) -> Self {
        self.username = input.username().map(str::to_owned);
        self.other_requested = input.other_requested();
        self
    }

    /// Muestra el error de [`signing::confirm()`] o de [`Signer::not_allowed()`], y pide lo que
    /// corresponda: las credenciales de otra persona tras «No soy ...», o de nuevo la firma del
    /// usuario de la sesión tras «Soy ...» o si la otra persona no puede hacer la operación. Con
    /// el de `not_allowed()`, avisa además, junto al error, de los fallos que tenía la clave de
    /// firma al acertar, como lo haría la página siguiente.
    ///
    /// [`Signer::not_allowed()`]: crate::signing::Signer::not_allowed
    pub fn with_error(mut self, error: impl Into<Option<SigningError>>) -> Self {
        let Some(error) = error.into() else {
            self.asks_other = None;
            self.problem = Problem::None;
            return self;
        };
        (self.asks_other, self.problem) = match error {
            SigningError::OtherSigner => (Some(true), Problem::None),
            SigningError::SessionSigner => (Some(false), Problem::None),
            SigningError::WrongCode(remaining) => (
                None,
                Problem::Message(
                    Lc::t("error-signing-code-wrong", &LOCALES_USER).with_number("n", remaining),
                ),
            ),
            // El campo ya explica, según el estado de la clave, por qué pide una nueva.
            SigningError::NewCodeRequired => (None, Problem::None),
            SigningError::NotAllowed {
                name,
                failed_attempts,
            } => (
                Some(false),
                Problem::NotAllowed {
                    name,
                    failed_attempts,
                },
            ),
            SigningError::Auth(AuthError::InvalidCredentials) => (
                None,
                Problem::Auth {
                    session: Lc::t("error-signing-password", &LOCALES_USER),
                    other: Lc::t("error-invalid-credentials", &LOCALES_USER),
                },
            ),
            SigningError::Auth(err) => {
                // Una sola vez: con un error de la base de datos, también lo deja en las trazas.
                let session = map_auth_error(&err);
                // Los errores del inicio de sesión de quien firma, como en el formulario de inicio
                // de sesión; los demás no dependen de lo que ha escrito.
                let other = match &err {
                    AuthError::Database(_)
                    | AuthError::NoSession
                    | AuthError::SessionDataTooLarge(_)
                    | AuthError::SigningFromSafeMethod => session.clone(),
                    err => Lc::t(login_error_key(err), &LOCALES_USER),
                };
                (None, Problem::Auth { session, other })
            }
        };
        self
    }
}

// Claves de los textos que dependen de para qué se pide la firma.
struct Texts {
    as_name: &'static str,
    as_meaning: &'static str,
    other: &'static str,
    help_other: &'static str,
    submit: &'static str,
    not_allowed: &'static str,
}

impl Texts {
    fn of(purpose: Purpose) -> Self {
        match purpose {
            Purpose::Sign => Texts {
                as_name: "signing-as",
                as_meaning: "signing-as-meaning",
                other: "signing-other",
                help_other: "signing-help-other",
                submit: "btn-sign-and-save",
                not_allowed: "error-signing-not-allowed",
            },
            Purpose::Enter => Texts {
                as_name: "signing-enter-as",
                as_meaning: "signing-enter-as-meaning",
                other: "signing-enter-other",
                help_other: "signing-help-enter-other",
                submit: "btn-enter",
                not_allowed: "error-signing-enter-not-allowed",
            },
        }
    }
}

// Campo para teclear una clave de firma sin que se vea, y sin que el navegador la autocomplete.
pub(crate) fn secret(name: &str, label: Lc) -> form::input::Field {
    form::input::Field::password()
        .with_name(name)
        .with_label(label)
        .with_maxlength(MAX_LENGTH as u16)
        .with_autocomplete(Some(form::Autocomplete::otp()))
        .with_required(true)
}

// Campo de la contraseña de quien firma.
fn password() -> form::input::Field {
    form::input::Field::password()
        .with_name("signing.password")
        .with_label(Lc::t("field-password", &LOCALES_USER))
        .with_autocomplete(Some(form::Autocomplete::Off))
        .with_required(true)
}
