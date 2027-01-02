// Páginas de administración de los catálogos, iguales para todos: cada una recibe la definición del
// catálogo, que `Catalogs::configure_router()` fija al montar sus rutas.

use pagetop::prelude::*;
use pagetop_htmx::hx_table::sort_link;
use pagetop_htmx::prelude::*;
use pagetop_htmx::{hx, hx_confirm, hx_filter, hx_pager};
use pagetop_seaorm::db::*;

use serde::Deserialize;
use serde_json::Value as Json;

use std::collections::HashMap;

use crate::catalog::{Catalog, Field, FieldKind};
use crate::config;
use crate::declare::catalog as find_catalog;
use crate::import;
use crate::record::{FieldValue, Record};
use crate::schema::{CODE, DISPLAY_ORDER, NAME, NAME_LANG, NAME_MAX_LEN};
use crate::service::{
    self, Author, CatalogError, Input, ListParams, RowAction, SortField, StatusFilter,
    column_label, default_lang, translation_input, translation_languages,
};

// Identificador del listado, que actualizan el filtro, el orden, el paginador y las acciones de
// cada fila.
const LIST_ID: &str = "catalog-list";
const LIST_TARGET: &str = "#catalog-list";
const FILTER_ID: &str = "catalog-filter";

// Ruta completa del catálogo, o de una de sus páginas (`"new"`, `"{id}/edit"`...).
fn path(catalog: &Catalog, rest: &str) -> String {
    if rest.is_empty() {
        admin_path(catalog.path())
    } else {
        admin_path(&util::join!(catalog.path(), "/", rest))
    }
}

fn record_page(catalog: &Catalog, id: i32, page: &str) -> String {
    path(catalog, &util::join!(id.to_string(), "/", page))
}

fn user_id(request: &HttpRequest) -> Option<i32> {
    request.extension::<CurrentUser>().and_then(|u| u.id())
}

fn internal_error(request: &HttpRequest, err: impl std::fmt::Display) -> ErrorPage {
    trace::error!("Catalog page failed: {err}");
    ErrorPage::InternalError(request.clone())
}

// **< Confirmación de los cambios >****************************************************************

// Valores enviados con un formulario, por su nombre.
type Values = HashMap<String, String>;

fn pending_change(catalog: &'static Catalog, action: audit::AuditAction) -> audit::PendingChange {
    audit::PendingChange::new(action, catalog.manage_permission())
}

// Quién hace el cambio `action`: el usuario de la sesión o, si el catálogo pide confirmarlo, quien
// lo confirma con los valores enviados. Se llama con los datos ya comprobados y antes de escribir.
async fn author(
    catalog: &'static Catalog,
    request: &HttpRequest,
    action: audit::AuditAction,
    values: &Values,
) -> Result<Author, CatalogError> {
    let Some(confirmation) = catalog.confirmation() else {
        return Ok(Author::Session(user_id(request)));
    };
    confirmation
        .confirm(request, &pending_change(catalog, action), values)
        .await
        .map(Author::Confirmed)
        .map_err(CatalogError::NotConfirmed)
}

// El control con el que se confirma el cambio `action`, si el catálogo lo pide: el que trae `err`,
// si no se ha podido confirmar, o uno con los valores enviados.
fn confirmation_control(
    catalog: &'static Catalog,
    action: audit::AuditAction,
    values: &Values,
    err: Option<&CatalogError>,
) -> Option<Child> {
    let confirmation = catalog.confirmation()?;
    Some(match err {
        Some(CatalogError::NotConfirmed(control)) => control.clone(),
        _ => confirmation.control(&pending_change(catalog, action), values),
    })
}

// **< Listado >************************************************************************************

#[derive(AutoDefault, Deserialize)]
pub(crate) struct ListQuery {
    #[serde(default)]
    q: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    sort: Option<String>,
    #[serde(default)]
    dir: Option<String>,
    // Como texto: con `flatten`, todos los valores llegan como texto.
    #[serde(default)]
    page: Option<String>,
    // Filtros por campo (`f_<columna>`).
    #[serde(flatten)]
    filters: HashMap<String, String>,
}

impl ListQuery {
    fn params(&self, catalog: &Catalog) -> ListParams {
        let sort = SortField::from_query(catalog, self.sort.as_deref());
        ListParams {
            query: self.q.clone().unwrap_or_default(),
            status: StatusFilter::from_query(self.status.as_deref()),
            filters: catalog
                .fields()
                .iter()
                .filter(|f| f.filter())
                .filter_map(|f| {
                    let value = self.filters.get(&filter_param(f.column()))?.trim();
                    (!value.is_empty()).then(|| (f.column(), value.to_owned()))
                })
                .collect(),
            sort,
            // El orden puesto a mano no tiene sentido del revés.
            dir: match sort {
                SortField::DisplayOrder => SortDir::Asc,
                _ => SortDir::from_query(self.dir.as_deref()),
            },
            page: self
                .page
                .as_deref()
                .and_then(|p| p.parse().ok())
                .unwrap_or(1)
                .max(1),
        }
    }
}

// Parámetro del filtro por el campo `column`.
fn filter_param(column: &str) -> String {
    util::join!("f_", column)
}

// **< Nombres de los registros >*******************************************************************

// Nombre de cada registro del catálogo al que se refiere el calificador de `catalog`, por `id`.
async fn qualifier_names(
    catalog: &Catalog,
    cx: &Context,
) -> Result<HashMap<i32, String>, CatalogError> {
    let Some((column, _)) = catalog.qualifier() else {
        return Ok(HashMap::new());
    };
    let Some(FieldKind::Reference(target)) = catalog.field(column).map(Field::kind) else {
        return Ok(HashMap::new());
    };
    let Some(target) = find_catalog(target) else {
        return Ok(HashMap::new());
    };
    Ok(service::all(target)
        .await?
        .iter()
        .map(|r| (r.id(), r.localized_name(cx).to_owned()))
        .collect())
}

// Nombre con el que se identifica un registro: «código - nombre» o, sin código, el nombre,
// calificado si el catálogo tiene calificador.
fn record_label(
    catalog: &Catalog,
    record: &Record,
    qualifiers: &HashMap<i32, String>,
    cx: &Context,
) -> String {
    let name = record.localized_name(cx);
    if catalog.has_code() {
        return util::join!(record.code(), " - ", name);
    }
    if let Some((column, qualify)) = catalog.qualifier()
        && let Some(qualifier) = record
            .value(catalog, column)
            .and_then(FieldValue::as_int)
            .and_then(|id| qualifiers.get(&id))
    {
        return qualify(name, qualifier);
    }
    name.to_owned()
}

// Nombre de cada registro del catálogo, por `id`, con si está activo, en el orden de presentación:
// el puesto a mano, si el catálogo lo usa, y el nombre que se muestra, sin distinguir mayúsculas ni
// acentos en el idioma de `cx`; con los bytes del nombre, `DELL` iría antes que `acer`.
async fn labels(catalog: &Catalog, cx: &Context) -> Result<Vec<(i32, String, bool)>, CatalogError> {
    let qualifiers = qualifier_names(catalog, cx).await?;
    let mut records = service::all(catalog).await?;
    let by_hand = catalog.has_display_order();
    records.sort_by_cached_key(|r| {
        let order = by_hand.then(|| r.display_order());
        (order, cx.collation_key(r.localized_name(cx)), r.id())
    });
    Ok(records
        .iter()
        .map(|r| {
            (
                r.id(),
                record_label(catalog, r, &qualifiers, cx),
                r.is_active(),
            )
        })
        .collect())
}

// Ruta del listado con su estado (búsqueda, estado, orden y página), para volver a él.
fn list_route(catalog: &Catalog, cx: &Context, params: &ListParams, page: bool) -> RoutePath {
    with_state(catalog, cx.route(path(catalog, "")), params, page)
}

// Añade a `route` el estado del listado.
fn with_state(
    catalog: &Catalog,
    mut route: RoutePath,
    params: &ListParams,
    page: bool,
) -> RoutePath {
    if !params.query.is_empty() {
        route.alter_param("q", &params.query);
    }
    if params.status != StatusFilter::default() {
        route.alter_param("status", params.status.as_str());
    }
    if params.sort != SortField::default_of(catalog) {
        route.alter_param("sort", params.sort.as_str());
    }
    if params.dir != SortDir::default() {
        route.alter_param("dir", params.dir.as_str());
    }
    for (column, value) in &params.filters {
        route.alter_param(filter_param(column), value);
    }
    if page && params.page > 1 {
        route.alter_param("page", params.page.to_string());
    }
    route
}

async fn filter(
    catalog: &Catalog,
    params: &ListParams,
    cx: &Context,
) -> Result<ListFilter, CatalogError> {
    let mut filter = ListFilter::new()
        .with_id(FILTER_ID)
        .with_filter_action(path(catalog, ""))
        .with_field(
            form::input::Field::search()
                .with_name("q")
                .with_value(&params.query)
                .with_label(t!("filter-search"))
                // Sin ayuda bajo el campo, que descuadraría la fila del filtro: la pista va dentro.
                .with_placeholder(if catalog.has_code() {
                    t!("placeholder-search")
                } else {
                    t!("placeholder-search-name")
                }),
        );
    for field in catalog.fields().iter().filter(|f| f.filter()) {
        let current = params
            .filters
            .iter()
            .find(|(column, _)| *column == field.column())
            .map_or("", |(_, value)| value.as_str());
        let options: Vec<(String, Lc)> = match field.kind() {
            FieldKind::Reference(target) => match find_catalog(target) {
                Some(target) => labels(target, cx)
                    .await?
                    .into_iter()
                    .map(|(id, label, _)| (id.to_string(), Lc::n(label)))
                    .collect(),
                None => Vec::new(),
            },
            FieldKind::Choice(choices) => choices
                .iter()
                .map(|(value, label)| ((*value).to_owned(), label.clone()))
                .collect(),
            FieldKind::Boolean => vec![
                ("true".to_owned(), t!("value-yes")),
                ("false".to_owned(), t!("value-no")),
            ],
            _ => Vec::new(),
        };
        filter = filter.with_field(
            form::select::Field::new()
                .with_name(filter_param(field.column()))
                .with_label(field.label().clone())
                .with_item(("", t!("filter-all")))
                .with_list(options)
                .with_value(current),
        );
    }
    Ok(hx_filter::boost(
        filter.with_field(
            form::select::Field::new()
                .with_name("status")
                .with_label(t!("filter-status"))
                .with_list([
                    (StatusFilter::Active.as_str(), t!("status-active")),
                    (StatusFilter::Inactive.as_str(), t!("status-inactive")),
                    (StatusFilter::All.as_str(), t!("status-all")),
                ])
                .with_value(params.status.as_str()),
        ),
        LIST_TARGET,
    ))
}

// Columna con el enlace que ordena el listado por `field`, o que invierte el orden si ya lo está.
// En el orden puesto a mano, el predeterminado, no hay nada que invertir: su columna sólo sirve
// para volver a él, sin enlace cuando es el vigente.
fn sort_column(
    catalog: &Catalog,
    cx: &Context,
    params: &ListParams,
    field: SortField,
    label: Lc,
) -> table::Column {
    let active = (params.sort == field).then_some(params.dir);
    if active.is_some() && field == SortField::DisplayOrder {
        return table::Column::new(label).with_sort(table::SortLink::default().with_dir(active));
    }
    let mut sorted = params.clone();
    sorted.sort = field;
    sorted.dir = SortDir::next_for(active);
    // Siempre con el orden, también el predeterminado: sin parámetros, el enlace restauraría el
    // último estado del listado (ver `web::remember_query()`).
    let mut route = list_route(catalog, cx, &sorted, false);
    route.alter_param("sort", field.as_str());
    table::Column::new(label).with_sort(sort_link(route, LIST_TARGET, active))
}

// Nombres de los registros a los que se refieren los campos, por columna e `id`.
type Names = HashMap<&'static str, HashMap<i32, String>>;

// Nombre del registro `id` al que se refiere el campo `field`, si se conoce.
fn name_of(names: &Names, field: &Field, id: i32) -> Option<Lc> {
    let name = names.get(field.column())?.get(&id)?;
    Some(Lc::n(name.clone()))
}

// Texto de un valor en el listado, con los nombres de los registros a los que se refieren los
// campos.
fn display_value(field: &Field, value: &FieldValue, names: &Names, cx: &Context) -> Lc {
    if let Some(name) = value.as_int().and_then(|id| name_of(names, field, id)) {
        return name;
    }
    match (field.kind(), value) {
        (_, value) if value.is_empty() => Lc::n("-"),
        (FieldKind::Boolean, value) => t!(if value.as_bool() {
            "value-yes"
        } else {
            "value-no"
        }),
        (FieldKind::Choice(options), FieldValue::Text(Some(text))) => options
            .iter()
            .find(|(v, _)| v == text)
            .map_or_else(|| Lc::n(text.clone()), |(_, label)| label.clone()),
        (FieldKind::Choices(options), FieldValue::List(list)) => {
            Lc::n(choice_labels(options, list, cx))
        }
        (FieldKind::Date, FieldValue::Date(Some(date))) => {
            Lc::n(cx.format_date(*date, DateFormat::Medium))
        }
        (_, value) => Lc::n(value.to_form()),
    }
}

// Etiquetas de las opciones elegidas `chosen`, separadas por comas, en el idioma de `cx`.
fn choice_labels(
    options: &[(&'static str, Lc)],
    chosen: &[impl AsRef<str>],
    cx: &Context,
) -> String {
    chosen
        .iter()
        .map(|value| {
            let value = value.as_ref();
            options
                .iter()
                .find(|(v, _)| *v == value)
                .and_then(|(_, label)| label.lookup(cx))
                .unwrap_or_else(|| value.to_owned())
        })
        .collect::<Vec<_>>()
        .join(", ")
}

// Nombres de los registros a los que se refieren los campos `fields`. Sólo se leen los que da `ids`
// para cada uno, que son los que se van a mostrar.
async fn reference_names(
    fields: impl Iterator<Item = &Field>,
    ids: impl Fn(&Field) -> Vec<i32>,
    cx: &Context,
) -> Result<Names, CatalogError> {
    let mut names = Names::new();
    for field in fields {
        let ids = ids(field);
        if ids.is_empty() {
            continue;
        }
        let found = if let FieldKind::Reference(target) = field.kind() {
            let Some(target) = find_catalog(target) else {
                continue;
            };
            let qualifiers = qualifier_names(target, cx).await?;
            let found = service::by_id(target, &ids).await?;
            found
                .iter()
                .map(|r| (r.id(), record_label(target, r, &qualifiers, cx)))
                .collect()
        } else if let Some(source) = field.records() {
            let found = source.by_id(&ids).await?;
            found
                .iter()
                .map(|r| (r.id(), r.name().to_owned()))
                .collect()
        } else {
            continue;
        };
        names.insert(field.column(), found);
    }
    Ok(names)
}

async fn list_view(
    catalog: &'static Catalog,
    cx: &mut Context,
    params: &ListParams,
) -> Result<ListView, CatalogError> {
    let page = service::list(catalog, params).await?;
    let can_manage = cx.has_permission(catalog.manage_permission());
    let listed: Vec<&Field> = catalog.fields().iter().filter(|f| f.in_list()).collect();
    let ids = |field: &Field| {
        let records = page.items.iter();
        service::distinct(records.filter_map(|record| service::id_in(catalog, field, record)))
    };
    let names = reference_names(listed.iter().copied(), ids, cx).await?;
    let qualifiers = qualifier_names(catalog, cx).await?;

    let mut table = Table::new().with_prop(PropsOp::add_classes("catalog-table"));
    if catalog.has_code() {
        table = table.with_column(sort_column(
            catalog,
            cx,
            params,
            SortField::Code,
            t!("field-code"),
        ));
    }
    table = table.with_column(sort_column(
        catalog,
        cx,
        params,
        SortField::Name,
        t!("field-name"),
    ));
    for field in &listed {
        let label = field.label().clone();
        table = if field.sort() {
            let sort = SortField::Field(field.column());
            table.with_column(sort_column(catalog, cx, params, sort, label))
        } else {
            table.with_column(label)
        };
    }
    if catalog.has_display_order() {
        table = table.with_column(sort_column(
            catalog,
            cx,
            params,
            SortField::DisplayOrder,
            t!("field-display-order"),
        ));
    }
    table = table
        .with_column(t!("col-actions"))
        .with_empty(t!("empty-list"));

    let mut state = params.clone();
    state.page = page.page;
    for record in &page.items {
        let mut row = table::Row::new();
        if catalog.has_code() {
            row = row.with_cell(record.code().to_owned());
        }
        let name = record.localized_name(cx).to_owned();
        row = row.with_cell(if record.is_active() {
            Html::with(move |_| html! { (name) })
        } else {
            let badge = Badge::neutral(t!("status-inactive")).render(cx).await;
            Html::with(move |_| html! { (name) " " (badge) })
        });
        for field in &listed {
            let value = record
                .value(catalog, field.column())
                .cloned()
                .unwrap_or_else(|| FieldValue::empty(field.kind()));
            row = row.with_cell(display_value(field, &value, &names, cx));
        }
        if catalog.has_display_order() {
            row = row.with_cell(record.display_order().to_string());
        }
        let label = record_label(catalog, record, &qualifiers, cx);
        let actions = row_actions(catalog, cx, record, label, &state, can_manage).await;
        table = table.with_row(row.with_cell(table::Cell::new(actions)));
    }

    let mut pager = Pager::new()
        .with_base_path(path(catalog, ""))
        .with_extra_query("q", params.query.clone())
        .with_extra_query("status", params.status.as_str())
        .with_extra_query("sort", params.sort.as_str())
        .with_extra_query("dir", params.dir.as_str());
    for (column, value) in &params.filters {
        pager = pager.with_extra_query(filter_param(column), value.clone());
    }
    let pager = pager
        .with_current_page(page.page)
        .with_items_per_page(page.per_page)
        .with_total_items(page.total);

    let mut list = ListView::new().with_id(LIST_ID);
    if can_manage {
        list = list
            .with_action(
                Button::anchor(t!("btn-new"), path(catalog, "new"))
                    .with_style(button::Style::Solid(Intent::Primary)),
            )
            .with_action(
                Button::anchor(t!("btn-import"), path(catalog, "import"))
                    .with_style(button::Style::Outline(Intent::Neutral)),
            );
    }
    // La exportación lleva los registros que cumplen el filtro vigente.
    let mut export = cx.route(path(catalog, "export.csv"));
    export = with_state(catalog, export, params, false);
    list = list.with_action(
        Button::anchor(t!("btn-export"), export.to_string())
            .with_style(button::Style::Outline(Intent::Neutral)),
    );
    Ok(list
        .with_table(table)
        .with_pager(hx_pager::boost(pager, LIST_TARGET))
        .with_filter_id(FILTER_ID)
        .with_filter_param("sort", params.sort.as_str())
        .with_filter_param("dir", params.dir.as_str()))
}

// Botones de una fila: editar (o ver, sin permiso para gestionar), desactivar o reactivar y
// borrar. Los dos últimos se envían con HTMX y devuelven el listado actualizado, con su estado; en
// un catálogo que pide confirmar los cambios, son enlaces a la página que los confirma.
async fn row_actions(
    catalog: &Catalog,
    cx: &mut Context,
    record: &Record,
    name: String,
    state: &ListParams,
    can_manage: bool,
) -> Flex {
    let hidden = Lc::n(name.clone());
    let edit = cx.route(catalog.record_path(record.id()));
    let mut buttons = Flex::buttons();
    if !can_manage {
        return buttons.with_child(
            Button::anchor(t!("btn-view"), edit)
                .with_size(button::Size::Small)
                .with_hidden_label(hidden),
        );
    }
    buttons = buttons.with_child(
        Button::edit(edit)
            .with_size(button::Size::Small)
            .with_hidden_label(hidden.clone()),
    );
    let (status_action, status_label) = if record.is_active() {
        (RowAction::Deactivate, "btn-deactivate")
    } else {
        (RowAction::Reactivate, "btn-reactivate")
    };
    let status = Button::plain(t!(status_label))
        .with_style(button::Style::Outline(Intent::Neutral))
        .with_size(button::Size::Small)
        .with_hidden_label(hidden.clone());
    let delete = Button::delete()
        .with_size(button::Size::Small)
        .with_hidden_label(hidden);
    let route = |action: RowAction| cx.route(record_page(catalog, record.id(), action.as_str()));

    if catalog.confirmation().is_some() {
        return buttons
            .with_child(status.with_href(route(status_action)))
            .with_child(delete.with_href(route(RowAction::Delete)));
    }
    let post = |action| with_state(catalog, route(action), state, true).to_string();
    buttons = buttons.with_child(
        status
            .with_prop(PropsOp::set(hx::POST, post(status_action)))
            .with_prop(PropsOp::set(hx::TARGET, LIST_TARGET))
            .with_prop(PropsOp::set(hx::SWAP, hx::swap::OUTER_HTML)),
    );
    buttons.with_child(hx_confirm::confirm_delete(
        delete
            .with_prop(PropsOp::set(hx::POST, post(RowAction::Delete)))
            .with_prop(PropsOp::set(hx::TARGET, LIST_TARGET))
            .with_prop(PropsOp::set(hx::SWAP, hx::swap::OUTER_HTML_SCROLL_TOP)),
        t!("confirm-delete").with_arg("name", name),
    ))
}

// Respuesta del listado: sólo el listado si la petición llega de HTMX (filtro, orden, paginador o
// acciones de una fila), o la página completa, con el filtro y el diálogo de borrado.
async fn list_response(
    catalog: &'static Catalog,
    request: HttpRequest,
    params: &ListParams,
    messages: Vec<(MessageLevel, Lc)>,
) -> Result<Response, ErrorPage> {
    if request.is_htmx() {
        let mut cx = Context::admin(request.clone());
        for (level, text) in messages {
            cx.push_message(level, text);
        }
        let mut list = list_view(catalog, &mut cx, params)
            .await
            .map_err(|e| internal_error(&request, e))?;
        return Ok(HtmxResponse::new(list.render(&mut cx).await).into_response());
    }
    let mut page = Page::admin(request.clone()).with_title(catalog.title().clone());
    for (level, text) in messages {
        page.push_message(level, text);
    }
    let list = list_view(catalog, page.context_mut(), params)
        .await
        .map_err(|e| internal_error(&request, e))?;
    let mut page = page
        .with_child(
            filter(catalog, params, &Context::admin(request.clone()))
                .await
                .map_err(|e| internal_error(&request, e))?,
        )
        .with_child(list);
    // Si el catálogo pide confirmar los cambios, se borra desde otra página (ver `row_actions()`).
    if catalog.confirmation().is_none() {
        page = page.with_child(hx_confirm::dialog_delete());
    }
    Ok(page.render().await?.into_response())
}

/// GET {catálogo} - Listado del catálogo.
pub(crate) async fn list_get(
    catalog: &'static Catalog,
    request: HttpRequest,
    query: ListQuery,
) -> Result<Response, ErrorPage> {
    list_response(catalog, request, &query.params(catalog), Vec::new()).await
}

// Resultado de una acción sobre una fila: con HTMX, el listado con su estado y el mensaje; sin
// HTMX, vuelta al listado con el mensaje.
async fn row_action_response(
    catalog: &'static Catalog,
    request: HttpRequest,
    query: ListQuery,
    result: Result<(), CatalogError>,
    done: Lc,
) -> Result<Response, ErrorPage> {
    let messages = match &result {
        Ok(()) => vec![(MessageLevel::Info, done)],
        Err(CatalogError::Db(err)) => return Err(internal_error(&request, err)),
        Err(CatalogError::NotFound) if !request.is_htmx() => {
            return Err(ErrorPage::NotFound(request));
        }
        Err(err) => err
            .messages()
            .into_iter()
            .map(|m| (MessageLevel::Error, m))
            .collect(),
    };
    let params = query.params(catalog);
    if request.is_htmx() {
        return list_response(catalog, request, &params, messages).await;
    }
    let cx = Context::admin(request);
    let mut response = Redirect::see_other(list_route(catalog, &cx, &params, true)).into_response();
    for (level, text) in messages {
        response = response.with_message(&cx, level, text);
    }
    Ok(response)
}

// Mensaje tras aplicar una acción sobre un registro.
fn row_action_done(action: RowAction) -> Lc {
    t!(match action {
        RowAction::Deactivate => "done-deactivated",
        RowAction::Reactivate => "done-reactivated",
        RowAction::Delete => "done-deleted",
    })
}

/// POST {catálogo}/{id}/deactivate, {catálogo}/{id}/reactivate y {catálogo}/{id}/delete -
/// Desactiva, reactiva o borra el registro desde el listado.
pub(crate) async fn row_action_post(
    catalog: &'static Catalog,
    request: HttpRequest,
    action: RowAction,
    id: i32,
    query: ListQuery,
) -> Result<Response, ErrorPage> {
    require_permission(&request, catalog.manage_permission())?;
    let author = Author::Session(user_id(&request));
    let result = service::apply_row_action(catalog, action, id, None, &author).await;
    row_action_response(catalog, request, query, result, row_action_done(action)).await
}

// **< Formularios >********************************************************************************

// Registros que ofrecen los campos que se refieren a otros catálogos, por columna: el `id` de cada
// uno, su nombre y si está activo.
type Options = HashMap<&'static str, Vec<(i32, String, bool)>>;

// Valores que ofrecen los campos con sugerencias, por columna (ver `Field::with_suggestions()`).
type Suggestions = HashMap<&'static str, Vec<String>>;

// Campo del formulario para una columna propia. `kept` dice si el valor es el que el registro ya
// tiene guardado en un formulario que lo puede guardar.
fn field_control(
    field: &Field,
    value: &FieldValue,
    options: &Options,
    suggestions: &Suggestions,
    kept: bool,
) -> ChildOp {
    let name = field.column();
    let label = field.label().clone();
    let help = field.help().clone();
    let required = field.required();
    let max = |len: Option<usize>| len.and_then(|l| u16::try_from(l).ok());
    match field.kind() {
        FieldKind::Text if field.suggestions() => {
            let values = suggestions.get(name).map(Vec::as_slice).unwrap_or_default();
            let current = value.to_form();
            form::select::Autocomplete::new()
                .with_name(name)
                .with_label(label)
                .with_help(help)
                .with_maxlength(max(field.max_len()))
                .with_required(required)
                .with_list(values.iter().map(|v| (v.as_str(), Lc::n(v.clone()))))
                // El valor guardado, aunque no sea uno de los ofrecidos (tiene otra forma).
                .with_value(&current)
                .with_text(&current)
                .with_min_chars(0)
                .with_open_on_focus(true)
                .with_match(form::select::Match::WordPrefix)
                .with_free_text(true)
                .into()
        }
        FieldKind::Text => form::input::Field::text()
            .with_name(name)
            .with_value(value.to_form())
            .with_label(label)
            .with_help(help)
            .with_maxlength(max(field.max_len()))
            .with_required(required)
            .into(),
        FieldKind::TextArea => form::Textarea::new()
            .with_name(name)
            .with_value(value.to_form())
            .with_label(label)
            .with_help(help)
            .with_maxlength(max(field.max_len()))
            .with_required(required)
            .into(),
        FieldKind::Boolean => form::Checkbox::check()
            .with_name(name)
            .with_label(label)
            .with_help(help)
            .with_checked(value.as_bool())
            .into(),
        FieldKind::Decimal { .. } => form::input::Field::text()
            .with_name(name)
            .with_value(value.to_form())
            .with_label(label)
            .with_help(help)
            .with_inputmode(form::input::Mode::Decimal)
            .with_required(required)
            .into(),
        FieldKind::Integer { .. } => form::input::Field::text()
            .with_name(name)
            .with_value(value.to_form())
            .with_label(label)
            .with_help(help)
            .with_inputmode(form::input::Mode::Numeric)
            .with_required(required)
            .into(),
        FieldKind::Choice(choices) => form::select::Field::new()
            .with_name(name)
            .with_label(label)
            .with_help(help)
            .with_required(required)
            .with_item(("", Lc::n("-")))
            .with_list(choices.iter().map(|(value, label)| (*value, label.clone())))
            .with_value(value.to_form())
            .into(),
        FieldKind::Reference(_) => {
            let current = value.as_int().map(|id| id.to_string());
            let mut select = form::select::Field::new()
                .with_name(name)
                .with_label(label)
                .with_help(help)
                .with_required(required)
                .with_item(("", Lc::n("-")))
                .with_value(current.unwrap_or_default());
            for (id, text, active) in options.get(name).into_iter().flatten() {
                let text = if *active {
                    Lc::n(text.clone())
                } else {
                    // El único inactivo que se ofrece es el elegido (ver `reference_options()`), y
                    // sólo se puede guardar con él si el registro ya lo tenía.
                    if kept {
                        select.alter_warning(
                            t!("warning-reference-inactive").with_arg("name", text.clone()),
                        );
                    }
                    t!("option-inactive").with_arg("name", text.clone())
                };
                select = select.with_item((id.to_string(), text));
            }
            select.into()
        }
        FieldKind::Choices(choices) => {
            let mut group = form::Fieldset::new().with_legend(label).with_help(help);
            for (option, label) in choices {
                group = group.with_child(
                    form::Checkbox::check()
                        .with_name(service::choice_input(name, option))
                        .with_label(label.clone())
                        .with_checked(value.as_list().iter().any(|v| v == option)),
                );
            }
            group.into()
        }
        FieldKind::Date => form::date::Field::date()
            .with_name(name)
            .with_date(value.as_date())
            .with_label(label)
            .with_help(help)
            .with_required(required)
            .into(),
    }
}

// Los valores que ofrece cada campo con sugerencias, en el idioma de `cx`.
async fn suggestions(catalog: &Catalog, cx: &Context) -> Result<Suggestions, CatalogError> {
    let mut suggestions = Suggestions::new();
    for field in catalog.fields().iter().filter(|f| f.suggestions()) {
        let values = service::suggestions(catalog, field.column(), cx).await?;
        suggestions.insert(field.column(), values);
    }
    Ok(suggestions)
}

// Los registros que ofrece cada campo que se refiere a otro catálogo: los activos y, si el valor
// actual es uno inactivo, también ése (marcado como inactivo al pintarlo), para no perderlo al
// guardar. Los de los campos de un grupo los pone su componente.
async fn reference_options(
    catalog: &Catalog,
    input: &Input,
    cx: &Context,
) -> Result<Options, CatalogError> {
    let mut options = Options::new();
    for (index, field) in catalog.fields().iter().enumerate() {
        let FieldKind::Reference(target) = field.kind() else {
            continue;
        };
        if catalog.group_of(index).is_some() {
            continue;
        }
        let Some(target) = find_catalog(target) else {
            continue;
        };
        let current = input.values[index].as_int();
        let mut offered = labels(target, cx).await?;
        offered.retain(|(id, _, active)| *active || current == Some(*id));
        options.insert(field.column(), offered);
    }
    Ok(options)
}

enum FormMode<'a> {
    Create,
    // Con el registro como está guardado: el formulario puede traer otros valores.
    Edit {
        stored: &'a Record,
        row_version: i32,
    },
    View {
        id: i32,
    },
    // El registro en sólo lectura, para confirmar una acción sobre él.
    Confirm {
        id: i32,
        row_version: i32,
        action: RowAction,
    },
}

impl FormMode<'_> {
    // El cambio que guarda el formulario, si guarda alguno.
    fn action(&self) -> Option<audit::AuditAction> {
        match self {
            Self::Create => Some(audit::AuditAction::Create),
            Self::Edit { .. } => Some(audit::AuditAction::Update),
            Self::View { .. } => None,
            Self::Confirm { action, .. } => Some(action.audit_action()),
        }
    }
}

// Formulario de un registro con los valores `input`. `values` es todo lo enviado, para la
// confirmación del cambio, y `err`, el error con el que vuelve.
async fn form_page(
    catalog: &'static Catalog,
    request: HttpRequest,
    mode: FormMode<'_>,
    input: &Input,
    values: &Values,
    err: Option<CatalogError>,
) -> Result<Response, ErrorPage> {
    let mut page = Page::admin(request.clone());
    for error in err.iter().flat_map(CatalogError::messages) {
        page.push_message(MessageLevel::Error, error);
    }
    let options = reference_options(catalog, input, page.context())
        .await
        .map_err(|e| internal_error(&request, e))?;
    // Sólo donde se puede escribir: en sólo lectura, el campo muestra su valor.
    let suggestions = match mode {
        FormMode::Create | FormMode::Edit { .. } => suggestions(catalog, page.context())
            .await
            .map_err(|e| internal_error(&request, e))?,
        FormMode::View { .. } | FormMode::Confirm { .. } => Suggestions::new(),
    };

    let (title, action, readonly, editing) = match &mode {
        FormMode::Create => (t!("title-new"), path(catalog, "new"), false, false),
        FormMode::Edit { stored, .. } => (
            t!("title-edit"),
            catalog.record_path(stored.id()),
            false,
            true,
        ),
        FormMode::View { id } => (t!("title-view"), catalog.record_path(*id), true, true),
        FormMode::Confirm { id, action, .. } => (
            t!(match action {
                RowAction::Deactivate => "title-deactivate",
                RowAction::Reactivate => "title-reactivate",
                RowAction::Delete => "title-delete",
            }),
            record_page(catalog, *id, action.as_str()),
            true,
            true,
        ),
    };
    let title = title.with_lc("catalog", catalog.title().clone());

    let help = match &mode {
        FormMode::Confirm { action, .. } => t!(match action {
            RowAction::Deactivate => "help-deactivate",
            RowAction::Reactivate => "help-reactivate",
            RowAction::Delete => "help-delete",
        }),
        _ => catalog.form_help().clone(),
    };
    let mut fields = form::Fieldset::new()
        .with_help(help)
        .with_disabled(readonly);
    if catalog.has_code() {
        fields = fields.with_child(
            form::input::Field::text()
                .with_name(CODE)
                .with_value(&input.code)
                .with_label(t!("field-code"))
                .with_help(if editing {
                    t!("help-code-fixed")
                } else {
                    t!("help-code")
                })
                .with_maxlength(u16::try_from(catalog.code_max_len()).ok())
                .with_readonly(editing)
                .with_required(!editing),
        );
    }
    // Sin nombre en el idioma predeterminado (tras cambiarlo), «Nombre» puede quedar vacío, pero
    // entonces no el del idioma en que está guardado, que se marca como obligatorio.
    let stored = input
        .name_lang
        .as_deref()
        .and_then(|lang| Some((lang, input.translation(lang)?)));
    let name_help = match stored {
        Some((_, name)) => t!("help-name-missing").with_arg("name", name.to_owned()),
        None if catalog.name_help().is_none() => t!("help-name"),
        None => catalog.name_help().clone(),
    };
    fields = fields.with_child(
        form::input::Field::text()
            .with_name(NAME)
            .with_value(&input.name)
            .with_label(t!("field-name"))
            .with_help(name_help)
            .with_maxlength(NAME_MAX_LEN as u16)
            .with_required(stored.is_none()),
    );
    for (index, (field, value)) in catalog.fields().iter().zip(&input.values).enumerate() {
        match catalog.group_of(index) {
            Some((start, len, group)) if start == index => {
                let previous = match &mode {
                    FormMode::Edit { stored, .. } => Some(&stored.values()[start..start + len]),
                    _ => None,
                };
                let values = &input.values[start..start + len];
                fields = fields.with_child(group.control(values, previous));
            }
            Some(_) => {}
            None => {
                let kept = matches!(
                    &mode,
                    FormMode::Edit { stored, .. } if stored.values()[index] == *value
                );
                let control = field_control(field, value, &options, &suggestions, kept);
                fields = fields.with_child(control);
            }
        }
    }
    if catalog.has_display_order() {
        fields = fields.with_child(
            form::input::Field::text()
                .with_name(DISPLAY_ORDER)
                .with_value(input.display_order.to_string())
                .with_label(t!("field-display-order"))
                .with_help(t!("help-display-order"))
                .with_inputmode(form::input::Mode::Numeric),
        );
    }
    if catalog.translations() {
        let mut translations = form::Fieldset::new()
            .with_legend(t!("field-translations"))
            .with_help(match stored {
                Some((_, name)) => {
                    t!("help-translations-missing").with_arg("name", name.to_owned())
                }
                None => t!("help-translations"),
            });
        for (langid, label) in translation_languages() {
            let required = stored.is_some_and(|(lang, _)| lang == langid);
            translations = translations.with_child(
                form::input::Field::text()
                    .with_name(translation_input(&langid))
                    .with_value(input.translation(&langid).unwrap_or_default())
                    .with_label(label)
                    .with_maxlength(NAME_MAX_LEN as u16)
                    .with_required(required),
            );
        }
        fields = fields.with_child(translations);
    }

    let list = path(catalog, "");
    // El foco va al primer campo sólo en un alta que no vuelve con errores (el código o, sin él, el
    // nombre); al editar se suele cambiar un solo campo.
    let focus = matches!(mode, FormMode::Create) && err.is_none();
    let mut form = Form::new()
        .with_action(action)
        .with_autofocus(focus)
        .with_child(fields);
    if let FormMode::Edit { row_version, .. } | FormMode::Confirm { row_version, .. } = mode {
        form = form.with_child(form::Hidden::field("row_version", row_version.to_string()));
    }
    // El idioma de «Nombre» (ver `language_changed()`).
    if catalog.translations() && matches!(mode, FormMode::Create | FormMode::Edit { .. }) {
        form = form.with_child(form::Hidden::field(NAME_LANG, default_lang()));
    }
    let control = mode
        .action()
        .and_then(|action| confirmation_control(catalog, action, values, err.as_ref()));
    let mut buttons = Flex::buttons();
    if let Some(control) = control {
        // El control trae sus propios botones de envío.
        form = form.with_child(control);
        buttons = buttons.with_child(Button::cancel(list));
    } else if readonly {
        buttons = buttons.with_child(Button::back(list));
    } else {
        buttons = buttons.with_child(Button::save());
        if matches!(mode, FormMode::Create) {
            buttons = buttons.with_child(Button::save_and_new());
        }
        buttons = buttons.with_child(Button::cancel(list));
    }
    let consulted = match mode {
        FormMode::Edit { stored, .. } => Some(stored.id()),
        FormMode::View { id } => Some(id),
        FormMode::Create | FormMode::Confirm { .. } => None,
    };
    if let Some(id) = consulted
        && audit::history_source().is_some()
    {
        buttons = buttons.with_child(
            Button::anchor(t!("btn-history"), record_page(catalog, id, "history"))
                .with_style(button::Style::Outline(Intent::Neutral)),
        );
    }
    Ok(page
        .with_title(title)
        .with_child(form.with_child(buttons))
        .render()
        .await?
        .into_response())
}

// Respuesta tras guardar: vuelta al listado o, con «Guardar y nuevo», un formulario de alta vacío.
async fn saved(
    catalog: &Catalog,
    request: HttpRequest,
    author: Author,
    save_and_new: bool,
    done: &'static str,
) -> Response {
    let cx = Context::admin(request.clone());
    let target = if save_and_new {
        path(catalog, "new")
    } else {
        path(catalog, "")
    };
    let message = if save_and_new {
        button::SaveAndNew::notice()
    } else {
        t!(done)
    };
    author
        .respond(&request, cx.route(target))
        .await
        .with_message(&cx, MessageLevel::Info, message)
}

/// GET {catálogo}/new - Formulario de alta.
pub(crate) async fn new_get(
    catalog: &'static Catalog,
    request: HttpRequest,
) -> Result<Response, ErrorPage> {
    require_permission(&request, catalog.manage_permission())?;
    form_page(
        catalog,
        request,
        FormMode::Create,
        &Input::empty(catalog),
        &Values::new(),
        None,
    )
    .await
}

/// POST {catálogo}/new - Da de alta un registro.
pub(crate) async fn new_post(
    catalog: &'static Catalog,
    request: HttpRequest,
    form: Values,
) -> Result<Response, ErrorPage> {
    require_permission(&request, catalog.manage_permission())?;
    if language_changed(catalog, &form) {
        let err = Some(CatalogError::LanguageChanged);
        let input = Input::empty(catalog);
        return form_page(catalog, request, FormMode::Create, &input, &form, err).await;
    }
    let (input, errors) = Input::parse(catalog, &form, None, &Context::admin(request.clone()));
    match create(catalog, &request, &form, &input, errors).await {
        Ok(author) => {
            let save_and_new = form.contains_key("save_and_new");
            Ok(saved(catalog, request, author, save_and_new, "done-created").await)
        }
        Err(CatalogError::Db(err)) => Err(internal_error(&request, err)),
        Err(err) => {
            let mode = FormMode::Create;
            form_page(catalog, request, mode, &input, &form, Some(err)).await
        }
    }
}

// Da de alta el registro, con los errores de leer sus valores en `errors`, y devuelve quién lo
// hace.
async fn create(
    catalog: &'static Catalog,
    request: &HttpRequest,
    form: &Values,
    input: &Input,
    errors: Vec<Lc>,
) -> Result<Author, CatalogError> {
    if !errors.is_empty() {
        return Err(CatalogError::Invalid(errors));
    }
    if catalog.confirmation().is_some() {
        service::check(catalog, input, None).await?;
    }
    let author = author(catalog, request, audit::AuditAction::Create, form).await?;
    service::create(catalog, input, &author).await?;
    Ok(author)
}

/// GET {catálogo}/{id}/edit - Formulario de edición, o de consulta sin permiso para gestionar.
pub(crate) async fn edit_get(
    catalog: &'static Catalog,
    request: HttpRequest,
    id: i32,
) -> Result<Response, ErrorPage> {
    let record = match service::find(catalog, id).await {
        Ok(record) => record,
        Err(CatalogError::NotFound) => return Err(ErrorPage::NotFound(request)),
        Err(err) => return Err(internal_error(&request, err)),
    };
    let mode = if has_permission(&request, catalog.manage_permission()) {
        FormMode::Edit {
            stored: &record,
            row_version: record.row_version(),
        }
    } else {
        FormMode::View { id }
    };
    let input = Input::from_record(&record);
    form_page(catalog, request, mode, &input, &Values::new(), None).await
}

/// POST {catálogo}/{id}/edit - Modifica un registro.
pub(crate) async fn edit_post(
    catalog: &'static Catalog,
    request: HttpRequest,
    id: i32,
    form: Values,
) -> Result<Response, ErrorPage> {
    require_permission(&request, catalog.manage_permission())?;
    let row_version = row_version(&form);
    let current = match service::find(catalog, id).await {
        Ok(record) => record,
        Err(CatalogError::NotFound) => return Err(ErrorPage::NotFound(request)),
        Err(err) => return Err(internal_error(&request, err)),
    };
    // Como con otra versión, se muestra el registro como está.
    if language_changed(catalog, &form) {
        let mode = FormMode::Edit {
            stored: &current,
            row_version: current.row_version(),
        };
        let input = Input::from_record(&current);
        let err = Some(CatalogError::LanguageChanged);
        return form_page(catalog, request, mode, &input, &form, err).await;
    }
    let cx = Context::admin(request.clone());
    let (input, errors) = Input::parse(catalog, &form, Some(&current), &cx);
    match update(catalog, &request, id, row_version, &form, &input, errors).await {
        Ok(author) => Ok(saved(catalog, request, author, false, "done-updated").await),
        Err(CatalogError::NotFound) => Err(ErrorPage::NotFound(request)),
        Err(CatalogError::Db(err)) => Err(internal_error(&request, err)),
        // Con otra versión, se muestra la vigente: lo que se había escrito se perdería sin
        // remedio si se guardara encima.
        Err(CatalogError::Conflict) => {
            let record = match service::find(catalog, id).await {
                Ok(record) => record,
                Err(CatalogError::NotFound) => return Err(ErrorPage::NotFound(request)),
                Err(err) => return Err(internal_error(&request, err)),
            };
            let mode = FormMode::Edit {
                stored: &record,
                row_version: record.row_version(),
            };
            let input = Input::from_record(&record);
            let err = Some(CatalogError::Conflict);
            form_page(catalog, request, mode, &input, &form, err).await
        }
        Err(err) => {
            let mode = FormMode::Edit {
                stored: &current,
                row_version,
            };
            form_page(catalog, request, mode, &input, &form, Some(err)).await
        }
    }
}

// Si el formulario se pintó con otro idioma predeterminado (cambiado al reiniciar), su «Nombre»
// está en aquél: leído con la forma del actual, ese texto se guardaría como el de éste, lo que
// trajera en la casilla de éste se perdería y, si el anterior sigue en la aplicación, se quedaría
// sin texto. Sin el campo (un envío que no sale del formulario), se lee con la forma del actual.
fn language_changed(catalog: &Catalog, form: &Values) -> bool {
    catalog.translations()
        && form
            .get(NAME_LANG)
            .is_some_and(|lang| *lang != default_lang())
}

// Versión del registro que se mostró en el formulario, o 0, que no es la de ninguno, si no llega.
fn row_version(form: &Values) -> i32 {
    form.get("row_version")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

// Modifica el registro `id`, como `create()` da uno de alta.
async fn update(
    catalog: &'static Catalog,
    request: &HttpRequest,
    id: i32,
    row_version: i32,
    form: &Values,
    input: &Input,
    errors: Vec<Lc>,
) -> Result<Author, CatalogError> {
    if !errors.is_empty() {
        return Err(CatalogError::Invalid(errors));
    }
    if catalog.confirmation().is_some() {
        service::check(catalog, input, Some((id, row_version))).await?;
    }
    let author = author(catalog, request, audit::AuditAction::Update, form).await?;
    service::update(catalog, id, row_version, input, &author).await?;
    Ok(author)
}

// **< Acciones confirmadas sobre un registro >*****************************************************

// Vuelta al listado, que recupera su estado, con los motivos por los que no se ha hecho nada.
fn back_to_list(catalog: &Catalog, request: HttpRequest, err: &CatalogError) -> Response {
    let cx = Context::admin(request);
    let mut response = Redirect::see_other(cx.route(path(catalog, ""))).into_response();
    for message in err.messages() {
        response = response.with_message(&cx, MessageLevel::Error, message);
    }
    response
}

// Página que confirma una acción sobre el registro `id`, tal como está ahora. Si no se puede hacer,
// no pide confirmarla: vuelve al listado con los motivos.
async fn confirm_page(
    catalog: &'static Catalog,
    request: HttpRequest,
    action: RowAction,
    id: i32,
    values: &Values,
    err: Option<CatalogError>,
) -> Result<Response, ErrorPage> {
    let record = match service::check_row_action(catalog, action, id, None).await {
        Ok(record) => record,
        Err(CatalogError::NotFound) => return Err(ErrorPage::NotFound(request)),
        Err(CatalogError::Db(err)) => return Err(internal_error(&request, err)),
        Err(err) => return Ok(back_to_list(catalog, request, &err)),
    };
    let mode = FormMode::Confirm {
        id,
        row_version: record.row_version(),
        action,
    };
    let input = Input::from_record(&record);
    form_page(catalog, request, mode, &input, values, err).await
}

/// GET {catálogo}/{id}/deactivate, {catálogo}/{id}/reactivate y {catálogo}/{id}/delete - En un
/// catálogo que pide confirmar los cambios, el registro en sólo lectura con el control de la
/// confirmación.
pub(crate) async fn confirm_get(
    catalog: &'static Catalog,
    request: HttpRequest,
    action: RowAction,
    id: i32,
) -> Result<Response, ErrorPage> {
    require_permission(&request, catalog.manage_permission())?;
    confirm_page(catalog, request, action, id, &Values::new(), None).await
}

/// POST {catálogo}/{id}/deactivate, {catálogo}/{id}/reactivate y {catálogo}/{id}/delete - En un
/// catálogo que pide confirmar los cambios, hace el que confirma la página anterior.
pub(crate) async fn confirm_post(
    catalog: &'static Catalog,
    request: HttpRequest,
    action: RowAction,
    id: i32,
    form: Values,
) -> Result<Response, ErrorPage> {
    require_permission(&request, catalog.manage_permission())?;
    match apply_confirmed(catalog, &request, action, id, &form).await {
        Ok(author) => {
            let cx = Context::admin(request.clone());
            Ok(author
                .respond(&request, cx.route(path(catalog, "")))
                .await
                .with_message(&cx, MessageLevel::Info, row_action_done(action)))
        }
        Err(CatalogError::NotFound) => Err(ErrorPage::NotFound(request)),
        Err(CatalogError::Db(err)) => Err(internal_error(&request, err)),
        // Con otra versión, se muestra la vigente, para confirmar la acción sobre lo que se ve.
        Err(CatalogError::Conflict) => {
            let err = CatalogError::Invalid(vec![t!("error-conflict-review")]);
            confirm_page(catalog, request, action, id, &form, Some(err)).await
        }
        Err(err @ (CatalogError::NotConfirmed(_) | CatalogError::LockConflict)) => {
            confirm_page(catalog, request, action, id, &form, Some(err)).await
        }
        Err(err) => Ok(back_to_list(catalog, request, &err)),
    }
}

// Aplica la acción sobre el registro `id` si se confirma, y devuelve quién la hace.
async fn apply_confirmed(
    catalog: &'static Catalog,
    request: &HttpRequest,
    action: RowAction,
    id: i32,
    form: &Values,
) -> Result<Author, CatalogError> {
    let row_version = Some(row_version(form));
    service::check_row_action(catalog, action, id, row_version).await?;
    let author = author(catalog, request, action.audit_action(), form).await?;
    service::apply_row_action(catalog, action, id, row_version, &author).await?;
    Ok(author)
}

// **< Historial >**********************************************************************************

// El `id` que guarda un valor del historial, si es un número.
fn history_id(value: &Json) -> Option<i32> {
    value.as_i64().and_then(|id| i32::try_from(id).ok())
}

// Valor de una columna en el historial que depende de su tipo (opciones, fechas y referencias, con
// los nombres `names`), en el idioma de quien lo consulta; `None` para mostrarlo como el de
// cualquier otra columna.
fn history_value(
    catalog: &Catalog,
    column: &str,
    value: &Json,
    names: &Names,
    cx: &Context,
) -> Option<Lc> {
    let field = catalog.field(column)?;
    match (field.kind(), value) {
        (_, Json::Number(_)) => name_of(names, field, history_id(value)?),
        (FieldKind::Choices(options), Json::Array(items)) => {
            let items: Vec<&str> = items.iter().filter_map(Json::as_str).collect();
            Some(Lc::n(choice_labels(options, &items, cx)))
        }
        (FieldKind::Choice(options), Json::String(s)) => options
            .iter()
            .find(|(v, _)| v == s)
            .map(|(_, label)| label.clone()),
        (FieldKind::Date, Json::String(s)) => s
            .parse::<NaiveDate>()
            .ok()
            .map(|d| Lc::n(cx.format_date(d, DateFormat::Medium))),
        _ => None,
    }
}

/// GET {catálogo}/{id}/history - Historial de cambios del registro.
pub(crate) async fn history_get(
    catalog: &'static Catalog,
    request: HttpRequest,
    id: i32,
) -> Result<Response, ErrorPage> {
    // Sin fuente del historial declarada, no hay historial que mostrar.
    let Some(source) = audit::history_source() else {
        return Err(ErrorPage::NotFound(request));
    };
    let record = match service::find(catalog, id).await {
        Ok(record) => record,
        Err(CatalogError::NotFound) => return Err(ErrorPage::NotFound(request)),
        Err(err) => return Err(internal_error(&request, err)),
    };
    let entries = source
        .history(catalog.table(), &id.to_string())
        .await
        .map_err(|e| internal_error(&request, e))?;
    let ids = |field: &Field| {
        service::distinct(
            entries
                .iter()
                .flat_map(|entry| entry.fields())
                .filter(|change| change.column() == field.column())
                .flat_map(|change| [change.before(), change.after()])
                .filter_map(history_id),
        )
    };
    let page = Page::admin(request.clone());
    let names = reference_names(catalog.fields().iter(), ids, page.context())
        .await
        .map_err(|e| internal_error(&request, e))?;

    let table = audit::HistoryTable::new()
        .with_entries(entries)
        .with_column_label(move |column| column_label(catalog, column))
        .with_value(move |column, value, cx| history_value(catalog, column, value, &names, cx));
    let back = catalog.record_path(id);
    let qualifiers = match qualifier_names(catalog, page.context()).await {
        Ok(qualifiers) => qualifiers,
        Err(err) => {
            trace::error!("Catalog page failed: {err}");
            HashMap::new()
        }
    };
    let title = t!("title-history").with_arg(
        "record",
        record_label(catalog, &record, &qualifiers, page.context()),
    );
    Ok(page
        .with_title(title)
        .with_child(table)
        .with_child(Button::back(back))
        .render()
        .await?
        .into_response())
}

// **< CSV >****************************************************************************************

/// GET {catálogo}/export.csv - En CSV, los registros que pasan el filtro del listado, en su orden.
pub(crate) async fn export_get(
    catalog: &'static Catalog,
    request: HttpRequest,
    query: ListQuery,
) -> Result<Response, ErrorPage> {
    let rows = service::export(catalog, &query.params(catalog))
        .await
        .map_err(|e| internal_error(&request, e))?;
    let separator = config::SETTINGS.csv_separator.as_char();
    // El nombre lleva la fecha y la hora de quien exporta (`colors-2026-11-28_13-05-42.csv`), para
    // distinguir dos exportaciones del mismo día y ordenarlas al listarlas.
    let now = Utc::now().with_timezone(&Context::admin(request.clone()).timezone());
    let disposition = format!(
        "attachment; filename=\"{}-{}.csv\"",
        catalog.name(),
        now.format("%Y-%m-%d_%H-%M-%S")
    );
    Ok((
        web::http::StatusCode::OK,
        [
            (
                web::http::header::CONTENT_TYPE,
                "text/csv; charset=utf-8".to_owned(),
            ),
            (web::http::header::CONTENT_DISPOSITION, disposition),
        ],
        crate::csv::encode(&rows, separator),
    )
        .into_response())
}

// Formulario para subir el CSV, con las columnas que admite.
async fn import_page(
    catalog: &'static Catalog,
    request: HttpRequest,
    errors: Vec<Lc>,
) -> Result<Response, ErrorPage> {
    let mut page = Page::admin(request);
    for error in errors {
        page.push_message(MessageLevel::Error, error);
    }
    let columns = service::csv_header(catalog).join(", ");
    // Las columnas que identifican cada registro y las obligatorias, como las exige la importación.
    let keys = catalog.key_columns();
    let mut required = keys.to_vec();
    if !required.contains(&NAME) {
        required.push(NAME);
    }
    let labels = |columns: &[&str]| {
        columns
            .iter()
            .map(|c| {
                column_label(catalog, c)
                    .lookup(page.context())
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let help = t!("help-import-file")
        .with_arg("columns", columns)
        .with_arg("required", labels(&required))
        .with_arg("keys", labels(keys))
        .with_lc("limits", import_limits());
    let form = Form::new()
        .with_action(path(catalog, "import"))
        .with_enctype(form::Enctype::Multipart)
        .with_child(
            form::File::new()
                .with_name("file")
                .with_label(t!("field-import-file"))
                .with_help(help)
                .with_accept(".csv,text/csv")
                .with_required(true),
        )
        .with_child(
            Flex::buttons()
                .with_child(
                    Button::submit(t!("btn-preview"))
                        .with_style(button::Style::Solid(Intent::Primary)),
                )
                .with_child(Button::cancel(path(catalog, ""))),
        );
    Ok(page
        .with_title(t!("title-import").with_lc("catalog", catalog.title().clone()))
        .with_child(form)
        .render()
        .await?
        .into_response())
}

/// GET {catálogo}/import - Formulario de importación.
pub(crate) async fn import_get(
    catalog: &'static Catalog,
    request: HttpRequest,
) -> Result<Response, ErrorPage> {
    require_permission(&request, catalog.manage_permission())?;
    import_page(catalog, request, Vec::new()).await
}

// El tamaño que admite como mucho un CSV importado, con `[catalog] import_max_size`.
fn max_import_size() -> Option<usize> {
    import::max_size(config::SETTINGS.import_max_size)
}

// Los límites de un CSV importado: sus filas y el tamaño que admite (ver `max_import_size()`).
fn import_limits() -> Lc {
    let rows = u32::try_from(config::SETTINGS.import_max_rows).unwrap_or(u32::MAX);
    match max_import_size() {
        Some(size) => t!("help-import-limits")
            .with_number("rows", rows)
            .with_arg("size", util::format_size(size as u64)),
        None => t!("help-import-limits-rows").with_number("rows", rows),
    }
}

// El CSV de un envío `multipart` (el archivo subido o el campo de la confirmación), como texto.
enum CsvField {
    Text(String),
    // Vacío o ausente.
    Empty,
    NotUtf8,
}

// Lo que admiten, entre todos, los nombres y los valores que se envían con el CSV (los de la
// confirmación del cambio), en bytes.
const MAX_VALUES_SIZE: usize = 64 * 1024;

// Lee de un envío `multipart` el CSV del campo `name` y los valores de los demás campos (ver
// `import::read()`).
async fn read_csv(
    multipart: web::Multipart,
    name: &str,
) -> Result<(CsvField, Values), import::ReadError> {
    let mut values = Values::new();
    let bytes = import::read(
        multipart,
        name,
        max_import_size(),
        MAX_VALUES_SIZE,
        &mut values,
    )
    .await?;
    let csv = match String::from_utf8(bytes) {
        Ok(text) if text.trim().is_empty() => CsvField::Empty,
        Ok(text) => CsvField::Text(text),
        Err(_) => CsvField::NotUtf8,
    };
    Ok((csv, values))
}

// El texto del CSV con los demás valores enviados o, si no se puede importar, el formulario de
// importación con el motivo.
async fn csv_or_page(
    catalog: &'static Catalog,
    request: &HttpRequest,
    read: Result<(CsvField, Values), import::ReadError>,
) -> Result<Result<(String, Values), Response>, ErrorPage> {
    let error = match read {
        Ok((CsvField::Text(text), values)) => return Ok(Ok((text, values))),
        Ok((CsvField::Empty, _)) => t!("import-error-empty"),
        Ok((CsvField::NotUtf8, _)) => t!("import-error-encoding"),
        Err(import::ReadError::TooLarge) => {
            let max = max_import_size().unwrap_or_default();
            t!("import-error-too-large").with_arg("max", util::format_size(max as u64))
        }
        Err(import::ReadError::Invalid) => return Err(ErrorPage::BadRequest(request.clone())),
    };
    Ok(Err(
        import_page(catalog, request.clone(), vec![error]).await?
    ))
}

/// POST {catálogo}/import - Previsualiza lo que haría el CSV subido, sin escribir nada.
pub(crate) async fn import_post(
    catalog: &'static Catalog,
    request: HttpRequest,
    multipart: web::Multipart,
) -> Result<Response, ErrorPage> {
    require_permission(&request, catalog.manage_permission())?;
    let read = read_csv(multipart, "file").await;
    let text = match csv_or_page(catalog, &request, read).await? {
        Ok((text, _)) => text,
        Err(page) => return Ok(page),
    };
    let cx = Context::admin(request.clone());
    let plan = service::plan_import(catalog, &text, &cx)
        .await
        .map_err(|e| internal_error(&request, e))?;
    if !plan.errors.is_empty() {
        return import_page(catalog, request, plan.errors).await;
    }
    preview_page(catalog, request, &plan, text, &Values::new(), None).await
}

// Lo que haría cada fila del CSV. Si todas son válidas y alguna cambia algo, el formulario para
// confirmarlo, con el propio CSV en un campo oculto: la importación no guarda nada en el servidor
// entre la previsualización y la confirmación. En un catálogo que pide confirmar los cambios, lleva
// además la huella de lo que se muestra y el control de la confirmación, con lo que se hubiera
// enviado (`values`) y el error con el que vuelve (`err`).
async fn preview_page(
    catalog: &'static Catalog,
    request: HttpRequest,
    plan: &service::ImportPlan,
    text: String,
    values: &Values,
    err: Option<CatalogError>,
) -> Result<Response, ErrorPage> {
    use service::RowOutcome;

    let mut page = Page::admin(request);
    for error in err.iter().flat_map(CatalogError::messages) {
        page.push_message(MessageLevel::Error, error);
    }
    let created = plan.count(|o| matches!(o, RowOutcome::Create));
    let updated = plan.count(|o| matches!(o, RowOutcome::Update(_)));
    let unchanged = plan.count(|o| matches!(o, RowOutcome::Unchanged));
    let invalid = plan.count(|o| matches!(o, RowOutcome::Invalid(_)));
    let summary = t!("import-summary")
        .with_number("created", created as u32)
        .with_number("updated", updated as u32)
        .with_number("unchanged", unchanged as u32)
        .with_number("invalid", invalid as u32);
    page.push_message(
        if invalid > 0 {
            MessageLevel::Error
        } else {
            MessageLevel::Info
        },
        summary,
    );

    let mut table = Table::new()
        .with_prop(PropsOp::add_classes("catalog-import"))
        .with_column(t!("col-line"))
        .with_column(t!("col-record"))
        .with_column(t!("col-result"));
    for row in &plan.rows {
        let result: Vec<Lc> = match &row.outcome {
            RowOutcome::Create => vec![t!("import-create")],
            RowOutcome::Unchanged => vec![t!("import-unchanged")],
            RowOutcome::Update(columns) => vec![
                t!("import-update").with_arg(
                    "columns",
                    columns
                        .iter()
                        .map(|c| {
                            column_label(catalog, c)
                                .lookup(page.context())
                                .unwrap_or_else(|| c.clone())
                        })
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
            ],
            RowOutcome::Invalid(errors) => errors.clone(),
        };
        let cell = Html::with(move |cx| {
            html! {
                @for line in &result {
                    div { (line.markup(cx)) }
                }
            }
        });
        table = table.with_row(
            table::Row::new()
                .with_cell(row.line.to_string())
                .with_cell(row.code.clone())
                .with_cell(table::Cell::new(cell)),
        );
    }

    let importable = plan.is_importable();
    let action = audit::AuditAction::Import;
    let control = confirmation_control(catalog, action, values, err.as_ref());
    let mut buttons = Flex::buttons();
    if importable && control.is_none() {
        buttons = buttons.with_child(
            Button::submit(t!("btn-import")).with_style(button::Style::Solid(Intent::Primary)),
        );
    }
    buttons = buttons
        .with_child(Button::anchor(
            t!("btn-other-file"),
            path(catalog, "import"),
        ))
        .with_child(Button::cancel(path(catalog, "")));
    let page = page
        .with_title(t!("title-import").with_lc("catalog", catalog.title().clone()))
        .with_child(table);
    let mut page = if importable {
        let mut form = Form::new()
            .with_action(path(catalog, "import/confirm"))
            .with_enctype(form::Enctype::Multipart)
            .with_child(form::Hidden::field("csv", text));
        if let Some(control) = control {
            form = form
                .with_child(form::Hidden::field(PLAN, plan.fingerprint()))
                .with_child(control);
        }
        page.with_child(form.with_child(buttons))
    } else {
        page.with_child(buttons)
    };
    Ok(page.render().await?.into_response())
}

// Campo oculto con la huella de la importación que se muestra en la vista previa.
const PLAN: &str = "import_plan";

/// POST {catálogo}/import/confirm - Importa el CSV previsualizado, todo o nada.
pub(crate) async fn import_confirm_post(
    catalog: &'static Catalog,
    request: HttpRequest,
    multipart: web::Multipart,
) -> Result<Response, ErrorPage> {
    require_permission(&request, catalog.manage_permission())?;
    let confirmed = catalog.confirmation().is_some();
    let read = read_csv(multipart, "csv").await;
    let (text, values) = match csv_or_page(catalog, &request, read).await? {
        Ok(read) => read,
        Err(page) => return Ok(page),
    };
    let cx = Context::admin(request.clone());
    let plan = service::plan_import(catalog, &text, &cx)
        .await
        .map_err(|e| internal_error(&request, e))?;
    if !plan.errors.is_empty() {
        return import_page(catalog, request, plan.errors).await;
    }
    // Si alguna fila ha dejado de ser válida, o si lo que se confirma ya no es lo que mostraba la
    // vista previa, se vuelve a mostrar con lo que se haría ahora.
    let changed = || Some(CatalogError::Invalid(vec![t!("import-error-changed")]));
    if !plan.is_valid() || (confirmed && values.get(PLAN) != Some(&plan.fingerprint())) {
        return preview_page(catalog, request, &plan, text, &values, changed()).await;
    }
    match apply_import(catalog, &request, &plan, &values).await {
        Ok((author, created, updated)) => Ok(author
            .respond(&request, cx.route(path(catalog, "")))
            .await
            .with_message(
                &cx,
                MessageLevel::Info,
                t!("done-imported")
                    .with_number("created", created as u32)
                    .with_number("updated", updated as u32),
            )),
        Err(CatalogError::Db(err)) => Err(internal_error(&request, err)),
        Err(err @ (CatalogError::NotConfirmed(_) | CatalogError::LockConflict)) => {
            preview_page(catalog, request, &plan, text, &values, Some(err)).await
        }
        // Un registro ha cambiado o se ha borrado después de preparar la importación.
        Err(CatalogError::Conflict | CatalogError::NotFound) => {
            let plan = service::plan_import(catalog, &text, &cx)
                .await
                .map_err(|e| internal_error(&request, e))?;
            preview_page(catalog, request, &plan, text, &values, changed()).await
        }
        Err(err) => import_page(catalog, request, err.messages()).await,
    }
}

// Importa `plan` si se confirma. Devuelve quién lo hace, las altas y las modificaciones.
async fn apply_import(
    catalog: &'static Catalog,
    request: &HttpRequest,
    plan: &service::ImportPlan,
    values: &Values,
) -> Result<(Author, usize, usize), CatalogError> {
    let author = author(catalog, request, audit::AuditAction::Import, values).await?;
    let (created, updated) = service::import(catalog, plan, &author).await?;
    Ok((author, created, updated))
}
