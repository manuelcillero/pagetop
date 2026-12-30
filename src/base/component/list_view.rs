use crate::prelude::*;

use serde::Deserialize;

use std::sync::LazyLock;

// *Cookie* con la densidad elegida en el selector de los listados, la misma para todos.
static DENSITY_COOKIE: LazyLock<String> = LazyLock::new(|| web::cookie_name("table_density"));

// Ruta a la que el selector avisa de la densidad elegida. Sólo se monta si alguna extensión
// registra `TableDensityChanged` (ver `extension::all::configure_routes()`).
pub(crate) const DENSITY_PATH: &str = "/pagetop/table-density";

#[derive(Deserialize)]
pub(crate) struct DensityForm {
    density: String,
}

// Atiende el aviso del selector de densidad: despacha `TableDensityChanged` con la elegida.
pub(crate) async fn density_changed(
    request: HttpRequest,
    web::Form(form): web::Form<DensityForm>,
) -> web::http::StatusCode {
    match table::Density::parse(&form.density) {
        Some(density) => {
            action::list::TableDensityChanged::dispatch(&request, density);
            web::http::StatusCode::NO_CONTENT
        }
        None => web::http::StatusCode::BAD_REQUEST,
    }
}

/// Componente para presentar un **listado**: botones de acción, mensajes, tabla y paginador.
///
/// Reúne las piezas de cualquier pantalla de listado y las pinta siempre en el mismo orden, sea
/// cual sea el orden en que se añadan:
///
/// ```html
/// <div class="list-view" id="..." data-summary="...">
///   <input type="hidden" form="..." ...>       <!-- estado que conserva el filtro, si lo hay -->
///   <div class="list-view-actions">            <!-- si hay botones o selector -->
///     ...                                      <!-- botones, si los hay -->
///     <div class="list-view-density">...</div> <!-- selector de densidad, si hay filas -->
///   </div>
///   ...                                        <!-- mensajes del contexto, si los hay -->
///   <table class="table">...</table>
///   <nav class="pager">...</nav>               <!-- si hay más de una página -->
/// </div>
/// ```
///
/// Los mensajes son los que haya en el contexto al renderizar el listado (ver [`Messages`]), así
/// que un error o un aviso empujado antes, por ejemplo al rechazar un borrado, aparece junto a la
/// tabla también cuando se actualiza sólo el listado.
///
/// El listado lleva además un resumen del número de resultados (atributo `data-summary`, p. ej.
/// «23 resultados»): el total del paginador o, sin él, las filas de la tabla. Si JavaScript está
/// activo, cuando el listado se actualiza sin recargar la página, al filtrar, ordenar o cambiar de
/// página, el resumen se anuncia a los lectores de pantalla.
///
/// No sabe nada de HTMX. Para actualizar el listado sin recargar la página, se le da un
/// identificador con [`with_id()`](Self::with_id) y se apuntan a él los enlaces de la tabla y del
/// paginador. Los filtros y la búsqueda van **fuera** del listado, en la propia página: si se
/// reemplazaran con él, el campo de búsqueda perdería el foco en cada pulsación.
///
/// # Conservar el orden al filtrar
///
/// Un filtro ([`ListFilter`]) es un formulario `GET` que sólo envía sus campos, así que al
/// aplicarlo se perdería el orden elegido en las cabeceras de la tabla. Para conservarlo, se da un
/// identificador al filtro y se indica aquí con [`with_filter_id()`](Self::with_filter_id), junto
/// con los parámetros que debe enviar además de sus campos
/// ([`with_filter_param()`](Self::with_filter_param)), normalmente el campo y la dirección del
/// orden. El listado los pinta como campos ocultos asociados al formulario del filtro (atributo
/// `form`): el navegador los envía con él aunque estén fuera, y como se vuelven a pintar con el
/// listado, al ordenar sin recargar la página, siempre llevan el orden vigente. La página no se
/// conserva: al filtrar se vuelve a la primera.
///
/// # Densidad de la tabla
///
/// Sobre la tabla, a la derecha de los botones de acción, el listado ofrece elegir su densidad
/// ([`table::Density`]): normal, cómoda o compacta. Al elegir una, el script del componente la
/// aplica sin recargar la página y la recuerda en una *cookie* de sesión
/// (`<prefijo>_table_density`, ver [*Cookies*](crate::web#cookies)), la misma para todos los
/// listados de la aplicación. Así, las páginas siguientes y lo que se actualiza con HTMX ya se
/// pintan con ella. Sin JavaScript no se muestra, y la tabla conserva la que le dio quien construyó
/// el listado ([`Table::with_density()`]). Tampoco se muestra si la tabla no tiene filas.
///
/// La *cookie* lleva el identificador del usuario que la eligió, como el estado de los listados
/// (ver [`remember_query()`](crate::web::remember_query)): para otro usuario se ignora. Si el
/// usuario no ha elegido ninguna en la sesión del navegador, el listado aplica la de su cuenta
/// ([`CurrentUser::table_density()`](crate::auth::CurrentUser::table_density)), si una extensión
/// se la da. Para guardarla en la cuenta al elegirla, una extensión registra
/// [`action::list::TableDensityChanged`](crate::base::action::list::TableDensityChanged).
///
/// El selector se quita con [`with_density_selector(false)`](Self::with_density_selector): la tabla
/// se pinta entonces siempre con su propia densidad.
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
///
/// let list = ListView::new()
///     .with_id("item-list")
///     .with_action(
///         Button::anchor(Lc::n("New item"), "/items/new")
///             .with_style(button::Style::Solid(Intent::Primary)),
///     )
///     .with_table(
///         Table::new()
///             .with_column(Lc::n("Name"))
///             .with_empty(Lc::n("There are no items.")),
///     )
///     .with_pager(
///         Pager::new()
///             .with_base_path("/items")
///             .with_current_page(1)
///             .with_items_per_page(20)
///             .with_total_items(97),
///     )
///     // El filtro (`ListFilter::new().with_id("item-filter")...`) conserva el orden.
///     .with_filter_id("item-filter")
///     .with_filter_param("sort", "name")
///     .with_filter_param("dir", "asc");
/// ```
///
/// [`ListFilter`]: crate::base::component::ListFilter
#[derive(AutoDefault, Clone, Debug, Getters)]
pub struct ListView {
    /// Devuelve identificador, clases CSS, atributos HTML y valores extra del componente.
    props: Props,
    /// Devuelve los botones de acción del listado.
    actions: Children,
    /// Devuelve la tabla del listado.
    table: Embed<Table>,
    /// Devuelve el paginador del listado.
    pager: Embed<Pager>,
    /// Devuelve el identificador del formulario del filtro que conserva los parámetros de
    /// [`filter_params()`](Self::filter_params).
    filter_id: AttrValue,
    /// Devuelve los parámetros que el filtro envía además de sus campos, en el orden en que se
    /// añadieron.
    filter_params: Vec<(String, String)>,
    /// Devuelve si el listado ofrece elegir la densidad de su tabla.
    #[default(true)]
    #[getters(copy)]
    density_selector: bool,
}

#[async_trait]
impl Component for ListView {
    fn new() -> Self {
        Self::default()
    }

    fn id(&self) -> Option<String> {
        self.props.get_id()
    }

    fn setup(&mut self, cx: &mut Context) {
        self.alter_prop(PropsOp::prepend_classes("list-view"));
        if self.density_selector
            && let Some(density) = Self::chosen_density(cx)
            && let Some(table) = self.table.get_mut()
        {
            table.alter_density(density);
        }
    }

    async fn prepare(&self, cx: &mut Context) -> Result<Markup, ComponentError> {
        // Un script del componente anuncia el resumen cuando el listado se actualiza sin recargar
        // la página (al cargarla no anuncia nada) y atiende el selector de densidad.
        cx.alter_assets(
            JavaScript::defer("/pagetop/js/list-view.min.js").with_version(PAGETOP_VERSION),
        );
        let count = match self.pager().get() {
            Some(pager) => pager.total_items(),
            None => self
                .table()
                .get()
                .map_or(0, |table| table.rows().len() as u64),
        };
        let summary = t!("list_view_summary")
            .with_number("count", u32::try_from(count).unwrap_or(u32::MAX))
            .lookup(cx);
        let mut actions = Flex::buttons().with_prop(PropsOp::add_classes("list-view-actions"));
        for action in self.actions().iter() {
            actions.alter_child(action.clone());
        }
        // El selector de densidad va en la fila de los botones, tras ellos, y no bajo la tabla: al
        // cambiar la densidad, la tabla crece o encoge, y el selector quedaría lejos del puntero.
        let selector = self.render_density_selector(cx);
        if !selector.is_empty() {
            actions.alter_child(Html::with(move |_| selector.clone()));
        }
        let filter_id = self.filter_id().as_deref();
        debug_assert!(
            filter_id.is_some() || self.filter_params().is_empty(),
            "ListView has filter params but no filter id, set it with `with_filter_id()`"
        );
        Ok(html! {
            div (self.props().unpack(cx)) data-summary=[summary] {
                @if let Some(form) = filter_id {
                    @for (name, value) in self.filter_params() {
                        @if !value.is_empty() {
                            input type="hidden" form=(form) name=(name) value=(value);
                        }
                    }
                }
                (actions.render(cx).await)
                (Messages::new().render(cx).await)
                (self.table().render(cx).await)
                (self.pager().render(cx).await)
            }
        })
    }
}

#[builder_impl]
impl ListView {
    // **< ListView BUILDER >***********************************************************************

    /// Establece el identificador único del componente; igual a `with_prop(PropsOp::set_id(id))`.
    pub fn with_id(mut self, id: impl Into<CowStr>) -> Self {
        self.props.alter_id(id);
        self
    }

    /// Modifica identificador, clases CSS, atributos HTML o valores extra del componente.
    pub fn with_prop(mut self, op: impl Into<PropsOp>) -> Self {
        self.props.alter_prop(op);
        self
    }

    /// Añade un botón de acción, o cualquier otro componente, sobre la tabla; habitualmente el de
    /// crear un elemento nuevo.
    pub fn with_action(mut self, op: impl Into<ChildOp>) -> Self {
        self.actions.alter_child(op);
        self
    }

    /// Establece la tabla del listado.
    pub fn with_table(mut self, table: Table) -> Self {
        self.table.alter_component(table);
        self
    }

    /// Establece el paginador del listado.
    pub fn with_pager(mut self, pager: Pager) -> Self {
        self.pager.alter_component(pager);
        self
    }

    /// Establece el identificador del filtro del listado ([`ListFilter::with_id()`]), el
    /// formulario que envía también los parámetros de [`with_filter_param()`].
    ///
    /// [`ListFilter::with_id()`]: crate::base::component::ListFilter::with_id
    /// [`with_filter_param()`]: Self::with_filter_param
    pub fn with_filter_id(mut self, id: impl AsRef<str>) -> Self {
        self.filter_id.alter_str(id);
        self
    }

    /// Establece si el listado ofrece elegir la densidad de su tabla, `true` por defecto (ver
    /// [Densidad de la tabla](#densidad-de-la-tabla)).
    pub fn with_density_selector(mut self, selector: bool) -> Self {
        self.density_selector = selector;
        self
    }

    /// Añade un parámetro que el filtro del listado ([`with_filter_id()`]) envía además de sus
    /// campos, normalmente el campo o la dirección del orden vigente (ver
    /// [Conservar el orden al filtrar](#conservar-el-orden-al-filtrar)). Un parámetro con el valor
    /// vacío no se envía. No debe llamarse como un campo del filtro, ni `lang`, que el filtro ya
    /// conserva: el navegador enviaría los dos valores.
    ///
    /// En desarrollo y en pruebas, renderizar el listado con parámetros y sin el identificador del
    /// filtro es un error (`debug_assert!`).
    ///
    /// [`with_filter_id()`]: Self::with_filter_id
    pub fn with_filter_param(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.filter_params.push((name.into(), value.into()));
        self
    }

    // **< ListView PRIVATE >***********************************************************************

    // Densidad que eligió el usuario para las tablas de los listados: la de la *cookie*, si la
    // eligió él en esta sesión del navegador, o la de su cuenta, si la tiene.
    fn chosen_density(cx: &Context) -> Option<table::Density> {
        let user = cx.current_user();
        cx.request()
            .and_then(|request| {
                web::cookie::cookie_value(request.headers(), DENSITY_COOKIE.as_bytes())
            })
            .and_then(|value| str::from_utf8(value).ok())
            .and_then(web::cookie::split_owner)
            .filter(|(owner, _)| *owner == user.id())
            .and_then(|(_, name)| table::Density::parse(name))
            .or_else(|| user.table_density())
    }

    // Selector de densidad de la tabla (ver «Densidad de la tabla»). Se pinta oculto y lo muestra
    // el script del componente, porque sin JavaScript no puede cambiar nada. Lleva lo que el script
    // necesita para recordar la elegida: el nombre de la *cookie*, el usuario para el que se pinta
    // (la misma marca que `Page` declara en `hx-headers`) y, si alguna extensión quiere enterarse,
    // la ruta a la que avisar.
    fn render_density_selector(&self, cx: &Context) -> Markup {
        let Some(table) = self.table().get() else {
            return html! {};
        };
        if !self.density_selector() || table.rows().is_empty() {
            return html! {};
        }
        let current = table.density();
        let owner = cx
            .current_user()
            .id()
            .map(|id| id.to_string())
            .unwrap_or_default();
        let save = action::list::TableDensityChanged::is_registered().then_some(DENSITY_PATH);
        html! {
            div class="list-view-density" role="group"
                aria-label=[t!("list_view_density").lookup(cx)]
                data-cookie=(DENSITY_COOKIE.as_str()) data-owner=(owner) data-save=[save] hidden
            {
                span aria-hidden="true" { (t!("list_view_density_label").markup(cx)) }
                @for (i, density) in [
                    table::Density::Normal,
                    table::Density::Comfortable,
                    table::Density::Compact,
                ]
                .into_iter()
                .enumerate()
                {
                    @if i > 0 {
                        span aria-hidden="true" { "|" }
                    }
                    button type="button" class="list-view-density-option"
                        data-density=(density.as_str()) data-class=[density.class()]
                        aria-pressed=(if density == current { "true" } else { "false" })
                    {
                        (t!(match density {
                            table::Density::Normal => "list_view_density_normal",
                            table::Density::Comfortable => "list_view_density_comfortable",
                            table::Density::Compact => "list_view_density_compact",
                        }).markup(cx))
                    }
                }
            }
        }
    }
}
