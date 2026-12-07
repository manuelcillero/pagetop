//! Handlers de administración de roles.

use serde::Deserialize;

use pagetop::prelude::*;
use pagetop_htmx::prelude::*;

use crate::ADMIN_ROLES_PATH;
use crate::LOCALES_USER;
use crate::actions::RoleRecord;
use crate::component::admin::{
    PermissionGroups, RoleForm, RoleFormMode, RolePermissionsForm, RoleTable,
};
use crate::config;
use crate::entity::role;
use crate::handlers::admin::{acting_user_id, history_button, history_page, map_auth_error};
use crate::permission::UserPermission;
use crate::role_path;
use crate::service::role_admin::{self, RolePageParams, RoleSortField};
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
    let params = RolePageParams {
        sort: RoleSortField::from_query(query.sort.as_deref()),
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
    let page = Page::admin(request);
    let title = Lc::t("title-admin-role-new", &LOCALES_USER);
    Ok(page
        .with_title(title)
        .with_child(RoleForm::new().with_mode(RoleFormMode::New))
        .render()
        .await
        .into_response())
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

/// POST /admin/user/roles/new - Crea un rol.
pub(crate) async fn new_post(
    request: HttpRequest,
    web::Form(form): web::Form<NewRoleFormData>,
) -> Result<Response, ErrorPage> {
    let acting = acting_user_id(&request)?;
    let weight: i32 = form.weight.trim().parse().unwrap_or(0);

    let result = role_admin::create_role(
        role_admin::NewRoleData {
            machine_name: form.machine_name.trim(),
            label: &form.label,
            description: util::non_blank(&form.description),
            weight,
        },
        acting,
    )
    .await;

    match result {
        Ok(_) => {
            let cx = Context::admin(request);
            let target = cx.route(ADMIN_ROLES_PATH.as_str());
            Ok(Redirect::see_other(target).into_response())
        }
        Err(err) => {
            let page = Page::admin(request);
            let form_component = RoleForm::new()
                .with_mode(RoleFormMode::New)
                .with_machine_name(form.machine_name)
                .with_label(form.label)
                .with_description(form.description)
                .with_weight(weight)
                .with_error(map_auth_error(&err));
            let title = Lc::t("title-admin-role-new", &LOCALES_USER);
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

    let form = RoleForm::new()
        .with_mode(RoleFormMode::Edit)
        .with_role_id(Some(id))
        .with_machine_name(role.machine_name)
        .with_label(role.label)
        .with_description(role.description.unwrap_or_default())
        .with_weight(role.weight);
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

/// POST /admin/user/roles/{id}/edit - Actualiza un rol (rechazado si está bloqueado).
pub(crate) async fn edit_post(
    request: HttpRequest,
    web::Path(id): web::Path<i32>,
    web::Form(form): web::Form<EditRoleFormData>,
) -> Result<Response, ErrorPage> {
    let acting = acting_user_id(&request)?;
    let weight: i32 = form.weight.trim().parse().unwrap_or(0);

    let result = role_admin::update_role(
        id,
        role_admin::RoleUpdateData {
            label: &form.label,
            description: util::non_blank(&form.description),
            weight,
        },
        acting,
    )
    .await;

    match result {
        Ok(()) => {
            let cx = Context::admin(request);
            let target = cx.route(ADMIN_ROLES_PATH.as_str());
            Ok(Redirect::see_other(target).into_response())
        }
        Err(err) => {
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
                .with_error(map_auth_error(&err));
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

/// GET /admin/user/roles/{id}/view - Pantalla de sólo lectura con los datos del rol y todos los
/// permisos del catálogo, marcando los que tiene concedidos.
pub(crate) async fn view_get(
    request: HttpRequest,
    web::Path(id): web::Path<i32>,
) -> Result<Response, ErrorPage> {
    let role = match role_admin::find_role(id).await {
        Ok(role) => role,
        Err(_) => return Err(ErrorPage::NotFound(request)),
    };
    let selected = match role_admin::role_permission_keys(id).await {
        Ok(keys) => keys,
        Err(_) => return Err(ErrorPage::InternalError(request)),
    };
    let mut page = Page::admin(request);

    let groups = build_permission_groups(&selected, page.context());
    let back_href = page.route(ADMIN_ROLES_PATH.as_str());
    let details_block = role_view_details(&role, page.context_mut()).await;

    let title = Lc::t("title-admin-role-view", &LOCALES_USER);
    let mut page = page.with_title(title).with_child(details_block);
    for group_block in role_view_permissions(&groups) {
        page = page.with_child(group_block);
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

// Bloque de sólo lectura con los datos del rol.
async fn role_view_details(role: &role::Model, cx: &mut Context) -> Block {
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

// Un bloque por grupo del catálogo con los permisos concedidos al rol; los grupos sin ninguno no se
// muestran. Si el rol no tiene ningún permiso, un único bloque lo indica.
fn role_view_permissions(groups: &PermissionGroups) -> Vec<Block> {
    let blocks: Vec<Block> = groups
        .iter()
        .filter(|(_, perms)| perms.iter().any(|(_, _, granted)| *granted))
        .map(|(group_label, perms)| {
            let mut table = Table::new().with_prop(PropsOp::add_classes("user-admin-table"));
            for (_key, label, _) in perms.iter().filter(|(_, _, granted)| *granted) {
                table = table.with_row(table::Row::new().with_cell(label.clone()));
            }
            Block::new()
                .with_title(group_label.clone())
                .with_child(table)
        })
        .collect();

    if blocks.is_empty() {
        return vec![
            Block::new()
                .with_title(Lc::t("title-admin-permissions", &LOCALES_USER))
                .with_child(
                    Table::new().with_empty(Lc::t("empty-role-permissions", &LOCALES_USER)),
                ),
        ];
    }
    blocks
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

// Nombre visible de una columna del historial de un rol.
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
        let params = RolePageParams {
            sort: RoleSortField::from_query(query.sort.as_deref()),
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
                        RoleSortField::from_query(query.sort.as_deref()).as_str(),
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

fn build_permission_groups(selected: &[String], cx: &Context) -> PermissionGroups {
    let registry = PermissionRegistry::global();
    registry
        .groups_sorted(cx)
        .into_iter()
        .map(|(group, group_label)| {
            let perms = registry
                .by_group(group)
                .map(|permission| {
                    let key = permission.key();
                    let checked = selected.iter().any(|k| k.as_str() == key);
                    (key, permission.label(), checked)
                })
                .collect();
            (group_label.clone(), perms)
        })
        .collect()
}

/// GET /admin/user/roles/{id}/permissions - Formulario de asignación de permisos de un rol.
/// Permitido aunque el rol esté bloqueado: los roles de sistema también necesitan permisos.
pub(crate) async fn permissions_get(
    request: HttpRequest,
    web::Path(id): web::Path<i32>,
) -> Result<Response, ErrorPage> {
    require_permission(&request, &UserPermission::AdminPermissions)?;

    if role_admin::find_role(id).await.is_err() {
        return Err(ErrorPage::NotFound(request));
    }
    let selected = match role_admin::role_permission_keys(id).await {
        Ok(keys) => keys,
        Err(_) => return Err(ErrorPage::InternalError(request)),
    };
    let page = Page::admin(request);

    let groups = build_permission_groups(&selected, page.context());

    let title = Lc::t("title-admin-role-permissions", &LOCALES_USER);
    Ok(page
        .with_title(title)
        .with_child(
            RolePermissionsForm::new()
                .with_role_id(id)
                .with_groups(groups),
        )
        .render()
        .await
        .into_response())
}

#[derive(Deserialize)]
pub(crate) struct RolePermissionsFormData {
    #[serde(default)]
    permission_keys: Vec<String>,
}

/// POST /admin/user/roles/{id}/permissions - Reemplaza el conjunto de permisos de un rol.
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
    match role_admin::set_role_permissions(id, &form.permission_keys, acting).await {
        Ok(()) => {
            let cx = Context::admin(request);
            let target = cx.route(ADMIN_ROLES_PATH.as_str());
            Ok(Redirect::see_other(target).into_response())
        }
        Err(err) => {
            let page = Page::admin(request);

            let groups = build_permission_groups(&form.permission_keys, page.context());
            let form_component = RolePermissionsForm::new()
                .with_role_id(id)
                .with_groups(groups)
                .with_error(map_auth_error(&err));
            let title = Lc::t("title-admin-role-permissions", &LOCALES_USER);
            Ok(page
                .with_title(title)
                .with_child(form_component)
                .render()
                .await
                .into_response())
        }
    }
}
