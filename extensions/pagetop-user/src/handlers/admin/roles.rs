//! Handlers de administración de roles.

use serde::Deserialize;

use std::collections::HashMap;

use pagetop::prelude::*;
use pagetop_htmx::prelude::*;
use pagetop_seaorm::db::*;

use crate::ADMIN_ROLES_PATH;
use crate::LOCALES_USER;
use crate::actions::RoleRecord;
use crate::component::admin::{RoleForm, RoleFormMode, RolePermissionsForm, RoleTable};
use crate::config;
use crate::entity::role;
use crate::error::AuthError;
use crate::fields::{self, FormFields};
use crate::handlers::admin::{
    acting_user_id, history_button, history_page, map_auth_error, permission_blocks,
    permission_groups,
};
use crate::permission::UserPermission;
use crate::role_path;
use crate::service::role_admin::{self, RoleBundle};
use crate::service::{PageParams, SortField, bundle_admin};
use crate::trail;

#[derive(Deserialize)]
pub(crate) struct RolesQuery {
    #[serde(default)]
    sort: Option<String>,
    #[serde(default)]
    dir: Option<String>,
    #[serde(default)]
    page: Option<u64>,
}

// **< list_get >***********************************************************************************

/// GET /admin/user/roles - Listado de roles (orden y paginación vía HTMX).
pub(crate) async fn list_get(
    request: HttpRequest,
    web::Query(query): web::Query<RolesQuery>,
) -> Result<Response, ErrorPage> {
    let params = PageParams {
        sort: SortField::from_query(query.sort.as_deref()),
        dir: SortDir::from_query(query.dir.as_deref()),
        page: query.page.unwrap_or(1).max(1),
        per_page: config::SETTINGS.admin.list_page_size,
    };

    let result = match role_admin::list_roles_page(&params).await {
        Ok(result) => result,
        Err(_) => return Err(ErrorPage::InternalError(request)),
    };

    let mut table = RoleTable::new()
        .with_items(result.items)
        .with_sort(params.sort)
        .with_dir(params.dir)
        .with_page(result.page)
        .with_per_page(result.per_page)
        .with_total(result.total);

    if request.is_htmx() {
        let mut cx = Context::admin(request);
        Ok(HtmxResponse::new(table.render(&mut cx).await).into_response())
    } else {
        let title = Lc::t("title-admin-roles", &LOCALES_USER);
        Ok(Page::admin(request)
            .with_title(title)
            .with_child(table)
            .with_child(hx_confirm::dialog_delete())
            .render()
            .await
            .into_response())
    }
}

// **< new_get / new_post >*************************************************************************

/// GET /admin/user/roles/new - Formulario de alta de rol.
pub(crate) async fn new_get(request: HttpRequest) -> Result<Response, ErrorPage> {
    let fields = FormFields::<RoleRecord>::editable(&request);
    let form = RoleForm::new()
        .with_mode(RoleFormMode::New)
        .with_fields(fields.controls());
    Ok(render_new_page(request, form).await)
}

#[derive(Deserialize)]
pub(crate) struct NewRoleFormData {
    machine_name: String,
    label: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    weight: String,
}

/// POST /admin/user/roles/new - Crea un rol, con los campos de otras extensiones.
///
/// Lee el cuerpo en bruto (`web::RawForm`): de él salen los datos del rol y, por su nombre, los
/// valores de los campos de otras extensiones (ver `crate::fields`).
pub(crate) async fn new_post(
    request: HttpRequest,
    raw: web::RawForm,
) -> Result<Response, ErrorPage> {
    let acting = acting_user_id(&request)?;
    let Some((form, values)) = parse_form::<NewRoleFormData>(&raw) else {
        return Err(ErrorPage::BadRequest(request));
    };
    let weight: i32 = form.weight.trim().parse().unwrap_or(0);

    let mut fields = FormFields::<RoleRecord>::editable(&request).with_values(values);
    let errors = check_fields(&mut fields, None).await;
    let result = if errors.is_empty() {
        role_admin::create_role(
            role_admin::NewRoleData {
                machine_name: form.machine_name.trim(),
                label: &form.label,
                description: util::non_blank(&form.description),
                weight,
            },
            &fields,
            acting,
        )
        .await
        .map_err(|err| vec![map_auth_error(&err)])
    } else {
        Err(errors)
    };

    match result {
        Ok(_) => {
            let cx = Context::admin(request);
            let target = cx.route(ADMIN_ROLES_PATH.as_str());
            Ok(Redirect::see_other(target).into_response())
        }
        Err(errors) => {
            let form_component = RoleForm::new()
                .with_mode(RoleFormMode::New)
                .with_machine_name(form.machine_name)
                .with_label(form.label)
                .with_description(form.description)
                .with_weight(weight)
                .with_fields(fields.controls())
                .with_errors(errors);
            Ok(render_new_page(request, form_component).await)
        }
    }
}

// Pantalla de alta de rol con `form`, vacío o con los datos enviados que no se pudieron guardar.
async fn render_new_page(request: HttpRequest, form: RoleForm) -> Response {
    let title = Lc::t("title-admin-role-new", &LOCALES_USER);
    Page::admin(request)
        .with_title(title)
        .with_child(form)
        .render()
        .await
        .into_response()
}

// Los datos propios de un formulario de rol, `T`, y los valores de los campos de otras extensiones,
// por su nombre: sólo los nombres con punto (ver `crate::fields`), para no retener ni llevar a la
// transacción el resto del cuerpo. `None` si el cuerpo no es un formulario válido.
fn parse_form<T: serde::de::DeserializeOwned>(
    raw: &web::RawForm,
) -> Option<(T, HashMap<String, String>)> {
    let values = serde_qs::from_bytes::<HashMap<String, String>>(&raw.0)
        .ok()?
        .into_iter()
        .filter(|(name, _)| name.contains('.'))
        .collect();
    Some((serde_qs::from_bytes(&raw.0).ok()?, values))
}

// Comprueba los campos de otras extensiones: los mensajes de los que no son válidos o, si no se han
// podido comprobar, el genérico, como un error de la base de datos al guardar (con el motivo en las
// trazas), para repintar el formulario sin perder lo enviado.
async fn check_fields(fields: &mut FormFields<RoleRecord>, record: Option<&RoleRecord>) -> Vec<Lc> {
    match fields.check(record).await {
        Ok(errors) => errors,
        Err(err) => vec![map_auth_error(&AuthError::from(err))],
    }
}

// Un error de la base de datos al leer los campos de otras extensiones: no se puede mostrar el rol.
fn fields_error(request: HttpRequest, err: DbErr) -> ErrorPage {
    trace::error!("Cannot read the fields of other extensions in a role: {err}");
    ErrorPage::InternalError(request)
}

// **< edit_get / edit_post >***********************************************************************

/// GET /admin/user/roles/{id}/edit - Formulario de edición de rol.
pub(crate) async fn edit_get(
    request: HttpRequest,
    web::Path(id): web::Path<i32>,
) -> Result<Response, ErrorPage> {
    let role = match role_admin::find_role(id).await {
        Ok(role) => role,
        Err(_) => return Err(ErrorPage::NotFound(request)),
    };
    if role.locked {
        return Err(ErrorPage::AccessDenied(request));
    }
    let fields = match FormFields::<RoleRecord>::editable(&request)
        .load(&RoleRecord::new(id))
        .await
    {
        Ok(fields) => fields,
        Err(err) => return Err(fields_error(request, err)),
    };

    let form = RoleForm::new()
        .with_mode(RoleFormMode::Edit)
        .with_role_id(Some(id))
        .with_machine_name(role.machine_name)
        .with_label(role.label)
        .with_description(role.description.unwrap_or_default())
        .with_weight(role.weight)
        .with_fields(fields.controls());
    Ok(render_edit_page(request, id, form).await)
}

#[derive(Deserialize)]
pub(crate) struct EditRoleFormData {
    label: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    weight: String,
}

/// POST /admin/user/roles/{id}/edit - Actualiza un rol (rechazado si está bloqueado), con los
/// campos de otras extensiones.
///
/// Lee el cuerpo en bruto, igual que `new_post`.
pub(crate) async fn edit_post(
    request: HttpRequest,
    web::Path(id): web::Path<i32>,
    raw: web::RawForm,
) -> Result<Response, ErrorPage> {
    let acting = acting_user_id(&request)?;
    let Some((form, values)) = parse_form::<EditRoleFormData>(&raw) else {
        return Err(ErrorPage::BadRequest(request));
    };
    let weight: i32 = form.weight.trim().parse().unwrap_or(0);

    let record = RoleRecord::new(id);
    let mut fields = FormFields::<RoleRecord>::editable(&request).with_values(values);
    let errors = check_fields(&mut fields, Some(&record)).await;
    let result = if errors.is_empty() {
        role_admin::update_role(
            id,
            role_admin::RoleUpdateData {
                label: &form.label,
                description: util::non_blank(&form.description),
                weight,
            },
            &fields,
            acting,
        )
        .await
        .map_err(|err| vec![map_auth_error(&err)])
    } else {
        Err(errors)
    };

    match result {
        Ok(()) => {
            let cx = Context::admin(request);
            let target = cx.route(ADMIN_ROLES_PATH.as_str());
            Ok(Redirect::see_other(target).into_response())
        }
        Err(errors) => {
            let machine_name = role_admin::find_role(id)
                .await
                .map(|role| role.machine_name)
                .unwrap_or_default();
            let form_component = RoleForm::new()
                .with_mode(RoleFormMode::Edit)
                .with_role_id(Some(id))
                .with_machine_name(machine_name)
                .with_label(form.label)
                .with_description(form.description)
                .with_weight(weight)
                .with_fields(fields.controls())
                .with_errors(errors);
            Ok(render_edit_page(request, id, form_component).await)
        }
    }
}

// Pantalla de edición del rol `id` con `form` ya relleno, sea con los datos guardados o con los
// enviados que no se pudieron guardar, y lo que aporten otras extensiones a la ficha
// (`RoleRecord`): sus botones en una fila tras el formulario, que lleva los suyos dentro, y su
// contenido después.
async fn render_edit_page(request: HttpRequest, id: i32, form: RoleForm) -> Response {
    let (extra_content, extra_actions) =
        action::record::RecordParts::collect(&RoleRecord::new(id)).into_parts();
    let title = Lc::t("title-admin-role-edit", &LOCALES_USER);
    Page::admin(request)
        .with_title(title)
        .with_child(form)
        .with_child(Flex::buttons().with_child(ChildOp::AddMany(extra_actions)))
        .with_child(ChildOp::AddMany(extra_content))
        .render()
        .await
        .into_response()
}

// **< view_get >***********************************************************************************

/// GET /admin/user/roles/{id}/view - Pantalla de sólo lectura con los datos del rol, sus bloques de
/// permisos y sus permisos, cada uno con su origen: propio o de qué bloques le llega.
pub(crate) async fn view_get(
    request: HttpRequest,
    web::Path(id): web::Path<i32>,
) -> Result<Response, ErrorPage> {
    let role = match role_admin::find_role(id).await {
        Ok(role) => role,
        Err(_) => return Err(ErrorPage::NotFound(request)),
    };
    let (granted, bundles) = match role_grants(id).await {
        Ok(grants) => grants,
        Err(_) => return Err(ErrorPage::InternalError(request)),
    };
    let extra = match fields::display_columns(&RoleRecord::new(id)).await {
        Ok(extra) => extra,
        Err(err) => return Err(fields_error(request, err)),
    };
    let mut page = Page::admin(request);

    let groups = permission_groups(&granted, &bundles, page.context());
    let back_href = page.route(ADMIN_ROLES_PATH.as_str());
    let details_block = role_view_details(&role, &bundles, extra, page.context_mut()).await;
    let empty = Lc::t("empty-role-permissions", &LOCALES_USER);
    let permission_blocks = permission_blocks(&groups, !bundles.is_empty(), empty, page.context());

    let title = Lc::t("title-admin-role-view", &LOCALES_USER);
    let mut page = page.with_title(title).with_child(details_block);
    for block in permission_blocks {
        page = page.with_child(block);
    }
    // Lo que aporten otras extensiones a la ficha: su contenido tras los permisos y sus botones en
    // la fila de botones, tras «Historial» y antes de «Volver».
    let (extra_content, extra_actions) =
        action::record::RecordParts::collect(&RoleRecord::new(id)).into_parts();
    let mut buttons = Flex::buttons();
    // Un rol del sistema no se edita (sí sus permisos, en su propia pantalla).
    if !role.locked {
        buttons = buttons.with_child(Button::edit(role_path(id, "edit")));
    }
    if let Some(history) = history_button(role_path(id, "history")) {
        buttons = buttons.with_child(history);
    }
    let buttons = buttons
        .with_child(ChildOp::AddMany(extra_actions))
        .with_child(Button::back(back_href));

    Ok(page
        .with_child(ChildOp::AddMany(extra_content))
        .with_child(buttons)
        .render()
        .await
        .into_response())
}

// Permisos propios del rol y sus bloques de permisos, con los permisos de cada uno.
async fn role_grants(id: i32) -> Result<(Vec<String>, Vec<RoleBundle>), AuthError> {
    Ok((
        role_admin::role_permission_keys(id).await?,
        role_admin::role_bundles(id).await?,
    ))
}

// Bloque de sólo lectura con los datos del rol, sus bloques de permisos si tiene y las columnas de
// los campos de otras extensiones (`extra`, con su nombre y su valor).
async fn role_view_details(
    role: &role::Model,
    bundles: &[RoleBundle],
    extra: Vec<(Lc, Lc)>,
    cx: &mut Context,
) -> Block {
    let mut table = Table::new()
        .with_prop(PropsOp::add_classes("user-admin-table"))
        .with_row(
            table::Row::new()
                .with_cell(Lc::t("field-machine-name", &LOCALES_USER))
                .with_cell(role.machine_name.as_str()),
        )
        .with_row(
            table::Row::new()
                .with_cell(Lc::t("field-label", &LOCALES_USER))
                .with_cell(crate::role_label(role.id, &role.label)),
        )
        .with_row(
            table::Row::new()
                .with_cell(Lc::t("field-description", &LOCALES_USER))
                .with_cell(role.description.as_deref().unwrap_or("-")),
        )
        .with_row(
            table::Row::new()
                .with_cell(Lc::t("field-weight", &LOCALES_USER))
                .with_cell(role.weight.to_string()),
        );
    if !bundles.is_empty() {
        table.alter_row(
            table::Row::new()
                .with_cell(Lc::t("field-bundles", &LOCALES_USER))
                .with_cell(bundle_labels(bundles)),
        );
    }
    for (label, value) in extra {
        table.alter_row(table::Row::new().with_cell(label).with_cell(value));
    }

    if role.locked {
        let badge = Badge::warning(Lc::t("badge-system-role", &LOCALES_USER))
            .render(cx)
            .await;
        table = table.with_row(
            table::Row::new()
                .with_cell("")
                .with_cell(Html::with(move |_| badge.clone())),
        );
    }

    Block::new()
        .with_title(Lc::t("title-role-details", &LOCALES_USER))
        .with_child(table)
}

// Etiquetas de los bloques, separadas por comas.
fn bundle_labels(bundles: &[RoleBundle]) -> String {
    let mut text = String::new();
    for role_bundle in bundles {
        if !text.is_empty() {
            text.push_str(", ");
        }
        text.push_str(&role_bundle.bundle.label);
    }
    text
}

// **< history_get >********************************************************************************

/// GET /admin/user/roles/{id}/history - Historial de los cambios del rol, si la aplicación declara
/// una fuente del historial (ver `pagetop_seaorm::db::audit`).
pub(crate) async fn history_get(
    request: HttpRequest,
    web::Path(id): web::Path<i32>,
) -> Result<Response, ErrorPage> {
    let Ok(role) = role_admin::find_role(id).await else {
        return Err(ErrorPage::NotFound(request));
    };
    let title = Lc::t("title-admin-role-history", &LOCALES_USER)
        .with_lc("name", crate::role_label(id, &role.label));
    history_page(
        request,
        title,
        trail::ROLES,
        id,
        role_path(id, "view"),
        |table| table.with_column_label(history_column_label),
    )
    .await
}

// Nombre visible de una columna del historial de un rol: las suyas, o las de los campos de otras
// extensiones con el nombre que les den.
fn history_column_label(column: &str) -> Lc {
    let key = match column {
        "machine_name" => "field-machine-name",
        "label" => "field-label",
        "description" => "field-description",
        "weight" => "field-weight",
        "permissions" => "field-permissions",
        "bundles" => "field-bundles",
        _ => {
            return fields::column_label::<RoleRecord>(column)
                .unwrap_or_else(|| Lc::n(column.to_owned()));
        }
    };
    Lc::t(key, &LOCALES_USER)
}

// **< delete_post >********************************************************************************

/// POST /admin/user/roles/{id}/delete - Elimina un rol (rechazado si está bloqueado o en uso).
///
/// Vuelve a mostrar la página/orden indicados en `sort`/`dir`/`page` (propagados desde la fila que
/// inició el borrado), tanto si el borrado tiene éxito como si falla, en vez de reiniciar siempre a
/// la primera página.
pub(crate) async fn delete_post(
    request: HttpRequest,
    web::Path(id): web::Path<i32>,
    web::Query(query): web::Query<RolesQuery>,
) -> Result<Response, ErrorPage> {
    let acting = acting_user_id(&request)?;
    let result = role_admin::delete_role(id, acting).await;

    if request.is_htmx() {
        let params = PageParams {
            sort: SortField::from_query(query.sort.as_deref()),
            dir: SortDir::from_query(query.dir.as_deref()),
            page: query.page.unwrap_or(1).max(1),
            per_page: config::SETTINGS.admin.list_page_size,
        };
        let page_result = role_admin::list_roles_page(&params)
            .await
            .unwrap_or_default();
        let message = result.err().as_ref().map(map_auth_error);
        let mut table = RoleTable::new()
            .with_items(page_result.items)
            .with_sort(params.sort)
            .with_dir(params.dir)
            .with_page(page_result.page)
            .with_per_page(page_result.per_page)
            .with_total(page_result.total)
            .with_message(message);
        let mut cx = Context::admin(request);
        Ok(HtmxResponse::new(table.render(&mut cx).await).into_response())
    } else {
        match result {
            Ok(()) => {
                let cx = Context::new(request);
                let target = cx
                    .route(ADMIN_ROLES_PATH.as_str())
                    .alter_param(
                        "sort",
                        SortField::from_query(query.sort.as_deref()).as_str(),
                    )
                    .alter_param("dir", SortDir::from_query(query.dir.as_deref()))
                    .alter_param("page", query.page.unwrap_or(1).max(1).to_string())
                    .to_string();
                Ok(Redirect::see_other(target).into_response())
            }
            Err(_) => Err(ErrorPage::BadRequest(request)),
        }
    }
}

// **< permissions_get / permissions_post >*********************************************************

// Pantalla de los permisos del rol `id`, con los bloques de `bundle_ids` y los permisos propios de
// `granted` marcados: los guardados o, tras un error, los enviados. Junto a cada permiso, los
// bloques guardados del rol que lo incluyen.
async fn render_permissions_page(
    request: HttpRequest,
    id: i32,
    granted: &[String],
    bundle_ids: &[i32],
    error: Option<Lc>,
) -> Result<Response, ErrorPage> {
    let (Ok(all_bundles), Ok(saved)) = (
        bundle_admin::all_bundles().await,
        role_admin::role_bundles(id).await,
    ) else {
        return Err(ErrorPage::InternalError(request));
    };
    let page = Page::admin(request);
    let bundles = all_bundles
        .into_iter()
        .map(|bundle| (bundle.id, bundle.label, bundle_ids.contains(&bundle.id)))
        .collect();
    let groups = permission_groups(granted, &saved, page.context());

    let title = Lc::t("title-admin-role-permissions", &LOCALES_USER);
    Ok(page
        .with_title(title)
        .with_child(
            RolePermissionsForm::new()
                .with_role_id(id)
                .with_bundles(bundles)
                .with_groups(groups)
                .with_error(error),
        )
        .render()
        .await
        .into_response())
}

/// GET /admin/user/roles/{id}/permissions - Formulario de los bloques de permisos y los permisos
/// propios de un rol. Permitido aunque el rol esté bloqueado: los roles de sistema también
/// necesitan permisos.
pub(crate) async fn permissions_get(
    request: HttpRequest,
    web::Path(id): web::Path<i32>,
) -> Result<Response, ErrorPage> {
    require_permission(&request, &UserPermission::AdminPermissions)?;

    if role_admin::find_role(id).await.is_err() {
        return Err(ErrorPage::NotFound(request));
    }
    let (granted, bundles) = match role_grants(id).await {
        Ok(grants) => grants,
        Err(_) => return Err(ErrorPage::InternalError(request)),
    };
    let bundle_ids: Vec<i32> = bundles
        .iter()
        .map(|role_bundle| role_bundle.bundle.id)
        .collect();
    render_permissions_page(request, id, &granted, &bundle_ids, None).await
}

#[derive(Deserialize)]
pub(crate) struct RolePermissionsFormData {
    #[serde(default)]
    permission_keys: Vec<String>,
    #[serde(default)]
    bundle_ids: Vec<i32>,
}

/// POST /admin/user/roles/{id}/permissions - Reemplaza los bloques de permisos y los permisos
/// propios de un rol.
///
/// Usa `web::RawForm` + `serde_qs` en lugar de `web::Form` (basado en `serde_urlencoded`, que no
/// deserializa claves repetidas como `permission_keys=a&permission_keys=b` en un `Vec<T>`).
pub(crate) async fn permissions_post(
    request: HttpRequest,
    web::Path(id): web::Path<i32>,
    raw: web::RawForm,
) -> Result<Response, ErrorPage> {
    require_permission(&request, &UserPermission::AdminPermissions)?;

    let Ok(form) = serde_qs::from_bytes::<RolePermissionsFormData>(&raw.0) else {
        return Err(ErrorPage::BadRequest(request));
    };

    let acting = acting_user_id(&request)?;
    let result =
        role_admin::set_role_permissions(id, &form.permission_keys, &form.bundle_ids, acting).await;
    match result {
        Ok(()) => {
            let cx = Context::admin(request);
            let target = cx.route(ADMIN_ROLES_PATH.as_str());
            Ok(Redirect::see_other(target).into_response())
        }
        Err(err) => {
            let error = Some(map_auth_error(&err));
            render_permissions_page(request, id, &form.permission_keys, &form.bundle_ids, error)
                .await
        }
    }
}
