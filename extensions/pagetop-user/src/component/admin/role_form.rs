//! Formulario de alta/edición de rol.

use pagetop::prelude::*;

use crate::ADMIN_ROLES_PATH;
use crate::LOCALES_USER;
use crate::role_path;

use crate::component::{error_banner, form_actions};
use crate::service::role_admin::{ROLE_LABEL_MAX_CHARS, ROLE_MACHINE_NAME_MAX_CHARS};

const ROLE_FORM_ID: &str = "role-admin-form";

// En el alta, sugiere el nombre técnico a partir de la etiqueta con los mismos criterios que exige
// `role_admin::create_role()`: sin tildes, minúsculas ASCII, dígitos y guiones bajos, y la longitud
// máxima. Lo sigue actualizando mientras el campo esté vacío o conserve la última sugerencia, para
// no pisar lo que haya escrito el usuario; al entrar en él vacío, lo rellena con la sugerencia.
// El script empieza con `const form = ...` (ver `prepare()`), para tomar el `id` de `ROLE_FORM_ID`.
const MACHINE_NAME_SCRIPT: &str = r#"
if (!form) return;
const label = form.elements["label"], name = form.elements["machine_name"];
if (!label || !name) return;
const max = name.maxLength > 0 ? name.maxLength : 64;
const slug = (s) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase()
    .replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "").slice(0, max).replace(/_+$/, "");
let suggested = slug(label.value);
label.addEventListener("input", () => {
    const next = slug(label.value);
    if (name.value === "" || name.value === suggested) name.value = next;
    suggested = next;
});
name.addEventListener("focus", () => {
    if (name.value === "") name.value = slug(label.value);
});
"#;

#[derive(AutoDefault, Clone, Copy, Debug, PartialEq)]
pub(crate) enum RoleFormMode {
    #[default]
    New,
    Edit,
}

#[derive(AutoDefault, Clone, Debug, Getters)]
pub(crate) struct RoleForm {
    mode: RoleFormMode,
    error: Option<Lc>,
    role_id: Option<i32>,
    machine_name: String,
    label: String,
    description: String,
    weight: i32,
}

#[async_trait]
impl Component for RoleForm {
    fn new() -> Self {
        Self::default()
    }

    async fn prepare(&self, cx: &mut Context) -> Result<Markup, ComponentError> {
        let action = match self.mode() {
            RoleFormMode::New => util::join!(ADMIN_ROLES_PATH.as_str(), "/new"),
            RoleFormMode::Edit => role_path(self.role_id().copied().unwrap_or_default(), "edit"),
        };
        let action = cx.route(action);

        if *self.mode() == RoleFormMode::New {
            cx.alter_assets(AssetsOp::add_javascript(JavaScript::on_load(
                "role-machine-name",
                |_| {
                    util::join!(
                        "const form = document.getElementById(\"",
                        ROLE_FORM_ID,
                        "\");",
                        MACHINE_NAME_SCRIPT
                    )
                },
            )));
        }

        let machine_name_field = match self.mode() {
            RoleFormMode::New => form::input::Field::text()
                .with_name("machine_name")
                .with_value(self.machine_name())
                .with_label(Lc::t("field-machine-name", &LOCALES_USER))
                .with_help(Lc::t("help-machine-name-immutable", &LOCALES_USER))
                .with_required(true)
                .with_maxlength(ROLE_MACHINE_NAME_MAX_CHARS),
            RoleFormMode::Edit => form::input::Field::text()
                .with_name("machine_name")
                .with_value(self.machine_name())
                .with_label(Lc::t("field-machine-name", &LOCALES_USER))
                .with_plaintext(true),
        };

        let fields = form::Fieldset::new()
            .with_child(
                form::input::Field::text()
                    .with_name("label")
                    .with_value(self.label())
                    .with_label(Lc::t("field-label", &LOCALES_USER))
                    .with_required(true)
                    .with_maxlength(ROLE_LABEL_MAX_CHARS),
            )
            .with_child(machine_name_field)
            .with_child(
                form::Textarea::new()
                    .with_name("description")
                    .with_value(self.description())
                    .with_label(Lc::t("field-description", &LOCALES_USER))
                    .with_rows(Some(3)),
            )
            .with_child(
                form::input::Field::text()
                    .with_name("weight")
                    .with_value(self.weight().to_string())
                    .with_label(Lc::t("field-weight", &LOCALES_USER))
                    .with_inputmode(Some(form::input::Mode::Numeric)),
            );

        let mut form = Form::new()
            .with_id(ROLE_FORM_ID)
            .with_action(action)
            .with_method(form::Method::Post)
            .with_child(error_banner(self.error().cloned()))
            .with_child(fields)
            .with_child(form_actions(
                Button::save(),
                cx.route(ADMIN_ROLES_PATH.as_str()),
            ));

        Ok(form.render(cx).await)
    }
}

#[builder_impl]
impl RoleForm {
    // **< RoleForm BUILDER >***********************************************************************

    pub(crate) fn with_mode(mut self, mode: RoleFormMode) -> Self {
        self.mode = mode;
        self
    }

    pub(crate) fn with_error(mut self, error: impl Into<Option<Lc>>) -> Self {
        self.error = error.into();
        self
    }

    pub(crate) fn with_role_id(mut self, role_id: impl Into<Option<i32>>) -> Self {
        self.role_id = role_id.into();
        self
    }

    pub(crate) fn with_machine_name(mut self, machine_name: impl Into<String>) -> Self {
        self.machine_name = machine_name.into();
        self
    }

    pub(crate) fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub(crate) fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub(crate) fn with_weight(mut self, weight: i32) -> Self {
        self.weight = weight;
        self
    }
}
