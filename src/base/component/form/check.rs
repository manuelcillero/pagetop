//! Definiciones para crear grupos de casillas de verificación (*check buttons*).

use crate::prelude::*;

// **< Item >***************************************************************************************

/// Casilla de verificación individual de un [`Field`].
///
/// Representa cada casilla de un grupo de casillas de verificación, con una etiqueta localizada
/// visible. Que vaya marcada no se indica en la propia casilla, sino con los valores del grupo
/// ([`Field::with_values()`]). Puede deshabilitarse de forma independiente al resto.
///
/// Si no va deshabilitada, se puede escribir también como una tupla `(valor, etiqueta)` para
/// añadirla con [`Field::with_item()`] o [`Field::with_list()`]: `("web", Lc::n("Web"))` es lo
/// mismo que `Item::new("web", Lc::n("Web"))`.
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
///
/// let item = form::check::Item::new("apple", Lc::n("Apple")).with_disabled(true);
/// ```
#[derive(AutoDefault, Clone, Debug, Getters)]
pub struct Item {
    /// Devuelve el valor enviado al servidor cuando la casilla está marcada.
    value: AttrValue,
    /// Devuelve la etiqueta de la casilla.
    label: Lc,
    /// Devuelve si la casilla está deshabilitada.
    disabled: bool,
}

#[builder_impl]
impl Item {
    /// Crea una nueva casilla con el valor y la etiqueta indicados.
    pub fn new(value: impl AsRef<str>, label: Lc) -> Self {
        Self {
            value: AttrValue::new(value),
            label,
            disabled: false,
        }
    }

    // **< Item BUILDER >***************************************************************************

    /// Establece si la casilla está deshabilitada.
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

// **< Field >**************************************************************************************

/// Componente para crear un **grupo de casillas de verificación**.
///
/// Renderiza una lista de opciones de la que el usuario puede marcar cero, una o varias. Todas las
/// casillas comparten el mismo `name` (el del grupo); cada una envía como valor el de su
/// [`form::check::Item`] cuando está marcada. Las opciones se añaden con [`with_item()`], o varias
/// a la vez con [`with_list()`]. Si se activa el modo en línea con [`with_inline()`], las casillas
/// se disponen horizontalmente.
///
/// Las casillas que van marcadas se indican con sus valores, con [`with_values()`]: en el ejemplo,
/// `["science"]` marca «Science». Sirve para mostrar lo que hay guardado o, si el formulario se
/// vuelve a mostrar con errores, lo que se envió.
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
///
/// let interests = form::check::Field::new()
///     .with_name("interests")
///     .with_label(Lc::n("Areas of interest"))
///     .with_list([
///         ("art", Lc::n("Art")),
///         ("tech", Lc::n("Technology")),
///         ("science", Lc::n("Science")),
///     ])
///     .with_values(["science"]);
/// ```
///
/// El navegador envía una entrada por cada casilla marcada, todas bajo la misma clave (por ejemplo,
/// si el usuario marca «Technology» y «Science», `interests=tech&interests=science`) y ninguna si
/// no marca ninguna. El servidor no necesita conocer de antemano qué opciones existían, lo que hace
/// de `Field` la opción adecuada también para listas de opciones dinámicas (por ejemplo, cargadas
/// de una base de datos). [`web::Form`] (basado en `serde_urlencoded`) no deserializa claves
/// repetidas en un `Vec<T>`; hace falta un extractor que sí lo haga, como [`serde_qs`]:
///
/// ```rust,ignore
/// #[derive(serde::Deserialize)]
/// struct FormData {
///     #[serde(default)]
///     interests: Vec<String>, // ["tech", "science"], o [] si no se marcó ninguna.
/// }
/// ```
///
/// [`with_item()`]: Field::with_item
/// [`with_list()`]: Field::with_list
/// [`with_values()`]: Field::with_values
/// [`with_inline()`]: Field::with_inline
/// [`serde_qs`]: https://docs.rs/serde_qs
#[derive(AutoDefault, Clone, Debug, Getters)]
pub struct Field {
    /// Devuelve identificador, clases CSS, atributos HTML y valores extra del componente.
    props: Props,
    /// Devuelve el nombre compartido por todas las casillas del grupo.
    name: AttrName,
    /// Devuelve la etiqueta del grupo.
    label: Lc,
    /// Devuelve el texto de ayuda del grupo.
    help: Lc,
    /// Devuelve las casillas del grupo.
    items: Vec<Item>,
    /// Devuelve los valores que marcan las casillas.
    values: Vec<String>,
    /// Devuelve si todo el grupo está deshabilitado.
    disabled: bool,
    /// Devuelve si las casillas se muestran en línea horizontalmente.
    inline: bool,
}

#[async_trait]
impl Component for Field {
    fn new() -> Self {
        Self::default()
    }

    fn id(&self) -> Option<String> {
        self.props.get_id()
    }

    fn setup(&mut self, cx: &mut Context) {
        // Asegura `name` e `id`.
        // Si falta uno se deriva del otro; si faltan ambos se genera un valor único.
        let name = self
            .name()
            .get()
            .unwrap_or_else(|| cx.required_id::<Self>(self.id(), 3));
        self.alter_name(&name);
        let container_id = self.id().unwrap_or_else(|| util::join!("edit-", &name));
        self.alter_prop(PropsOp::ensure_id(container_id));

        // Clases CSS del contenedor del grupo de casillas.
        self.alter_prop(PropsOp::prepend_classes("form-field form-field-checkboxes"));
    }

    async fn prepare(&self, cx: &mut Context) -> Result<Markup, ComponentError> {
        // En `setup()` se garantiza que `name` e `id` están definidos antes del renderizado.
        let name = self.name().as_deref().unwrap();
        let container_id = self.id().unwrap();
        // El contenedor agrupa las opciones: su etiqueta y su texto de ayuda describen al grupo.
        let label = form::parts::Label::group(self.label(), &container_id);
        let help = form::parts::Help::new(self.help(), Some(&container_id));

        Ok(html! {
            div
                (self.props().unpack(cx))
                role="group"
                aria-labelledby=[label.id()]
                aria-describedby=[help.id()]
            {
                (label.render(cx))
                @let item_classes = if *self.inline() {
                    "form-check form-check-inline"
                } else {
                    "form-check"
                };
                @for (item, i) in self.items().iter().zip(1..) {
                    @let i = i.to_string();
                    @let item_id = util::join!(&container_id, "-check-", &i);
                    div class=(item_classes) {
                        input
                            type="checkbox"
                            id=(&item_id)
                            class="form-check-input"
                            name=(name)
                            value=[item.value().as_deref()]
                            checked[self.is_checked(item)]
                            disabled[*item.disabled() || *self.disabled()];
                        label class="form-check-label" for=(&item_id) {
                            (item.label().markup(cx))
                        }
                    }
                }
                (help.render(cx))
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

    /// Establece el nombre compartido por todas las casillas del grupo.
    ///
    /// Todas las casillas [`form::check::Item`](Item) del grupo llevarán este mismo `name`. Si se
    /// omite, se asigna un nombre generado automáticamente. Para deserializar los campos en el
    /// servidor es recomendable establecer un `name` explícito.
    pub fn with_name(mut self, name: impl AsRef<str>) -> Self {
        self.name.alter_name(name);
        self
    }

    /// Establece la etiqueta visible del grupo (usa [`Lc::none()`] para quitarla).
    pub fn with_label(mut self, label: Lc) -> Self {
        self.label = label;
        self
    }

    /// Establece el texto de ayuda del grupo (usa [`Lc::none()`] para quitarlo).
    pub fn with_help(mut self, help: Lc) -> Self {
        self.help = help;
        self
    }

    /// Añade una casilla al grupo.
    ///
    /// Las casillas se muestran en el orden en que se añaden. La casilla puede ser también una
    /// tupla `(valor, etiqueta)`.
    pub fn with_item(mut self, item: impl Into<Item>) -> Self {
        self.items.push(item.into());
        self
    }

    /// Añade varias casillas al grupo, en el orden dado.
    ///
    /// Recibe tuplas `(valor, etiqueta)` o casillas [`Item`], pero una lista no mezcla las dos
    /// formas. Una casilla deshabilitada tiene que ser un [`Item`]: va en una lista de [`Item`] o,
    /// si la lista es de tuplas, aparte, con [`with_item()`](Self::with_item).
    ///
    /// ```rust,no_run
    /// # use pagetop::prelude::*;
    /// let field = form::check::Field::new()
    ///     .with_name("interests")
    ///     .with_list([("rust", Lc::n("Rust")), ("web", Lc::n("Web")), ("ai", Lc::n("AI"))]);
    /// ```
    pub fn with_list(mut self, list: impl IntoIterator<Item = impl Into<Item>>) -> Self {
        self.items.extend(list.into_iter().map(Into::into));
        self
    }

    /// Establece los valores de las casillas marcadas.
    ///
    /// Va marcada cada casilla que tiene uno de esos valores. Se comparan sin los espacios de los
    /// extremos y distinguiendo mayúsculas, igual que se guarda el valor de cada casilla.
    /// Sustituye a los valores anteriores.
    ///
    /// ```rust,no_run
    /// # use pagetop::prelude::*;
    /// let saved = vec!["rust".to_string(), "ai".to_string()];
    /// let field = form::check::Field::new()
    ///     .with_name("interests")
    ///     .with_list([("rust", Lc::n("Rust")), ("web", Lc::n("Web")), ("ai", Lc::n("AI"))])
    ///     .with_values(&saved);
    /// ```
    pub fn with_values(mut self, values: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.values = values
            .into_iter()
            .map(|value| value.as_ref().trim().to_owned())
            .collect();
        self
    }

    /// Establece si todo el grupo está deshabilitado.
    ///
    /// Cuando está activo, se combina con el estado `disabled` de cada [`Item`].
    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Establece si las casillas se muestran en línea horizontalmente.
    ///
    /// Al activar este modo, se añade la clase `form-check-inline` al contenedor de cada casilla.
    pub fn with_inline(mut self, inline: bool) -> Self {
        self.inline = inline;
        self
    }

    // **< Field GETTERS >**************************************************************************

    /// Indica si `item` va marcada, porque tiene uno de los valores del grupo.
    ///
    /// Sirve, por ejemplo, a los temas que pintan su propio grupo de casillas.
    pub fn is_checked(&self, item: &Item) -> bool {
        let value = item.value().as_deref().unwrap_or("");
        self.values().iter().any(|v| v == value)
    }
}
