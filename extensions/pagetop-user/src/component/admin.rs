//! Componentes de administración: listados y mantenimiento de usuarios, roles, bloques de permisos
//! y permisos.
//!
//! Todos son `pub(crate)`: son UI interna de esta extensión, no forman parte del *prelude* público.

mod admin_password_form;
mod bundle_form;
mod bundle_table;
mod role_form;
mod role_permissions_form;
mod role_table;
mod user_form;
mod user_table;

pub(crate) use admin_password_form::AdminPasswordForm;
pub(crate) use bundle_form::{BundleForm, BundleFormMode};
pub(crate) use bundle_table::BundleTable;
pub(crate) use role_form::{RoleForm, RoleFormMode};
pub(crate) use role_permissions_form::RolePermissionsForm;
pub(crate) use role_table::RoleTable;
pub(crate) use user_form::{UserForm, UserFormMode};
pub(crate) use user_table::{UserTable, status_key};

use pagetop::prelude::*;

use crate::service::{LABEL_MAX_CHARS, MACHINE_NAME_MAX_CHARS};

// **< constantes compartidas >*********************************************************************

/// Identificador del `<form>` de [`UserForm`] en modo [`UserFormMode::Edit`]. En ese modo, el botón
/// «Guardar» no se renderiza dentro del formulario (ver `UserForm::prepare()`). Lo añade la
/// pantalla de edición (`handlers::admin::users::edit_actions()`) junto al resto de acciones,
/// referenciando este `id` mediante el atributo `form` para seguir enviando el formulario aunque
/// esté fuera de él.
pub(crate) const USER_ADMIN_FORM_ID: &str = "user-admin-form";

// **< tipos compartidos >**************************************************************************

/// Un permiso de un grupo del catálogo, en el formulario o en la ficha de un rol o de un bloque.
#[derive(Clone, Debug)]
pub(crate) struct PermissionItem {
    pub key: CowStr,
    pub label: Lc,
    /// Si lo concede el rol o el bloque (en un rol, sólo los permisos propios).
    pub granted: bool,
    /// Etiquetas de los bloques del rol que lo incluyen.
    pub bundles: Vec<String>,
}

/// Catálogo de permisos agrupado: `(título del grupo, permisos del grupo)`.
pub(crate) type PermissionGroups = Vec<(Lc, Vec<PermissionItem>)>;

// **< HELPERS >************************************************************************************

// `Fieldset` con las casillas para asignar roles (usado en el alta y en la edición de usuario). El
// rol «authenticated» no se lista como casilla ni se envía: todo usuario autenticado lo tiene
// concedido por definición (ver `session::load_user_from_session`), sin necesidad de una fila en
// `user_role`.
//
// Los roles de `managed` los asigna el proveedor `provider` que gestiona la cuenta: se muestran
// deshabilitados, con una nota, y quien recibe el formulario los conserva como estén.
pub(crate) fn roles_fieldset(
    roles: &[(i32, String, bool)],
    managed: &[i32],
    provider: &str,
) -> form::Fieldset {
    let mut field = form::check::Field::new().with_name("role_ids").with_values(
        roles
            .iter()
            .filter(|(_, _, checked)| *checked)
            .map(|(role_id, _, _)| role_id.to_string()),
    );
    for (role_id, label, _) in roles {
        let is_managed = managed.contains(role_id);
        let label = if is_managed {
            t!("value-role-managed")
                .with_arg("role", label.clone())
                .with_arg("provider", provider.to_owned())
        } else {
            Lc::n(label.clone())
        };
        field = field.with_item(
            form::check::Item::new(role_id.to_string(), label).with_disabled(is_managed),
        );
    }
    form::Fieldset::new()
        .with_legend(t!("field-roles"))
        .with_child(field)
}

// Un `Fieldset` por grupo del catálogo, con las casillas de sus permisos (`permission_keys`) y la
// clave de cada uno. Los que ya incluye algún bloque del rol lo dicen.
pub(crate) fn permission_fieldsets(groups: &PermissionGroups, cx: &Context) -> Vec<form::Fieldset> {
    groups
        .iter()
        .enumerate()
        .map(|(idx, (group_label, permissions))| {
            let mut field = form::check::Field::new()
                .with_id(util::join!("permission-group-", idx.to_string()))
                .with_name("permission_keys")
                .with_values(
                    permissions
                        .iter()
                        .filter(|permission| permission.granted)
                        .map(|permission| permission.key.as_ref()),
                );
            for permission in permissions {
                let text = permission.label.lookup(cx).unwrap_or_default();
                let text = util::join!(text, " (", permission.key.as_ref(), ")");
                let label = if permission.bundles.is_empty() {
                    Lc::n(text)
                } else {
                    t!("value-permission-in-bundles")
                        .with_arg("permission", text)
                        .with_arg("bundles", permission.bundles.join(", "))
                };
                field = field.with_item((permission.key.as_ref(), label));
            }
            form::Fieldset::new()
                .with_legend(group_label.clone())
                .with_child(field)
        })
        .collect()
}

// En el alta, sugiere el nombre técnico a partir de la etiqueta con los mismos criterios que exige
// el servicio (ver `service::is_valid_machine_name()`): sin tildes, minúsculas ASCII, dígitos y
// guiones bajos, y la longitud máxima. Lo sigue actualizando mientras el campo esté vacío o
// conserve la última sugerencia, para no pisar lo que haya escrito el usuario; al entrar en él
// vacío, lo rellena con la sugerencia. El script empieza con `const form = ...` (ver
// `suggest_machine_name()`), para tomar el `id` del formulario.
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

// Añade a la página el script que sugiere el nombre técnico en el formulario `form_id`.
pub(crate) fn suggest_machine_name(cx: &mut Context, form_id: &'static str) {
    cx.alter_assets(AssetsOp::add_javascript(JavaScript::on_load(
        util::join!(form_id, "-machine-name"),
        move |_| {
            util::join!(
                "const form = document.getElementById(\"",
                form_id,
                "\");",
                MACHINE_NAME_SCRIPT
            )
        },
    )));
}

// Datos de un rol o de un bloque: etiqueta, nombre técnico (editable sólo en el alta), descripción
// y orden.
pub(crate) fn name_fieldset(
    is_new: bool,
    machine_name: &str,
    label: &str,
    description: &str,
    display_order: i32,
) -> form::Fieldset {
    let machine_name_field = form::input::Field::text()
        .with_name("machine_name")
        .with_value(machine_name)
        .with_label(t!("field-machine-name"));
    let machine_name_field = if is_new {
        machine_name_field
            .with_help(t!("help-machine-name-immutable"))
            .with_required(true)
            .with_maxlength(MACHINE_NAME_MAX_CHARS)
    } else {
        machine_name_field.with_plaintext(true)
    };

    form::Fieldset::new()
        .with_child(
            form::input::Field::text()
                .with_name("label")
                .with_value(label)
                .with_label(t!("field-label"))
                .with_required(true)
                .with_maxlength(LABEL_MAX_CHARS),
        )
        .with_child(machine_name_field)
        .with_child(
            form::Textarea::new()
                .with_name("description")
                .with_value(description)
                .with_label(t!("field-description"))
                .with_rows(Some(3)),
        )
        .with_child(
            form::input::Field::text()
                .with_name("display_order")
                .with_value(display_order.to_string())
                .with_label(t!("field-display-order"))
                .with_inputmode(Some(form::input::Mode::Numeric)),
        )
}
