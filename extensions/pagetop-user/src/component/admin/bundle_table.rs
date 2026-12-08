//! Listado de bloques de permisos: cabeceras ordenables y filas con acciones, en un `ListView`.

use pagetop::prelude::*;
use pagetop_htmx::hx_table::sort_link;
use pagetop_htmx::{hx, hx_confirm, hx_pager};

use crate::LOCALES_USER;
use crate::service::SortField;
use crate::service::bundle_admin::BundleListItem;
use crate::{ADMIN_BUNDLES_PATH, bundle_path};

#[derive(AutoDefault, Clone, Debug, Getters)]
pub(crate) struct BundleTable {
    items: Vec<BundleListItem>,
    sort: SortField,
    dir: SortDir,
    page: u64,
    per_page: u64,
    total: u64,
    /// Mensaje de error a mostrar (p. ej. al fallar un borrado). No persiste entre peticiones.
    message: Option<Lc>,
}

#[async_trait]
impl Component for BundleTable {
    fn new() -> Self {
        Self::default()
    }

    async fn prepare(&self, cx: &mut Context) -> Result<Markup, ComponentError> {
        let pager = Pager::new()
            .with_base_path(ADMIN_BUNDLES_PATH.as_str())
            .with_extra_query("sort", self.sort().as_str())
            .with_extra_query("dir", *self.dir())
            .with_current_page(self.page())
            .with_items_per_page(self.per_page())
            .with_total_items(self.total());

        let mut table = Table::new()
            .with_prop(PropsOp::add_classes("user-admin-table"))
            .with_column(self.sort_column(cx, SortField::MachineName, "col-machine-name"))
            .with_column(self.sort_column(cx, SortField::Label, "col-label"))
            .with_column(Lc::t("col-permissions-count", &LOCALES_USER))
            .with_column(Lc::t("col-roles-count", &LOCALES_USER))
            .with_column(Lc::t("col-actions", &LOCALES_USER))
            .with_empty(Lc::t("empty-bundles-list", &LOCALES_USER));

        for bundle in self.items() {
            table.alter_row(
                table::Row::new()
                    .with_cell(bundle.machine_name.as_str())
                    .with_cell(label_cell(bundle))
                    .with_cell(bundle.permission_count.to_string())
                    .with_cell(bundle.role_count.to_string())
                    .with_cell(
                        actions_cell(bundle, *self.sort(), *self.dir(), self.page(), cx).await,
                    ),
            );
        }

        let new_href = cx.route(util::join!(ADMIN_BUNDLES_PATH.as_str(), "/new"));

        if let Some(message) = self.message() {
            cx.push_message(MessageLevel::Error, message.clone());
        }
        let mut list = ListView::new()
            .with_id("bundle-list")
            .with_action(
                Button::anchor(Lc::t("btn-create-bundle", &LOCALES_USER), new_href)
                    .with_style(button::Style::Solid(Intent::Primary)),
            )
            .with_table(table)
            .with_pager(hx_pager::boost(pager, "#bundle-list"));
        Ok(list.render(cx).await)
    }
}

#[builder_impl]
impl BundleTable {
    // **< BundleTable BUILDER >********************************************************************

    pub(crate) fn with_items(mut self, items: Vec<BundleListItem>) -> Self {
        self.items = items;
        self
    }

    pub(crate) fn with_message(mut self, message: impl Into<Option<Lc>>) -> Self {
        self.message = message.into();
        self
    }

    pub(crate) fn with_sort(mut self, sort: SortField) -> Self {
        self.sort = sort;
        self
    }

    pub(crate) fn with_dir(mut self, dir: SortDir) -> Self {
        self.dir = dir;
        self
    }

    pub(crate) fn with_page(mut self, page: u64) -> Self {
        self.page = page;
        self
    }

    pub(crate) fn with_per_page(mut self, per_page: u64) -> Self {
        self.per_page = per_page;
        self
    }

    pub(crate) fn with_total(mut self, total: u64) -> Self {
        self.total = total;
        self
    }

    // Cabecera ordenable de una columna, como en el listado de roles (ver `RoleTable`).
    fn sort_column(
        &self,
        cx: &Context,
        field: SortField,
        label_key: &'static str,
    ) -> table::Column {
        let is_active = *self.sort() == field;
        let active = is_active.then_some(*self.dir());
        let next_dir = SortDir::next_for(active);
        let mut route = cx.route(ADMIN_BUNDLES_PATH.as_str());
        route
            .alter_param("sort", field.as_str())
            .alter_param("dir", next_dir);

        table::Column::new(Lc::t(label_key, &LOCALES_USER)).with_sort(sort_link(
            route,
            "#bundle-list",
            active,
        ))
    }
}

// Celda de etiqueta: enlaza a la ficha del bloque. Devuelve un componente `Html` para que el
// marcado se genere cuando `Table` renderice la celda, no al construir la fila.
fn label_cell(bundle: &BundleListItem) -> Html {
    let label = bundle.label.clone();
    let id = bundle.id;
    Html::with(move |cx| {
        let view_href = cx.route(bundle_path(id, "view"));
        html! {
            a href=(view_href) { (label) }
        }
    })
}

// Celda de acciones: editar y borrar, con el nombre del bloque para los lectores de pantalla; el
// borrado pide confirmación en el diálogo compartido de la página (ver `bundles::list_get`).
async fn actions_cell(
    bundle: &BundleListItem,
    sort: SortField,
    dir: SortDir,
    page: u64,
    cx: &mut Context,
) -> Html {
    let id = bundle.id;
    let name = bundle.label.clone();

    let edit_href = cx.route(bundle_path(id, "edit"));
    let edit_button = Button::edit(edit_href)
        .with_size(button::Size::Small)
        .with_hidden_label(Lc::n(name.clone()))
        .render(cx)
        .await;

    // Viaja como query string para que, tanto si el borrado falla como si tiene éxito, la tabla
    // vuelva a mostrarse en la misma página y orden en que estaba.
    let delete_href = cx
        .route(bundle_path(id, "delete"))
        .alter_param("sort", sort.as_str())
        .alter_param("dir", dir)
        .alter_param("page", page.to_string())
        .to_string();
    let question = Lc::t("confirm-delete-bundle", &LOCALES_USER).with_arg("name", name.clone());
    let delete_button = hx_confirm::confirm_delete(
        Button::delete()
            .with_size(button::Size::Small)
            .with_hidden_label(Lc::n(name))
            .with_prop(PropsOp::set(hx::POST, delete_href))
            .with_prop(PropsOp::set(hx::TARGET, "#bundle-list"))
            .with_prop(PropsOp::set(hx::SWAP, hx::swap::OUTER_HTML_SCROLL_TOP)),
        question,
    )
    .render(cx)
    .await;

    Html::with(move |_cx| {
        html! {
            (edit_button) " " (delete_button)
        }
    })
}
