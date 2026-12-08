//! Handlers de administración de bloques de permisos.
//!
//! Sus rutas exigen `user:admin_permissions`, el permiso de la página: cambiar los permisos de un
//! bloque cambia los de todos los roles que lo incluyen.

use serde::Deserialize;

use pagetop::prelude::*;
use pagetop_htmx::prelude::*;
use pagetop_seaorm::db::*;

use crate::LOCALES_USER;
use crate::component::admin::{BundleForm, BundleFormMode, BundleTable};
use crate::config;
use crate::entity::permission_bundle;
use crate::error::AuthError;
use crate::handlers::admin::{
    acting_user_id, history_button, history_page, map_auth_error, permission_blocks,
    permission_groups,
};
use crate::permission::UserPermission;
use crate::service::bundle_admin::{self, BundleReach};
use crate::service::{PageParams, SortField};
use crate::trail;
use crate::{ADMIN_BUNDLES_PATH, bundle_path, role_label, role_path};

#[derive(Deserialize)]
pub(crate) struct BundlesQuery {
    #[serde(default)]
    sort: Option<String>,
    #[serde(default)]
    dir: Option<String>,
    #[serde(default)]
    page: Option<u64>,
}

impl BundlesQuery {
    fn params(&self) -> PageParams {
        PageParams {
            sort: SortField::from_query(self.sort.as_deref()),
            dir: SortDir::from_query(self.dir.as_deref()),
            page: self.page.unwrap_or(1).max(1),
            per_page: config::SETTINGS.admin.list_page_size,
        }
    }
}

// **< list_get >***********************************************************************************

/// GET /admin/user/bundles - Listado de bloques de permisos (orden y paginación vía HTMX).
pub(crate) async fn list_get(
    request: HttpRequest,
    web::Query(query): web::Query<BundlesQuery>,
) -> Result<Response, ErrorPage> {
    let params = query.params();
    let Ok(result) = bundle_admin::list_bundles_page(&params).await else {
        return Err(ErrorPage::InternalError(request));
    };
    let mut table = bundle_table(&params, result);

    if request.is_htmx() {
        let mut cx = Context::admin(request);
        Ok(HtmxResponse::new(table.render(&mut cx).await).into_response())
    } else {
        let title = Lc::t("title-admin-bundles", &LOCALES_USER);
        Ok(Page::admin(request)
            .with_title(title)
            .with_child(table)
            .with_child(hx_confirm::dialog_delete())
            .render()
            .await
            .into_response())
    }
}

fn bundle_table(
    params: &PageParams,
    result: Paginated<bundle_admin::BundleListItem>,
) -> BundleTable {
    BundleTable::new()
        .with_items(result.items)
        .with_sort(params.sort)
        .with_dir(params.dir)
        .with_page(result.page)
        .with_per_page(result.per_page)
        .with_total(result.total)
}

// **< new_get / new_post >*************************************************************************

#[derive(Deserialize)]
pub(crate) struct BundleFormData {
    #[serde(default)]
    machine_name: String,
    label: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    weight: String,
    #[serde(default)]
    permission_keys: Vec<String>,
}

impl BundleFormData {
    fn weight(&self) -> i32 {
        self.weight.trim().parse().unwrap_or(0)
    }
}

// Lee el formulario de un bloque. Usa `web::RawForm` + `serde_qs` porque `web::Form` no
// deserializa claves repetidas (`permission_keys=a&permission_keys=b`) en un `Vec<T>`.
fn read_form(raw: &web::RawForm) -> Option<BundleFormData> {
    serde_qs::from_bytes::<BundleFormData>(&raw.0).ok()
}

/// GET /admin/user/bundles/new - Formulario de alta de un bloque de permisos.
pub(crate) async fn new_get(request: HttpRequest) -> Result<Response, ErrorPage> {
    let page = Page::admin(request);
    let groups = permission_groups(&[], &[], page.context());
    let form = BundleForm::new()
        .with_mode(BundleFormMode::New)
        .with_groups(groups);
    let title = Lc::t("title-admin-bundle-new", &LOCALES_USER);
    Ok(page
        .with_title(title)
        .with_child(form)
        .render()
        .await
        .into_response())
}

/// POST /admin/user/bundles/new - Crea un bloque de permisos.
pub(crate) async fn new_post(
    request: HttpRequest,
    raw: web::RawForm,
) -> Result<Response, ErrorPage> {
    let Some(form) = read_form(&raw) else {
        return Err(ErrorPage::BadRequest(request));
    };
    let acting = acting_user_id(&request)?;

    let result = bundle_admin::create_bundle(
        bundle_admin::NewBundleData {
            machine_name: form.machine_name.trim(),
            label: &form.label,
            description: util::non_blank(&form.description),
            weight: form.weight(),
            permission_keys: &form.permission_keys,
        },
        acting,
    )
    .await;

    match result {
        Ok(_) => {
            let cx = Context::admin(request);
            let target = cx.route(ADMIN_BUNDLES_PATH.as_str());
            Ok(Redirect::see_other(target).into_response())
        }
        Err(err) => {
            let page = Page::admin(request);
            let groups = permission_groups(&form.permission_keys, &[], page.context());
            let weight = form.weight();
            let form_component = BundleForm::new()
                .with_mode(BundleFormMode::New)
                .with_machine_name(form.machine_name)
                .with_label(form.label)
                .with_description(form.description)
                .with_weight(weight)
                .with_groups(groups)
                .with_error(map_auth_error(&err));
            let title = Lc::t("title-admin-bundle-new", &LOCALES_USER);
            Ok(page
                .with_title(title)
                .with_child(form_component)
                .render()
                .await
                .into_response())
        }
    }
}

// **< edit_get / edit_post >***********************************************************************

/// GET /admin/user/bundles/{id}/edit - Formulario de edición de un bloque de permisos.
pub(crate) async fn edit_get(
    request: HttpRequest,
    web::Path(id): web::Path<i32>,
) -> Result<Response, ErrorPage> {
    let Ok(bundle) = bundle_admin::find_bundle(id).await else {
        return Err(ErrorPage::NotFound(request));
    };
    let Ok(granted) = bundle_admin::bundle_permission_keys(id).await else {
        return Err(ErrorPage::InternalError(request));
    };
    let form = BundleForm::new()
        .with_mode(BundleFormMode::Edit)
        .with_bundle_id(id)
        .with_machine_name(bundle.machine_name)
        .with_label(bundle.label)
        .with_description(bundle.description.unwrap_or_default())
        .with_weight(bundle.weight);
    render_edit_page(request, id, form, &granted).await
}

/// POST /admin/user/bundles/{id}/edit - Actualiza un bloque de permisos y recalcula los permisos de
/// los roles que lo incluyen.
pub(crate) async fn edit_post(
    request: HttpRequest,
    web::Path(id): web::Path<i32>,
    raw: web::RawForm,
) -> Result<Response, ErrorPage> {
    let Some(form) = read_form(&raw) else {
        return Err(ErrorPage::BadRequest(request));
    };
    let acting = acting_user_id(&request)?;

    let result = bundle_admin::update_bundle(
        id,
        bundle_admin::BundleUpdateData {
            label: &form.label,
            description: util::non_blank(&form.description),
            weight: form.weight(),
            permission_keys: &form.permission_keys,
        },
        acting,
    )
    .await;

    match result {
        Ok(()) => {
            let cx = Context::admin(request);
            let target = cx.route(ADMIN_BUNDLES_PATH.as_str());
            Ok(Redirect::see_other(target).into_response())
        }
        Err(AuthError::BundleNotFound) => Err(ErrorPage::NotFound(request)),
        Err(err) => {
            let machine_name = bundle_admin::find_bundle(id)
                .await
                .map(|bundle| bundle.machine_name)
                .unwrap_or_default();
            let weight = form.weight();
            let form_component = BundleForm::new()
                .with_mode(BundleFormMode::Edit)
                .with_bundle_id(id)
                .with_machine_name(machine_name)
                .with_label(form.label)
                .with_description(form.description)
                .with_weight(weight)
                .with_error(map_auth_error(&err));
            render_edit_page(request, id, form_component, &form.permission_keys).await
        }
    }
}

// Pantalla de edición del bloque `id` con `form` ya relleno y los permisos de `granted` marcados,
// sean los guardados o los enviados que no se pudieron guardar, con el aviso de a quién llegan.
async fn render_edit_page(
    request: HttpRequest,
    id: i32,
    form: BundleForm,
    granted: &[String],
) -> Result<Response, ErrorPage> {
    let Ok(reach) = bundle_admin::bundle_reach(id).await else {
        return Err(ErrorPage::InternalError(request));
    };
    let mut page = Page::admin(request);
    push_reach(&reach, page.context_mut());
    let groups = permission_groups(granted, &[], page.context());
    let title = Lc::t("title-admin-bundle-edit", &LOCALES_USER);
    Ok(page
        .with_title(title)
        .with_child(form.with_groups(groups))
        .render()
        .await
        .into_response())
}

// Aviso de a quién llegan los permisos del bloque: a cuántos roles y usuarios, a todas las cuentas
// si lo incluye «authenticated», y también sin sesión si lo incluye «anonymous».
fn push_reach(reach: &BundleReach, cx: &mut Context) {
    let roles = reach.roles.len() as u32;
    let message = if reach.roles.is_empty() {
        Lc::t("bundle-reach-none", &LOCALES_USER)
    } else if reach.all_accounts() {
        Lc::t("bundle-reach-all", &LOCALES_USER).with_number("roles", roles)
    } else {
        Lc::t("bundle-reach", &LOCALES_USER)
            .with_number("roles", roles)
            .with_number("users", reach.users as u32)
    };
    cx.push_message(MessageLevel::Info, message);
    if reach.anonymous() {
        cx.push_message(
            MessageLevel::Warning,
            Lc::t("bundle-reach-anonymous", &LOCALES_USER),
        );
    }
}

// **< view_get >***********************************************************************************

/// GET /admin/user/bundles/{id}/view - Pantalla de sólo lectura con los datos del bloque, los roles
/// que lo incluyen y sus permisos.
pub(crate) async fn view_get(
    request: HttpRequest,
    web::Path(id): web::Path<i32>,
) -> Result<Response, ErrorPage> {
    let Ok(bundle) = bundle_admin::find_bundle(id).await else {
        return Err(ErrorPage::NotFound(request));
    };
    let (Ok(granted), Ok(reach)) = (
        bundle_admin::bundle_permission_keys(id).await,
        bundle_admin::bundle_reach(id).await,
    ) else {
        return Err(ErrorPage::InternalError(request));
    };
    let mut page = Page::admin(request);
    push_reach(&reach, page.context_mut());

    let groups = permission_groups(&granted, &[], page.context());
    let empty = Lc::t("empty-bundle-permissions", &LOCALES_USER);
    let permission_blocks = permission_blocks(&groups, false, empty, page.context());
    let back_href = page.route(ADMIN_BUNDLES_PATH.as_str());

    let title = Lc::t("title-admin-bundle-view", &LOCALES_USER);
    let mut page = page
        .with_title(title)
        .with_child(bundle_view_details(&bundle, &reach));
    for block in permission_blocks {
        page = page.with_child(block);
    }
    let mut buttons = Flex::buttons().with_child(Button::edit(bundle_path(id, "edit")));
    if let Some(history) = history_button(bundle_path(id, "history")) {
        buttons = buttons.with_child(history);
    }
    let buttons = buttons.with_child(Button::back(back_href));

    Ok(page.with_child(buttons).render().await.into_response())
}

// Bloque de sólo lectura con los datos del bloque de permisos y los roles que lo incluyen, que
// enlazan con su ficha si se pueden administrar los roles.
fn bundle_view_details(bundle: &permission_bundle::Model, reach: &BundleReach) -> Block {
    let roles: Vec<(i32, Lc)> = reach
        .roles
        .iter()
        .map(|role| (role.id, role_label(role.id, &role.label)))
        .collect();
    let table = Table::new()
        .with_prop(PropsOp::add_classes("user-admin-table"))
        .with_row(
            table::Row::new()
                .with_cell(Lc::t("field-machine-name", &LOCALES_USER))
                .with_cell(bundle.machine_name.as_str()),
        )
        .with_row(
            table::Row::new()
                .with_cell(Lc::t("field-label", &LOCALES_USER))
                .with_cell(bundle.label.as_str()),
        )
        .with_row(
            table::Row::new()
                .with_cell(Lc::t("field-description", &LOCALES_USER))
                .with_cell(bundle.description.as_deref().unwrap_or("-")),
        )
        .with_row(
            table::Row::new()
                .with_cell(Lc::t("field-weight", &LOCALES_USER))
                .with_cell(bundle.weight.to_string()),
        )
        .with_row(
            table::Row::new()
                .with_cell(Lc::t("field-included-in", &LOCALES_USER))
                .with_cell(Html::with(move |cx| {
                    let link = cx.request().is_some_and(|request| {
                        has_permission(request, &UserPermission::AdminRoles)
                    });
                    html! {
                        @for (i, (id, label)) in roles.iter().enumerate() {
                            @if i > 0 { ", " }
                            @if link {
                                a href=(cx.route(role_path(*id, "view"))) { (label.using(cx)) }
                            } @else {
                                (label.using(cx))
                            }
                        }
                        @if roles.is_empty() { "-" }
                    }
                })),
        );

    Block::new()
        .with_title(Lc::t("title-bundle-details", &LOCALES_USER))
        .with_child(table)
}

// **< history_get >********************************************************************************

/// GET /admin/user/bundles/{id}/history - Historial de los cambios del bloque, si la aplicación
/// declara una fuente del historial (ver `pagetop_seaorm::db::audit`).
pub(crate) async fn history_get(
    request: HttpRequest,
    web::Path(id): web::Path<i32>,
) -> Result<Response, ErrorPage> {
    let Ok(bundle) = bundle_admin::find_bundle(id).await else {
        return Err(ErrorPage::NotFound(request));
    };
    let title = Lc::t("title-admin-bundle-history", &LOCALES_USER).with_arg("name", bundle.label);
    history_page(
        request,
        title,
        trail::BUNDLES,
        id,
        bundle_path(id, "view"),
        |table| table.with_column_label(history_column_label),
    )
    .await
}

// Nombre visible de una columna del historial de un bloque.
fn history_column_label(column: &str) -> Lc {
    let key = match column {
        "machine_name" => "field-machine-name",
        "label" => "field-label",
        "description" => "field-description",
        "weight" => "field-weight",
        "permissions" => "field-permissions",
        _ => return Lc::n(column.to_owned()),
    };
    Lc::t(key, &LOCALES_USER)
}

// **< delete_post >********************************************************************************

/// POST /admin/user/bundles/{id}/delete - Elimina un bloque de permisos (rechazado si algún rol lo
/// incluye).
///
/// Vuelve a mostrar la página y el orden indicados en `sort`/`dir`/`page`, tanto si el borrado
/// tiene éxito como si falla, en vez de reiniciar siempre a la primera página.
pub(crate) async fn delete_post(
    request: HttpRequest,
    web::Path(id): web::Path<i32>,
    web::Query(query): web::Query<BundlesQuery>,
) -> Result<Response, ErrorPage> {
    let acting = acting_user_id(&request)?;
    let result = bundle_admin::delete_bundle(id, acting).await;
    let params = query.params();

    if request.is_htmx() {
        let page_result = bundle_admin::list_bundles_page(&params)
            .await
            .unwrap_or_default();
        let message = result.err().as_ref().map(map_auth_error);
        let mut table = bundle_table(&params, page_result).with_message(message);
        let mut cx = Context::admin(request);
        Ok(HtmxResponse::new(table.render(&mut cx).await).into_response())
    } else {
        match result {
            Ok(()) => {
                let cx = Context::new(request);
                let target = cx
                    .route(ADMIN_BUNDLES_PATH.as_str())
                    .alter_param("sort", params.sort.as_str())
                    .alter_param("dir", params.dir)
                    .alter_param("page", params.page.to_string())
                    .to_string();
                Ok(Redirect::see_other(target).into_response())
            }
            Err(_) => Err(ErrorPage::BadRequest(request)),
        }
    }
}
