//! Formulario para que el usuario autenticado cree o cambie su clave de firma.

use pagetop::prelude::*;

use crate::component::signing_field::secret;
use crate::component::{error_banner, profile_form_actions};
use crate::signing::MAX_LENGTH;
use crate::{LOCALES_USER, PROFILE_SIGNING_PATH, config};

/// Pide la contraseña actual además de la clave nueva y su confirmación: sin ella, quien encontrara
/// la sesión abierta podría crearle una clave al titular y firmar en su nombre.
#[derive(AutoDefault, Clone, Debug, Getters)]
pub(crate) struct SigningCodeForm {
    error: Option<Lc>,
}

#[async_trait]
impl Component for SigningCodeForm {
    fn new() -> Self {
        Self::default()
    }

    async fn prepare(&self, cx: &mut Context) -> Result<Markup, ComponentError> {
        let min = config::SETTINGS.signing.min_length;
        let mut form = Form::new()
            .with_id("user-signing-code-form")
            .with_action(cx.route(PROFILE_SIGNING_PATH))
            .with_method(form::Method::Post)
            .with_child(error_banner(self.error().cloned()))
            .with_child(
                form::input::Field::password()
                    .with_name("current_password")
                    .with_label(Lc::t("field-current-password", &LOCALES_USER))
                    .with_autocomplete(Some(form::Autocomplete::current_password()))
                    .with_required(true),
            )
            .with_child(
                secret("new_code", Lc::t("field-signing-new-code", &LOCALES_USER))
                    .with_minlength(u16::try_from(min).ok())
                    .with_help(
                        Lc::t("help-signing-code", &LOCALES_USER)
                            .with_arg("min", min.to_string())
                            .with_arg("max", MAX_LENGTH.to_string()),
                    ),
            )
            .with_child(secret(
                "confirm_code",
                Lc::t("field-signing-confirm-code", &LOCALES_USER),
            ))
            .with_child(profile_form_actions(
                Button::submit(Lc::t("btn-save-signing-code", &LOCALES_USER))
                    .with_style(button::Style::Solid(Intent::Primary)),
                cx,
            ));

        Ok(form.render(cx).await)
    }
}

#[builder_impl]
impl SigningCodeForm {
    // **< SigningCodeForm BUILDER >****************************************************************

    pub(crate) fn with_error(mut self, error: impl Into<Option<Lc>>) -> Self {
        self.error = error.into();
        self
    }
}
