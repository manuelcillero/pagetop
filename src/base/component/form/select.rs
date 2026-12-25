//! Definiciones para crear listas de selección y campos de texto con sugerencias.
//!
//! Incluye también los selectores de idioma ([`Language`]), tema ([`Theme`]) y zona horaria
//! ([`Timezone`]), con sus opciones ya preparadas.

use crate::prelude::*;

use std::fmt;

mod autocomplete;
pub use autocomplete::Autocomplete;

mod language;
pub use language::Language;

mod theme;
pub use theme::Theme;

mod timezone;
pub use timezone::Timezone;

// **< Item >***************************************************************************************

/// Opción de [`form::select::Field`], [`form::select::Group`] o [`form::select::Autocomplete`].
///
/// Representa un elemento dentro de una lista de selección o de un grupo de elementos de la lista,
/// y cada opción de un [`form::select::Autocomplete`]. Cada elemento tiene un valor que se envía al
/// servidor y una etiqueta localizada visible para el usuario.
///
/// El elemento elegido no se marca en el propio elemento: lo indica el valor del campo
/// ([`form::select::Field::with_value()`] o [`form::select::Autocomplete::with_value()`]). Puede
/// deshabilitarse de forma independiente al resto usando [`with_disabled()`](Self::with_disabled).
/// Si no va deshabilitado, se puede escribir también como una tupla `(valor, etiqueta)` para
/// añadirlo con `with_item()` o `with_list()`: `("es", Lc::n("Spanish"))` es lo mismo que
/// `Item::new("es", Lc::n("Spanish"))`.
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
///
/// let item = form::select::Item::new("xx", Lc::n("Unavailable")).with_disabled(true);
/// ```
#[derive(AutoDefault, Clone, Debug, Getters)]
pub struct Item {
    /// Devuelve el valor enviado al servidor cuando se selecciona el elemento.
    value: AttrValue,
    /// Devuelve la etiqueta visible del elemento.
    label: Lc,
    /// Devuelve si el elemento está deshabilitado.
    disabled: bool,
}

#[builder_impl]
impl Item {
    /// Crea un nuevo elemento con el valor y la etiqueta indicados.
    pub fn new(value: impl AsRef<str>, label: Lc) -> Self {
        Self {
            value: AttrValue::new(value),
            label,
            disabled: false,
        }
    }

    // **< Item BUILDER >***************************************************************************

    /// Establece si el elemento está deshabilitado.
    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl<V: AsRef<str>> From<(V, Lc)> for Item {
    fn from((value, label): (V, Lc)) -> Self {
        Item::new(value, label)
    }
}

// **< Group >**************************************************************************************

/// Grupo de elementos dentro de [`form::select::Field`].
///
/// Agrupa un conjunto de elementos dentro de una lista de selección con una etiqueta visible. El
/// grupo completo puede deshabilitarse en bloque con [`with_disabled()`](Self::with_disabled).
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
///
/// let group = form::select::Group::new(Lc::n("Europe"))
///     .with_list([("es", Lc::n("Spanish")), ("fr", Lc::n("French"))]);
/// ```
#[derive(AutoDefault, Clone, Debug, Getters)]
pub struct Group {
    /// Devuelve la etiqueta visible del grupo de elementos.
    label: Lc,
    /// Devuelve los elementos del grupo.
    items: Vec<Item>,
    /// Devuelve si el grupo de elementos está deshabilitado.
    disabled: bool,
}

#[builder_impl]
impl Group {
    /// Crea un nuevo grupo con la etiqueta indicada.
    pub fn new(label: Lc) -> Self {
        Self {
            label,
            ..Self::default()
        }
    }

    // **< Group BUILDER >**************************************************************************

    /// Añade un elemento al grupo.
    ///
    /// Los elementos se muestran en el orden en que se añaden. El elemento puede ser también una
    /// tupla `(valor, etiqueta)`.
    pub fn with_item(mut self, item: impl Into<Item>) -> Self {
        self.items.push(item.into());
        self
    }

    /// Añade varios elementos al grupo, en el orden dado.
    ///
    /// Como [`form::select::Field::with_list()`], pero dentro del grupo.
    pub fn with_list(mut self, list: impl IntoIterator<Item = impl Into<Item>>) -> Self {
        self.items.extend(list.into_iter().map(Into::into));
        self
    }

    /// Establece si el grupo de elementos está deshabilitado en bloque.
    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

// **< Entry >**************************************************************************************

/// Entrada de [`form::select::Field`] con un elemento o un grupo de elementos.
///
/// Cada entrada se crea implícitamente cuando se usa [`form::select::Field::with_item()`] o
/// [`form::select::Field::with_list()`] para añadir elementos individuales, o
/// [`form::select::Field::with_group()`] para añadir un grupo de elementos a una lista de
/// selección.
///
/// Con [`form::select::Field::entries()`] se pueden recuperar todas las entradas para su
/// renderizado.
#[derive(Clone, Debug)]
pub enum Entry {
    /// Elemento individual.
    Item(Item),
    /// Grupo de elementos.
    Group(Group),
}

// **< Field >**************************************************************************************

/// Componente para crear una **lista de selección**.
///
/// Renderiza un campo para mostrar una lista de elementos con una etiqueta opcional. Permite elegir
/// uno, o más de uno si se activa la selección múltiple con
/// [`with_multiple()`](Self::with_multiple).
///
/// Los elementos individuales se añaden con [`with_item()`](Self::with_item), o varios a la vez con
/// [`with_list()`](Self::with_list); los grupos de elementos con un encabezado común se añaden con
/// [`with_group()`](Self::with_group). Todos pueden combinarse libremente.
///
/// El elemento que va elegido se indica con su valor, con [`with_value()`](Self::with_value),
/// también si está dentro de un grupo: en el ejemplo, `"es"` elige «Spanish». Con selección
/// múltiple, [`with_values()`](Self::with_values) elige todos los que tienen alguno de los valores
/// indicados. Sirve para mostrar lo que hay guardado o, si el formulario se vuelve a mostrar con
/// errores, lo que se envió. Sin valor, o si ningún elemento lo tiene, un desplegable elige el
/// primero que no esté deshabilitado; una lista con varias filas visibles
/// ([`with_rows()`](Self::with_rows)) o con selección múltiple, ninguno.
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
///
/// let idioma = form::select::Field::new()
///     .with_name("language")
///     .with_label(Lc::n("Language"))
///     .with_item(("", Lc::n("— Choose —")))
///     .with_group(
///         form::select::Group::new(Lc::n("Europe"))
///             .with_list([("es", Lc::n("Spanish")), ("fr", Lc::n("French"))]),
///     )
///     .with_group(
///         form::select::Group::new(Lc::n("Americas"))
///             .with_list([("en", Lc::n("English")), ("pt", Lc::n("Portuguese"))]),
///     )
///     .with_value("es")
///     .with_required(true);
/// ```
///
/// Cuando el usuario selecciona un elemento y envía el formulario, el navegador transmite
/// `name=valor`. Si el campo es obligatorio el valor siempre estará presente y puede deserializarse
/// como `String`; si es opcional, usa `Option<String>`:
///
/// ```rust,ignore
/// #[derive(serde::Deserialize)]
/// struct FormData {
///     language: String,            // Siempre presente (campo obligatorio).
///     // language: Option<String>, // None si no se selecciona ninguna opción.
/// }
/// ```
///
/// Con selección múltiple activa, el navegador envía un valor por cada elemento marcado; si no se
/// marca ninguno, no envía nada. Usa `Vec<String>` con `#[serde(default)]`:
///
/// ```rust,ignore
/// #[derive(serde::Deserialize)]
/// struct FormData {
///     #[serde(default)]
///     interests: Vec<String>, // p. ej. ["art", "tech"] o [] si no se marcó ninguna.
/// }
/// ```
#[derive(AutoDefault, Clone, Debug, Getters)]
pub struct Field {
    /// Devuelve identificador, clases CSS, atributos HTML y valores extra del componente.
    props: Props,
    /// Devuelve el nombre del campo.
    name: AttrName,
    /// Devuelve la etiqueta del campo.
    label: Lc,
    /// Devuelve el texto de ayuda del campo.
    help: Lc,
    /// Devuelve el aviso del campo.
    warning: Lc,
    /// Devuelve las entradas de la lista (elementos individuales y grupos de elementos).
    entries: Vec<Entry>,
    /// Devuelve los valores que eligen los elementos.
    values: Vec<String>,
    /// Devuelve si la lista permite selección múltiple.
    multiple: bool,
    /// Devuelve el número de filas visibles de la lista de selección.
    #[getters(copy)]
    rows: Option<u16>,
    /// Devuelve la configuración de autocompletado del campo (`off` por defecto).
    autocomplete: form::Autocomplete,
    /// Devuelve si la lista recibe el foco automáticamente al cargar la página.
    autofocus: bool,
    /// Devuelve si la selección de un elemento es obligatoria.
    required: bool,
    /// Devuelve si la lista está deshabilitada.
    disabled: bool,
}

#[async_trait]
impl Component for Field {
    fn new() -> Self {
        Self::default()
    }

    fn id(&self) -> Option<String> {
        self.props.get_id()
    }

    fn setup(&mut self, _cx: &mut Context) {
        if let Some(container_id) = self.container_id() {
            self.alter_prop(PropsOp::ensure_id(container_id));
        }

        // Clases CSS del contenedor de la lista de selección.
        self.alter_prop(PropsOp::prepend_classes("form-field form-field-select"));
        if !self.warning().is_none() {
            self.alter_prop(PropsOp::add_classes("form-field-warning"));
        }
    }

    async fn prepare(&self, cx: &mut Context) -> Result<Markup, ComponentError> {
        let select_id = self.select_id();
        let help = form::parts::Help::new(self.help(), select_id.as_deref());
        let warning = form::parts::Warning::new(self.warning(), select_id.as_deref());
        let label = form::parts::Label::new(self.label(), select_id.as_deref())
            .with_required(*self.required());
        // El texto de ayuda y el aviso describen el campo, en ese orden.
        let described_by = util::join_pair!(
            help.id().unwrap_or_default(),
            " ",
            warning.id().unwrap_or_default()
        );
        let notice = warning.render(cx).await;

        Ok(html! {
            div (self.props().unpack(cx)) {
                (label.render(cx))
                select
                    id=[select_id.as_deref()]
                    aria-describedby=[util::non_blank(&described_by)]
                    class="form-select"
                    name=[self.name().as_deref()]
                    multiple[*self.multiple()]
                    size=[self.rows()]
                    autocomplete=(self.autocomplete())
                    autofocus[*self.autofocus()]
                    required[*self.required()]
                    disabled[*self.disabled()]
                {
                    @for entry in self.entries() {
                        @match entry {
                            Entry::Item(opt) => {
                                option
                                    value=(opt.value().as_deref().unwrap_or(""))
                                    selected[self.is_selected(opt)]
                                    disabled[*opt.disabled()]
                                {
                                    (opt.label().markup(cx))
                                }
                            }
                            Entry::Group(group) => {
                                optgroup
                                    label=[group.label().lookup(cx)]
                                    disabled[*group.disabled()]
                                {
                                    @for opt in group.items() {
                                        option
                                            value=(opt.value().as_deref().unwrap_or(""))
                                            selected[self.is_selected(opt)]
                                            disabled[*opt.disabled()]
                                        {
                                            (opt.label().markup(cx))
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                (help.render(cx))
                (notice)
            }
        })
    }
}

#[builder_impl]
impl Field {
    // **< Field BUILDER >**************************************************************************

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

    /// Establece el nombre del campo (atributo `name`).
    ///
    /// Sin él, el valor seleccionado no se transmite al servidor al enviar el formulario. Para
    /// deserializar el campo en el servidor es recomendable establecer un `name` explícito.
    pub fn with_name(mut self, name: impl AsRef<str>) -> Self {
        self.name.alter_name(name);
        self
    }

    /// Establece la etiqueta visible del campo (usa [`Lc::none()`] para quitarla).
    pub fn with_label(mut self, label: Lc) -> Self {
        self.label = label;
        self
    }

    /// Establece el texto de ayuda del campo (usa [`Lc::none()`] para quitarlo).
    pub fn with_help(mut self, help: Lc) -> Self {
        self.help = help;
        self
    }

    /// Establece el aviso del campo (usa [`Lc::none()`] para quitarlo).
    ///
    /// Dice algo que conviene saber del valor con el que se muestra la lista sin impedir enviarlo,
    /// como que la opción elegida ya no está activa. Se muestra debajo de la lista, tras el texto
    /// de ayuda, con un icono, y el tema destaca también la lista ([`form::parts::Warning`]). No
    /// desaparece si se elige otra opción antes de enviar el formulario.
    pub fn with_warning(mut self, warning: Lc) -> Self {
        self.warning = warning;
        self
    }

    /// Añade un elemento individual a la lista de selección.
    ///
    /// Los elementos y grupos se muestran en el orden en que se añaden. El elemento puede ser
    /// también una tupla `(valor, etiqueta)`: `.with_item(("es", Lc::n("Spanish")))`.
    pub fn with_item(mut self, item: impl Into<Item>) -> Self {
        self.entries.push(Entry::Item(item.into()));
        self
    }

    /// Añade varios elementos individuales a la lista de selección, en el orden dado.
    ///
    /// Recibe tuplas `(valor, etiqueta)` o elementos [`Item`], pero una lista no mezcla las dos
    /// formas. Un elemento deshabilitado tiene que ser un [`Item`]: va en una lista de [`Item`] o,
    /// si la lista es de tuplas, aparte, con [`with_item()`](Self::with_item).
    ///
    /// ```rust,no_run
    /// # use pagetop::prelude::*;
    /// let size = form::select::Field::new()
    ///     .with_name("size")
    ///     .with_label(Lc::n("Size"))
    ///     .with_item(("", Lc::n("— Choose —")))
    ///     .with_list([("s", Lc::n("S")), ("m", Lc::n("M")), ("l", Lc::n("L"))]);
    /// ```
    pub fn with_list(mut self, list: impl IntoIterator<Item = impl Into<Item>>) -> Self {
        self.entries
            .extend(list.into_iter().map(|item| Entry::Item(item.into())));
        self
    }

    /// Añade un grupo de elementos a la lista de selección.
    ///
    /// Los elementos y grupos se muestran en el orden en que se añaden.
    pub fn with_group(mut self, group: Group) -> Self {
        self.entries.push(Entry::Group(group));
        self
    }

    /// Establece el valor del elemento elegido.
    ///
    /// Va elegido el elemento con ese valor, también dentro de un grupo; si varios lo tienen, sin
    /// selección múltiple el navegador elige el último. Se compara sin los espacios de los extremos
    /// y distinguiendo mayúsculas, igual que se guarda el valor de cada elemento; `""` elige el
    /// elemento de valor vacío. Sustituye a los valores anteriores.
    ///
    /// ```rust,no_run
    /// # use pagetop::prelude::*;
    /// let status = form::select::Field::new()
    ///     .with_name("status")
    ///     .with_list([("active", Lc::n("Active")), ("retired", Lc::n("Retired"))])
    ///     .with_value("retired");
    /// ```
    pub fn with_value(mut self, value: impl AsRef<str>) -> Self {
        self.values = vec![value.as_ref().trim().to_owned()];
        self
    }

    /// Establece los valores de los elementos elegidos, con selección múltiple.
    ///
    /// Como [`with_value()`](Self::with_value), pero con varios valores, para un campo con
    /// selección múltiple ([`with_multiple()`](Self::with_multiple)): sin ella, el navegador elige
    /// sólo el último elemento que tenga alguno. Sustituye a los valores anteriores.
    pub fn with_values(mut self, values: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.values = values
            .into_iter()
            .map(|value| value.as_ref().trim().to_owned())
            .collect();
        self
    }

    /// Establece si el control permite seleccionar varios elementos.
    ///
    /// Al activar la selección múltiple, se muestra una lista en lugar de un desplegable. Se
    /// recomienda combinar con [`with_rows()`](Self::with_rows) para controlar el número de filas
    /// visibles.
    ///
    /// Para un número reducido de elementos con etiquetas descriptivas considera usar
    /// [`form::check::Field`] en su lugar, ofrece una presentación más clara y es más accesible en
    /// pantallas pequeñas.
    pub fn with_multiple(mut self, multiple: bool) -> Self {
        self.multiple = multiple;
        self
    }

    /// Establece el número de filas visibles de la lista de selección.
    ///
    /// Cuando se establece un valor mayor que 1, el control se muestra como lista en lugar de
    /// desplegable, tanto en modo simple como múltiple. Con `None` se omite el atributo y presenta
    /// el control como desplegable (comportamiento por defecto).
    ///
    /// Es especialmente útil con selección múltiple para controlar el número de filas visibles sin
    /// necesidad de recurrir al desplazamiento.
    pub fn with_rows(mut self, rows: impl Into<Option<u16>>) -> Self {
        self.rows = rows.into();
        self
    }

    /// Establece la configuración de autocompletado del campo.
    ///
    /// Por defecto es `autocomplete="off"`. Activarlo permite al navegador rellenar
    /// automáticamente el elemento seleccionado en listas de países (`"country"`), idiomas
    /// (`"language"`), sexo (`"sex"`) u otros campos con valores predefinidos. En listas de
    /// selección múltiples no es útil en la práctica, ya que los navegadores no gestionan
    /// selecciones múltiples con autocompletado.
    ///
    /// Usa los métodos de [`form::Autocomplete`] para los valores más habituales.
    pub fn with_autocomplete(mut self, autocomplete: form::Autocomplete) -> Self {
        self.autocomplete = autocomplete;
        self
    }

    /// Establece si el campo recibe el foco automáticamente al cargar la página.
    pub fn with_autofocus(mut self, autofocus: bool) -> Self {
        self.autofocus = autofocus;
        self
    }

    /// Establece si el campo es obligatorio.
    pub fn with_required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Establece si el campo está deshabilitado.
    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    // **< Field GETTERS >**************************************************************************

    /// Devuelve el identificador que tendrá el elemento `<select>` al renderizarse.
    ///
    /// El campo se pinta como un contenedor con el identificador del componente (o, sin él,
    /// `edit-{name}`) y, dentro, el `<select>` con ese mismo identificador terminado en `-select`.
    /// Sirve para apuntar al `<select>` desde fuera del campo, por ejemplo para sustituir sus
    /// opciones con HTMX, sin repetir esa convención. Devuelve `None` si el campo no tiene ni
    /// identificador ni nombre.
    ///
    /// ```rust
    /// # use pagetop::prelude::*;
    /// let field = form::select::Field::new().with_name("country");
    /// assert_eq!(field.select_id().as_deref(), Some("edit-country-select"));
    /// ```
    pub fn select_id(&self) -> Option<String> {
        self.container_id().map(|id| util::join!(id, "-select"))
    }

    /// Indica si `item` va elegido, porque tiene uno de los valores del campo.
    ///
    /// Sirve, por ejemplo, a los temas que pintan su propia lista de selección.
    pub fn is_selected(&self, item: &Item) -> bool {
        let value = item.value().as_deref().unwrap_or("");
        self.values().iter().any(|v| v == value)
    }

    // **< Field PRIVATE >**************************************************************************

    // Identificador del contenedor: el propio del componente o, sin él, `edit-{name}`.
    fn container_id(&self) -> Option<String> {
        self.id()
            .or_else(|| self.name().as_deref().map(|n| util::join!("edit-", n)))
    }
}

// **< Match >**************************************************************************************

/// Dónde busca un [`form::select::Autocomplete`] lo escrito en el texto de sus opciones.
///
/// Siempre sin distinguir mayúsculas ni tildes (ver [`util::search_key()`]). Con las opciones
/// «Alcalá de Henares», «Arganda» y «Torrejón de Ardoz», al escribir `ar` se despliegan:
///
/// | Variante     | Lo que se despliega                                 |
/// |--------------|-----------------------------------------------------|
/// | `Prefix`     | «Arganda»                                           |
/// | `WordPrefix` | «Arganda», «Torrejón de Ardoz»                      |
/// | `Contains`   | «Arganda», «Alcalá de Henares», «Torrejón de Ardoz» |
///
/// Primero, las que empiezan por lo escrito; luego, las demás; cada grupo por orden alfabético.
///
/// Se establece con [`form::select::Autocomplete::with_match()`].
#[derive(AutoDefault, Clone, Copy, Debug, PartialEq)]
pub enum Match {
    /// Desde el principio del texto. Es la opción por defecto.
    #[default]
    Prefix,
    /// Desde el principio de cualquiera de sus palabras.
    WordPrefix,
    /// En cualquier parte del texto.
    Contains,
}

impl fmt::Display for Match {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Match::Prefix => "prefix",
            Match::WordPrefix => "word-prefix",
            Match::Contains => "contains",
        })
    }
}
