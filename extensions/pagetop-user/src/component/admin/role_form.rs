//! Formulario de alta/edición de rol.

use pagetop::prelude::*;

use crate::ADMIN_ROLES_PATH;
use crate::role_path;

use crate::component::admin::{name_fieldset, suggest_machine_name};
use crate::component::{error_banner, form_actions};

const ROLE_FORM_ID: &str = "role-admin-form";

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

        let is_new = *self.mode() == RoleFormMode::New;
        if is_new {
            suggest_machine_name(cx, ROLE_FORM_ID);
        }
        let fields = name_fieldset(
            is_new,
            self.machine_name(),
            self.label(),
            self.description(),
            self.weight(),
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
