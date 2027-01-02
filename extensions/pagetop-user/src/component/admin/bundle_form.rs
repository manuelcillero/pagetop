//! Formulario de alta/edición de un bloque de permisos: sus datos y sus permisos, agrupados por
//! categoría.

use pagetop::prelude::*;

use crate::{ADMIN_BUNDLES_PATH, bundle_path};

use crate::component::admin::{
    PermissionGroups, name_fieldset, permission_fieldsets, suggest_machine_name,
};
use crate::component::{error_banner, form_actions};

const BUNDLE_FORM_ID: &str = "bundle-admin-form";

#[derive(AutoDefault, Clone, Copy, Debug, PartialEq)]
pub(crate) enum BundleFormMode {
    #[default]
    New,
    Edit,
}

#[derive(AutoDefault, Clone, Debug, Getters)]
pub(crate) struct BundleForm {
    mode: BundleFormMode,
    error: Option<Lc>,
    bundle_id: Option<i32>,
    machine_name: String,
    label: String,
    description: String,
    display_order: i32,
    groups: PermissionGroups,
}

#[async_trait]
impl Component for BundleForm {
    fn new() -> Self {
        Self::default()
    }

    async fn prepare(&self, cx: &mut Context) -> Result<Markup, ComponentError> {
        let action = match self.mode() {
            BundleFormMode::New => util::join!(ADMIN_BUNDLES_PATH.as_str(), "/new"),
            BundleFormMode::Edit => {
                bundle_path(self.bundle_id().copied().unwrap_or_default(), "edit")
            }
        };
        let action = cx.route(action);

        let is_new = *self.mode() == BundleFormMode::New;
        if is_new {
            suggest_machine_name(cx, BUNDLE_FORM_ID);
        }

        let mut form = Form::new()
            .with_id(BUNDLE_FORM_ID)
            .with_action(action)
            .with_method(form::Method::Post)
            .with_child(error_banner(self.error().cloned()))
            .with_child(name_fieldset(
                is_new,
                self.machine_name(),
                self.label(),
                self.description(),
                self.display_order(),
            ));
        for fieldset in permission_fieldsets(self.groups(), cx) {
            form = form.with_child(fieldset);
        }
        form = form.with_child(form_actions(
            Button::save(),
            cx.route(ADMIN_BUNDLES_PATH.as_str()),
        ));

        Ok(form.render(cx).await)
    }
}

#[builder_impl]
impl BundleForm {
    // **< BundleForm BUILDER >*********************************************************************

    pub(crate) fn with_mode(mut self, mode: BundleFormMode) -> Self {
        self.mode = mode;
        self
    }

    pub(crate) fn with_error(mut self, error: impl Into<Option<Lc>>) -> Self {
        self.error = error.into();
        self
    }

    pub(crate) fn with_bundle_id(mut self, bundle_id: impl Into<Option<i32>>) -> Self {
        self.bundle_id = bundle_id.into();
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

    pub(crate) fn with_display_order(mut self, display_order: i32) -> Self {
        self.display_order = display_order;
        self
    }

    pub(crate) fn with_groups(mut self, groups: PermissionGroups) -> Self {
        self.groups = groups;
        self
    }
}
