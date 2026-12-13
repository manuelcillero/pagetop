//! Componentes de UI de la extensión.

pub(crate) mod admin;

mod account_menu;
mod change_email_form;
mod change_password_form;
mod login_form;
mod password_confirm;
mod password_reset_confirm_form;
mod password_reset_form;
mod register_form;
mod signing_code_form;
mod signing_field;
mod user_name;

pub use account_menu::{AccountMenu, account_menu};
pub(crate) use change_email_form::ChangeEmailForm;
pub(crate) use change_password_form::ChangePasswordForm;
pub use login_form::LoginForm;
pub(crate) use password_confirm::PasswordConfirm;
pub use password_reset_confirm_form::PasswordResetConfirmForm;
pub use password_reset_form::PasswordResetForm;
pub use register_form::RegisterForm;
pub(crate) use signing_code_form::SigningCodeForm;
pub use signing_field::SigningField;
pub use user_name::UserName;

use pagetop::prelude::*;

use crate::account::UserStatus;
use crate::component::admin::status_key;
use crate::entity::user;
use crate::{LOCALES_USER, PROFILE_PATH};
use crate::{config, provider};

// Texto libre de varias líneas como contenido seguro: cada salto de línea se convierte en `<br>`,
// sin depender del CSS del tema. Se usa para mostrar el "Sobre mí" del usuario.
pub(crate) fn multiline_text(text: String) -> Html {
    Html::with(move |_| {
        html! {
            @for (i, line) in text.lines().enumerate() {
                @if i > 0 { br; }
                (line)
            }
        }
    })
}

// Nombre traducido del idioma guardado en el perfil de un usuario, o "-" si no tiene ninguno. Un
// identificador que ya no esté entre los soportados se muestra tal cual.
pub(crate) fn language_name(language: Option<&str>) -> Lc {
    let Some(code) = language else {
        return Lc::n("-");
    };
    Locale::supported_languages()
        .into_iter()
        .find(|(langid, _)| langid.to_string() == code)
        .map_or_else(|| Lc::n(code.to_owned()), |(_, name)| name)
}

// Nombre traducido del tema guardado en el perfil de un usuario o, si no tiene ninguno, el del tema
// predeterminado del sitio, que es el que se le aplica. Un tema que ya no esté habilitado se
// muestra con el nombre guardado.
pub(crate) fn theme_name(theme: Option<&str>) -> table::Cell {
    let Some(name) = theme else {
        // Los argumentos de `Lc` son texto fijo: el nombre del tema se traduce al renderizar.
        return Html::with(|cx| {
            let theme = default_theme();
            let name = theme
                .name()
                .lookup(cx)
                .unwrap_or_else(|| theme.short_name().to_owned());
            Lc::t("value-theme-site-default", &LOCALES_USER)
                .with_arg("theme", name)
                .using(cx)
        })
        .into();
    };
    theme_by_short_name(name)
        .map_or_else(|| Lc::n(name.to_owned()), |theme| theme.name())
        .into()
}

// Banner de error de formulario, con un mensaje (`Option<Lc>`) o varios (`Vec<Lc>`), cada uno en
// una lista si son varios, como hacen Django o Rails; vacío si no hay ninguno. Compartido por los
// formularios de autenticación y por los de administración.
pub(crate) fn error_banner(errors: impl IntoIterator<Item = Lc>) -> Html {
    let errors: Vec<Lc> = errors.into_iter().collect();
    Html::with(move |cx| match errors.as_slice() {
        [] => html! {},
        [error] => html! {
            div class="user-form-error" role="alert" { (error.clone().using(cx)) }
        },
        errors => html! {
            div class="user-form-error" role="alert" {
                ul {
                    @for error in errors {
                        li { (error.clone().using(cx)) }
                    }
                }
            }
        },
    })
}

// Botonera de un formulario: el botón de envío y, en la misma fila, el enlace para salir sin
// guardar.
pub(crate) fn form_actions(submit: Button, cancel: impl Into<Route>) -> Flex {
    Flex::buttons()
        .with_child(submit)
        .with_child(Button::cancel(cancel))
}

// Botonera de los formularios del perfil propio, que al cancelar vuelven al perfil.
pub(crate) fn profile_form_actions(submit: Button, cx: &Context) -> Flex {
    form_actions(submit, cx.route(PROFILE_PATH))
}

// Bloque de sólo lectura con los datos de perfil de un usuario, para «Mi cuenta» y para la ficha de
// administración, que añade las columnas de los campos de otras extensiones (`extra`, con su nombre
// y su valor).
pub(crate) async fn user_details(
    user: &user::Model,
    extra: Vec<(Lc, Lc)>,
    cx: &mut Context,
) -> Block {
    let status = UserStatus::from_i16(user.status);
    let mut table = Table::new()
        .with_prop(PropsOp::add_classes("user-details-table"))
        .with_row(
            table::Row::new()
                .with_cell(Lc::t("field-username-admin", &LOCALES_USER))
                .with_cell(user.username.as_str()),
        )
        .with_row(
            table::Row::new()
                .with_cell(Lc::t("field-email", &LOCALES_USER))
                .with_cell(user.email.as_str()),
        )
        .with_row(
            table::Row::new()
                .with_cell(Lc::t("field-display-name", &LOCALES_USER))
                .with_cell(user.display_name.as_deref().unwrap_or("-")),
        )
        .with_row(
            table::Row::new()
                .with_cell(Lc::t("field-about", &LOCALES_USER))
                .with_cell(multiline_text(
                    user.about.clone().unwrap_or_else(|| "-".into()),
                )),
        );
    // Sólo se muestran si se aplican, igual que en el formulario de edición.
    if config::user_language_applies() {
        table = table.with_row(
            table::Row::new()
                .with_cell(Lc::t("field-language", &LOCALES_USER))
                .with_cell(language_name(user.language.as_deref())),
        );
    }
    if config::user_timezone_applies() {
        table = table.with_row(
            table::Row::new()
                .with_cell(Lc::t("field-timezone", &LOCALES_USER))
                .with_cell(user.timezone.as_deref().unwrap_or("-")),
        );
    }
    if config::user_theme_applies() {
        table = table.with_row(
            table::Row::new()
                .with_cell(Lc::t("field-theme", &LOCALES_USER))
                .with_cell(theme_name(user.theme.as_deref())),
        );
    }
    table = table
        .with_row(
            table::Row::new()
                .with_cell(Lc::t("col-status", &LOCALES_USER))
                .with_cell(Lc::t(status_key(status), &LOCALES_USER)),
        )
        .with_row(
            table::Row::new()
                .with_cell(Lc::t("field-member-since", &LOCALES_USER))
                .with_cell(cx.format_date(
                    user.created_at.with_timezone(&cx.timezone()).date_naive(),
                    DateFormat::Long,
                )),
        );

    // El origen de la cuenta sólo dice algo si hay proveedores de autenticación activos.
    if provider::active_providers().next().is_some() {
        table = table.with_row(
            table::Row::new()
                .with_cell(Lc::t("field-origin", &LOCALES_USER))
                .with_cell(account_origin(user.id, cx).await),
        );
    }

    for (label, value) in extra {
        table = table.with_row(table::Row::new().with_cell(label).with_cell(value));
    }

    if user.is_admin {
        let badge = Badge::severe(Lc::t("badge-admin", &LOCALES_USER))
            .render(cx)
            .await;
        table = table.with_row(
            table::Row::new()
                .with_cell("")
                .with_cell(Html::with(move |_| badge.clone())),
        );
    }

    Block::new()
        .with_title(Lc::t("title-user-details", &LOCALES_USER))
        .with_child(table)
}

// Origen de la cuenta: local, vinculada a un proveedor o local a la espera de vincularse con uno.
async fn account_origin(user_id: i32, cx: &Context) -> Lc {
    let identities = match provider::identities_of(user_id).await {
        Ok(identities) => identities,
        Err(err) => {
            trace::error!("Cannot load the identities of user {user_id}: {err}");
            return Lc::n("-");
        }
    };
    let label = |id: &str| {
        provider::active_provider(id).map_or_else(|| Lc::n(id.to_owned()), |p| p.label())
    };
    if let Some(linked) = identities.iter().find(|identity| !identity.pending) {
        return label(&linked.provider);
    }
    match identities.first() {
        // Los argumentos de `Lc` son texto fijo: la etiqueta del proveedor se traduce ya.
        Some(pending) => Lc::t("value-origin-pending", &LOCALES_USER).with_arg(
            "provider",
            label(&pending.provider).lookup(cx).unwrap_or_default(),
        ),
        None => Lc::t("value-origin-local", &LOCALES_USER),
    }
}
