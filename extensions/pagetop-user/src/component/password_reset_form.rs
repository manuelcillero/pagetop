//! Componente de formulario de solicitud de restablecimiento de contraseña.

use pagetop::prelude::*;

use crate::component::error_banner;
use crate::{LOGIN_PATH, PASSWORD_RESET_PATH, t};

/// Formulario para pedir la recuperación de la contraseña.
///
/// Pide el email de la cuenta y lo envía a `/user/password/reset`, que, si es de una cuenta activa,
/// manda por correo el enlace para elegir una nueva (o un aviso, si la contraseña la gestiona un
/// proveedor de autenticación). La respuesta es la misma exista o no la cuenta.
#[derive(AutoDefault, Clone, Debug)]
pub struct PasswordResetForm {
    error: Option<Lc>,
}

#[async_trait]
impl Component for PasswordResetForm {
    fn new() -> Self {
        Self::default()
    }

    async fn prepare(&self, cx: &mut Context) -> Result<Markup, ComponentError> {
        let mut form = Form::new()
            .with_id("user-password-reset-form")
            .with_action(PASSWORD_RESET_PATH)
            .with_method(form::Method::Post)
            .with_child(error_banner(self.error.clone()))
            .with_child(
                form::input::Field::email()
                    .with_name("email")
                    .with_label(t("field-email"))
                    .with_autocomplete(form::Autocomplete::email())
                    .with_autofocus(true)
                    .with_required(true),
            )
            .with_child(
                Button::submit(t("btn-send-reset-link"))
                    .with_style(button::Style::Solid(Intent::Primary)),
            )
            .with_child(back_to_login());

        Ok(form.render(cx).await)
    }
}

fn back_to_login() -> Html {
    Html::with(|cx| {
        html! {
            p {
                a href=(cx.route(LOGIN_PATH)) {
                    (t("link-back-to-login").markup(cx))
                }
            }
        }
    })
}

#[builder_impl]
impl PasswordResetForm {
    /// Mensaje de error sobre el formulario, p. ej. el del envío que ha fallado.
    pub fn with_error(mut self, error: impl Into<Option<Lc>>) -> Self {
        self.error = error.into();
        self
    }
}
