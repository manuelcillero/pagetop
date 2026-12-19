//! Formulario de los permisos de un rol: sus bloques de permisos y sus permisos propios, agrupados
//! por categoría. Reemplaza siempre los dos conjuntos completos. Permitido incluso en roles
//! bloqueados (`locked`): los roles de sistema también necesitan permisos gestionables.

use pagetop::prelude::*;

use crate::ADMIN_ROLES_PATH;
use crate::LOCALES_USER;
use crate::role_path;

use crate::component::admin::{PermissionGroups, permission_fieldsets};
use crate::component::{error_banner, form_actions};

#[derive(AutoDefault, Clone, Debug, Getters)]
pub(crate) struct RolePermissionsForm {
    role_id: i32,
    error: Option<Lc>,
    // Todos los bloques de permisos: `(id, etiqueta, incluido en el rol)`.
    bundles: Vec<(i32, String, bool)>,
    groups: PermissionGroups,
}

#[async_trait]
impl Component for RolePermissionsForm {
    fn new() -> Self {
        Self::default()
    }

    async fn prepare(&self, cx: &mut Context) -> Result<Markup, ComponentError> {
        let action = role_path(self.role_id(), "permissions");
        let action = cx.route(action);

        let mut form = Form::new()
            .with_id("role-permissions-form")
            .with_action(action)
            .with_method(form::Method::Post)
            .with_child(error_banner(self.error().cloned()));

        // Sin bloques creados, no hay nada que elegir.
        if !self.bundles().is_empty() {
            let mut field = form::check::Field::new()
                .with_name("bundle_ids")
                .with_help(Lc::t("help-role-bundles", &LOCALES_USER))
                .with_values(
                    self.bundles()
                        .iter()
                        .filter(|(_, _, checked)| *checked)
                        .map(|(id, _, _)| id.to_string()),
                );
            for (id, label, _) in self.bundles() {
                field = field.with_item((id.to_string(), Lc::n(label.clone())));
            }
            form = form.with_child(
                form::Fieldset::new()
                    .with_legend(Lc::t("field-bundles", &LOCALES_USER))
                    .with_child(field),
            );
        }
        for fieldset in permission_fieldsets(self.groups(), cx) {
            form = form.with_child(fieldset);
        }

        form = form.with_child(form_actions(
            Button::save(),
            cx.route(ADMIN_ROLES_PATH.as_str()),
        ));

        Ok(form.render(cx).await)
    }
}

#[builder_impl]
impl RolePermissionsForm {
    // **< RolePermissionsForm BUILDER >************************************************************

    pub(crate) fn with_role_id(mut self, role_id: i32) -> Self {
        self.role_id = role_id;
        self
    }

    pub(crate) fn with_error(mut self, error: impl Into<Option<Lc>>) -> Self {
        self.error = error.into();
        self
    }

    pub(crate) fn with_bundles(mut self, bundles: Vec<(i32, String, bool)>) -> Self {
        self.bundles = bundles;
        self
    }

    pub(crate) fn with_groups(mut self, groups: PermissionGroups) -> Self {
        self.groups = groups;
        self
    }
}
