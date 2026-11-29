use std::collections::HashMap;

use pagetop::prelude::*;
use serde_json::Value as Json;

use crate::LOCALES_ADMIN;
use crate::action::config_forms;
use crate::component::ConfigForm;
use crate::settings::{self, SettingFieldType, SettingsSchema};

// **< Config form >********************************************************************************

// Página del registro y esquema de la página de ajustes de la petición.
fn config_form_page(
    request: &HttpRequest,
) -> Result<(&'static AdminPage, &'static SettingsSchema), ErrorPage> {
    let not_found = || ErrorPage::NotFound(request.clone());
    let path = strip_admin_path(request.path()).ok_or_else(not_found)?;
    let page = AdminRegistry::global().page(path).ok_or_else(not_found)?;
    let schema = config_forms().get(path).ok_or_else(not_found)?;
    Ok((page, schema))
}

// **< Config form - GET >**************************************************************************

// GET de una página de ajustes: el formulario con los valores guardados.
pub async fn config_form_get(request: HttpRequest) -> Result<Markup, ErrorPage> {
    let (page, schema) = config_form_page(&request)?;

    Page::admin(request)
        .with_title(page.title().clone())
        .with_child(ConfigForm::with_schema(schema.clone()))
        .render()
        .await
}

// **< Config form - POST >*************************************************************************

// POST de una página de ajustes: guarda los valores enviados, todos o ninguno, y vuelve a mostrar
// el formulario con un mensaje. Si falta algún campo obligatorio o algún valor no es válido, no
// guarda ninguno.
pub async fn config_form_post(
    request: HttpRequest,
    web::Form(data): web::Form<HashMap<String, String>>,
) -> Result<Markup, ErrorPage> {
    let (page, schema) = config_form_page(&request)?;
    let mut admin = Page::admin(request).with_title(page.title().clone());

    let (level, message) = match submitted_values(schema, &data) {
        Err(message) => (MessageLevel::Error, message),
        Ok(values) => {
            let user_id = admin.current_user().id();
            let values = values
                .into_iter()
                .map(|(key, value)| (key, Json::String(value)))
                .collect();
            match settings::set_all(schema.scope(), user_id, values).await {
                Ok(_) => (MessageLevel::Info, t("config-saved-ok")),
                Err(error) => {
                    trace::error!(
                        "Failed to save the settings of \"{}\": {error}",
                        schema.scope()
                    );
                    (MessageLevel::Error, t("config-saved-error"))
                }
            }
        }
    };
    admin.push_message(level, message);

    admin
        .with_child(ConfigForm::with_schema(schema.clone()))
        .render()
        .await
}

fn t(key: &'static str) -> Lc {
    Lc::t(key, &LOCALES_ADMIN)
}

// Clave y valor de cada campo del esquema en el envío, o el mensaje para el usuario si falta un
// campo obligatorio, llega vacío o su valor no es válido (ver `SettingField::accepts()`). Una
// casilla sin marcar no se envía, así que vale `"false"`.
fn submitted_values(
    schema: &SettingsSchema,
    data: &HashMap<String, String>,
) -> Result<Vec<(String, String)>, Lc> {
    let mut values = Vec::with_capacity(schema.fields().len());
    for field in schema.fields() {
        let value = match (field.field_type(), data.get(field.name())) {
            (SettingFieldType::Boolean, value) => value.map_or("false", String::as_str),
            (_, Some(value)) => value.trim(),
            (_, None) => "",
        };
        if value.is_empty() && *field.required() {
            return Err(t("config-required"));
        }
        if !field.accepts(value) {
            return Err(t("config-invalid").with_lc("field", field.label().clone()));
        }
        values.push((schema.key_for(field.name()), value.to_owned()));
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingField;

    fn schema() -> SettingsSchema {
        SettingsSchema::new("garden")
            .with_field(SettingField::text("name", Lc::n("Name")).with_required(true))
            .with_field(SettingField::text("notice", Lc::n("Notice")))
            .with_field(SettingField::boolean("open", Lc::n("Open")))
    }

    fn ranged() -> SettingsSchema {
        let plots = SettingField::number("plots", Lc::n("Plots")).with_range(1.0, 40.0);
        SettingsSchema::new("garden")
            .with_field(plots)
            .with_field(SettingField::select(
                "soil",
                Lc::n("Soil"),
                vec![
                    ("clay".to_owned(), Lc::n("Clay")),
                    ("sand".to_owned(), Lc::n("Sand")),
                ],
            ))
    }

    fn data(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[pagetop::test]
    async fn values_are_keyed_by_scope_and_an_unchecked_box_is_false() {
        let values = submitted_values(&schema(), &data(&[("name", "Ours"), ("notice", "")]));
        assert_eq!(
            values.ok().unwrap(),
            [
                ("garden.name".to_owned(), "Ours".to_owned()),
                ("garden.notice".to_owned(), String::new()),
                ("garden.open".to_owned(), "false".to_owned()),
            ]
        );
    }

    #[pagetop::test]
    async fn a_required_field_missing_or_blank_saves_nothing() {
        assert!(submitted_values(&schema(), &data(&[("notice", "Hi")])).is_err());
        assert!(submitted_values(&schema(), &data(&[("name", "  ")])).is_err());
    }

    // The browser checks the range and the options, but a request can send anything.
    #[pagetop::test]
    async fn values_out_of_range_or_not_offered_save_nothing() {
        let ok = submitted_values(&ranged(), &data(&[("plots", "40"), ("soil", "clay")]));
        assert!(ok.is_ok());
        for (plots, soil) in [
            ("41", "clay"),
            ("0", "clay"),
            ("many", "clay"),
            ("NaN", "clay"),
            ("12", "rock"),
        ] {
            let sent = submitted_values(&ranged(), &data(&[("plots", plots), ("soil", soil)]));
            assert!(sent.is_err(), "{plots} {soil}");
        }
        // An optional field may stay empty.
        assert!(submitted_values(&ranged(), &data(&[("soil", "sand")])).is_ok());
        let bad_box = submitted_values(&schema(), &data(&[("name", "Ours"), ("open", "yes")]));
        assert!(bad_box.is_err());
    }
}
