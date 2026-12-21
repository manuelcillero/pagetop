//! Soporte HTMX al componente [`form::select::Autocomplete`]: opciones del servidor y altas.
//!
//! Con muchas opciones (las ciudades de un país, los artículos de un catálogo) no conviene
//! pintarlas todas en la página: el campo pide al servidor las que corresponden a lo escrito
//! mientras se escribe. Y con un alta en un [`Dialog`], la respuesta del formulario del alta pone
//! el valor nuevo en el campo y cierra el diálogo. Son cuatro piezas:
//!
//! - [`search()`] prepara el campo para pedir sus opciones a una ruta.
//! - [`Search`] recoge en el servidor lo que envía: el texto escrito.
//! - [`options()`] responde con las opciones encontradas.
//! - [`created()`] responde al formulario del alta cuando se guarda.
//!
//! La aplicación decide qué opciones corresponden a lo escrito (que empiecen por ello, también por
//! otras palabras...) y en qué orden, y monta las rutas con el acceso que convenga. Comparando con
//! [`util::search_key()`](pagetop::util::search_key), como el ejemplo, no cuentan las mayúsculas ni
//! las tildes, igual que en las opciones del propio campo. Sin JavaScript, el campo no pide nada y
//! sólo envía el texto escrito, así que quien recibe el formulario debe comprobarlo siempre (ver
//! [`form::select::Autocomplete`]).
//!
//! # Ejemplo
//!
//! Un campo de ciudades que las busca desde la segunda letra:
//!
//! ```rust,no_run
//! use pagetop::prelude::*;
//! use pagetop_htmx::prelude::*;
//!
//! const CITIES: &[(&str, &str)] = &[("1", "Almería"), ("2", "Alicante"), ("3", "Badajoz")];
//!
//! // El campo de la página.
//! fn city_field(cx: &Context) -> form::select::Autocomplete {
//!     hx_autocomplete::search(
//!         form::select::Autocomplete::new()
//!             .with_name("city")
//!             .with_label(Lc::n("City"))
//!             .with_min_chars(2),
//!         cx.route("/cities").to_string(),
//!     )
//! }
//!
//! // GET /cities: las ciudades que empiezan por lo escrito, como mucho una más de las 10 que
//! // muestra el campo, para que sepa que hay más.
//! async fn cities(
//!     request: HttpRequest,
//!     web::Query(search): web::Query<hx_autocomplete::Search>,
//! ) -> Response {
//!     let key = util::search_key(search.text());
//!     let items: Vec<_> = CITIES
//!         .iter()
//!         .filter(|(_, name)| util::search_key(name).starts_with(&key))
//!         .take(11)
//!         .map(|(id, name)| form::select::Item::new(id, Lc::n(*name)))
//!         .collect();
//!     hx_autocomplete::options(&items, &Context::new(request)).into_response()
//! }
//! ```
//!
//! # Alta en un diálogo
//!
//! La última opción de la lista, con el texto del botón de
//! [`with_create()`](form::select::Autocomplete::with_create), lo pulsa al elegirla. Aquí, el botón
//! abre un diálogo y carga en él el formulario del alta, con el texto escrito (`city_text`) para
//! rellenarlo:
//!
//! ```rust,no_run
//! use pagetop::prelude::*;
//! use pagetop_htmx::prelude::*;
//!
//! # fn page_parts() -> (form::select::Autocomplete, Dialog) {
//! let field = form::select::Autocomplete::new()
//!     .with_name("city")
//!     .with_label(Lc::n("City"));
//! let text = util::join!("#", field.input_id().unwrap_or_default());
//! let field = field.with_create(
//!     Button::plain(Lc::n("New city"))
//!         .with_prop(PropsOp::set("data-dialog-toggle", "modal"))
//!         .with_prop(PropsOp::set("data-dialog-target", "#new-city"))
//!         .with_prop(PropsOp::set(hx::GET, "/cities/new"))
//!         .with_prop(PropsOp::set(hx::INCLUDE, text))
//!         .with_prop(PropsOp::set(hx::TARGET, "#new-city-form")),
//! );
//! // El diálogo va en la página, fuera de lo que actualice HTMX; el formulario llega a su cuerpo.
//! let dialog = Dialog::new()
//!     .with_id("new-city")
//!     .with_title(Lc::n("New city"))
//!     .with_child(Html::with(|_| html! { div id="new-city-form" {} }));
//! # (field, dialog)
//! # }
//!
//! // POST /cities, que el formulario del diálogo envía con `hx-post`: con errores, responde con
//! // el formulario otra vez; si se guarda, pone la ciudad nueva en el campo y cierra el diálogo.
//! # fn saved(id: i32, name: &str) -> HtmxResponse {
//! hx_autocomplete::created("city", id.to_string(), name)
//! # }
//! ```

use std::collections::HashMap;

use pagetop::prelude::*;
use serde::Deserialize;

use crate::hx;
use crate::response::HtmxResponse;

// Parámetro con el nombre del campo que busca. Lo añade `search()` en `hx-vals` y lo lee `Search`.
const NAME_PARAM: &str = "hx_autocomplete";

// Sufijo del parámetro con el texto escrito, el nombre de su campo de texto.
const TEXT_SUFFIX: &str = "_text";

/// Prepara un campo para buscar sus opciones en el servidor.
///
/// Recibe el campo ya construido (etiqueta, ayuda, la opción elegida, si es obligatorio...) y lo
/// devuelve con los atributos HTMX añadidos. Cuando hay que buscar, el campo pide `url` con su
/// texto (el parámetro `<nombre>_text`), que se recoge con [`Search`]; la respuesta, construida con
/// [`options()`], sustituye sus opciones. `url` es la ruta ya resuelta (p. ej.
/// `cx.route(...).to_string()`) y puede llevar sus propios parámetros.
///
/// El campo no filtra ni ordena lo que llega (ver
/// [`with_external_search()`](form::select::Autocomplete::with_external_search)), sólo muestra como
/// mucho [`with_max_options()`](form::select::Autocomplete::with_max_options) y, si llegan más, que
/// hay más. Para mostrar la opción elegida sin haber buscado nada, basta con dar su valor y su
/// texto ([`with_value()`](form::select::Autocomplete::with_value) y
/// [`with_text()`](form::select::Autocomplete::with_text)). Para enviar también otros campos
/// (p. ej. el país del que buscar las ciudades), se sustituye después lo que incluye la petición,
/// como `with_prop(PropsOp::set(hx::INCLUDE, "closest fieldset"))`, que debe incluir el campo de
/// texto.
///
/// El campo debe tener nombre. Sin él, provoca `panic!` en desarrollo; en producción se devuelve
/// sin cambios, con sus opciones propias, y se avisa en las trazas.
///
/// Dentro de un [`ListFilter`], las búsquedas no aplican el filtro ni cambian la dirección del
/// navegador: los atributos que el filtro pasa a sus campos se anulan aquí.
pub fn search(
    field: form::select::Autocomplete,
    url: impl Into<CowStr>,
) -> form::select::Autocomplete {
    let Some(name) = field.name().get() else {
        if cfg!(debug_assertions) {
            panic!("autocomplete search on a field without a name");
        }
        trace::warn!("Autocomplete field left with its own options: it has no name");
        return field;
    };
    let vals = serde_json::json!({ NAME_PARAM: name }).to_string();
    field
        .with_external_search(true)
        .with_prop(PropsOp::set(hx::GET, url.into()))
        .with_prop(PropsOp::set(hx::TRIGGER, "autocomplete:search"))
        // El contenedor del campo envía el texto de su propio campo de texto.
        .with_prop(PropsOp::set(hx::INCLUDE, "find input:not([type=hidden])"))
        .with_prop(PropsOp::set(hx::VALS, vals))
        // La respuesta sustituye la lista de opciones del campo, que el campo vuelve a leer.
        .with_prop(PropsOp::set(hx::TARGET, "find datalist"))
        .with_prop(PropsOp::set(hx::SWAP, hx::swap::OUTER_HTML))
        // Cada búsqueda cancela la anterior que no haya terminado. Un `ListFilter` pasa a sus
        // campos atributos que cambiarían la dirección, atenuarían el listado o sincronizarían las
        // peticiones con las suyas.
        .with_prop(PropsOp::set(hx::SYNC, "this:replace"))
        .with_prop(PropsOp::set(hx::PUSH_URL, "false"))
        .with_prop(PropsOp::set(hx::INDICATOR, "this"))
        // Son de la búsqueda: el botón del alta, dentro del campo, no los hereda (con
        // `outerHTML`, su respuesta sustituiría el destino en vez de llenarlo). `hx-vals` no se
        // puede desheredar (HTMX junta los de todos los ascendientes): el botón envía también
        // el nombre del campo, sin efecto.
        .with_prop(PropsOp::set(
            hx::DISINHERIT,
            "hx-include hx-target hx-swap hx-sync hx-push-url hx-indicator",
        ))
}

/// Lo que envía un campo preparado con [`search()`] al buscar sus opciones.
///
/// Se recibe con `web::Query<hx_autocomplete::Search>`. Da el nombre del campo y su texto escrito;
/// los demás parámetros (los de la propia ruta o los de otros campos incluidos) se leen con
/// [`param()`](Self::param).
///
/// Los valores llegan del navegador: hay que comprobarlos como cualquier otro dato del usuario.
#[derive(AutoDefault, Clone, Debug, Deserialize)]
pub struct Search {
    #[serde(rename = "hx_autocomplete", default)]
    name: String,
    #[serde(flatten)]
    params: HashMap<String, String>,
}

impl Search {
    /// Devuelve el nombre del campo que busca.
    pub fn name(&self) -> Option<&str> {
        util::non_blank(&self.name)
    }

    /// Devuelve el texto escrito en el campo, tal cual (vacío si no llega).
    pub fn text(&self) -> &str {
        self.name()
            .and_then(|name| self.param(&util::join!(name, TEXT_SUFFIX)))
            .unwrap_or_default()
    }

    /// Devuelve el valor de otro parámetro de la petición, como los que lleve la propia ruta.
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params.get(name).map(String::as_str)
    }
}

/// Construye la respuesta con las opciones encontradas.
///
/// Los textos se traducen al idioma de `cx`. El campo muestra las opciones en el orden en que
/// llegan, como mucho las que fije
/// [`with_max_options()`](form::select::Autocomplete::with_max_options) (10 por defecto). Si se
/// devuelve una más, el campo dice que hay más y pide seguir escribiendo; no hace falta devolver
/// ninguna más.
pub fn options(items: &[form::select::Item], cx: &Context) -> HtmxResponse {
    HtmxResponse::new(form::select::Autocomplete::render_options(items, cx))
}

/// Construye la respuesta de un alta que se ha guardado, para el campo `name`.
///
/// Pone en el campo el valor `value` con su texto `text`, que pasa a ser una opción más del campo,
/// y cierra el diálogo del que sale la petición (con el evento `dialog:close` de [`Dialog`]). No
/// cambia nada más de la página: la petición deja su contenido como está.
///
/// El campo se identifica por su nombre, así que no debe tener un identificador propio (ver
/// [`input_id()`](form::select::Autocomplete::input_id)).
pub fn created(
    name: impl AsRef<str>,
    value: impl AsRef<str>,
    text: impl AsRef<str>,
) -> HtmxResponse {
    let input = form::select::Autocomplete::new()
        .with_name(name)
        .input_id()
        .unwrap_or_default();
    let events = serde_json::json!({
        "autocomplete:select": {
            "input": input,
            "value": value.as_ref(),
            "text": text.as_ref(),
        },
        "dialog:close": null,
    });
    HtmxResponse::empty()
        .trigger(events.to_string())
        .reswap(hx::swap::NONE)
}
