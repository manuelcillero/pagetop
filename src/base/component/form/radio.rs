//! Definiciones para crear grupos de botones de opción (*radio buttons*).

use crate::prelude::*;

// **< Item >***************************************************************************************

/// Botón de opción individual de un [`Field`].
///
/// Representa cada opción de un grupo de opciones exclusivas entre sí, con un valor (el que se
/// envía al servidor) y una etiqueta localizada visible. La opción marcada no se indica en la
/// propia opción, sino con el valor del grupo ([`Field::with_value()`]). Puede deshabilitarse de
/// forma independiente al resto.
///
/// Si no va deshabilitada, se puede escribir también como una tupla `(valor, etiqueta)` para
/// añadirla con [`Field::with_item()`] o [`Field::with_list()`]: `("daily", Lc::n("Daily"))` es lo
/// mismo que `Item::new("daily", Lc::n("Daily"))`.
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
///
/// let item = form::radio::Item::new("weekly", Lc::n("Weekly")).with_disabled(true);
/// ```
#[derive(AutoDefault, Clone, Debug, Getters)]
pub struct Item {
    /// Devuelve el valor enviado al servidor cuando la opción está marcada.
    value: AttrValue,
    /// Devuelve la etiqueta de la opción.
    label: Lc,
    /// Devuelve si la opción está deshabilitada.
    disabled: bool,
}

#[builder_impl]
impl Item {
    /// Crea una nueva opción con el valor y la etiqueta indicados.
    pub fn new(value: impl AsRef<str>, label: Lc) -> Self {
        Self {
            value: AttrValue::new(value),
            label,
            disabled: false,
        }
    }

    // **< Item BUILDER >***************************************************************************

    /// Establece si la opción está inicialmente deshabilitada.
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

/// Componente para crear un **grupo de botones de opción**.
///
/// Renderiza un grupo de botones de opción [`form::radio::Item`] que comparten el mismo atributo
/// `name`, por lo que sólo puede seleccionarse uno a la vez. Las opciones se añaden con
/// [`with_item()`](Field::with_item), o varias a la vez con [`with_list()`](Field::with_list).
///
/// Si se activa el modo en línea [`with_inline()`](Field::with_inline), los botones se disponen
/// horizontalmente. El atributo `required` se propaga a todos los botones del grupo para cumplir
/// con la especificación HTML, y el contenedor (`role="radiogroup"`) lleva además `aria-required`:
/// ARIA marca como obligatorio el grupo, no cada botón, y no todos los lectores de pantalla
/// anuncian el `required` de un botón de opción.
///
/// La opción que va marcada se indica con su valor, con [`with_value()`](Field::with_value): en el
/// ejemplo, `"annual"` marca «Annual». Sirve para mostrar lo que hay guardado o, si el formulario
/// se vuelve a mostrar con errores, lo que se envió. Sin valor, o si ninguna opción lo tiene, no va
/// marcada ninguna.
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
///
/// let plan = form::radio::Field::new()
///     .with_name("plan")
///     .with_label(Lc::n("Subscription plan"))
///     .with_list([("monthly", Lc::n("Monthly")), ("annual", Lc::n("Annual"))])
///     .with_value("annual")
///     .with_required(true);
/// ```
///
/// Cuando el usuario selecciona un botón, el navegador envía algo como `plan=monthly`; si no
/// selecciona ninguno, no envía nada. En el servidor el campo se deserializa como `Option<String>`:
///
/// ```rust,ignore
/// #[derive(serde::Deserialize)]
/// struct FormData {
///     plan: Option<String>, // Some("monthly"), Some("annual"), ..., o None si no se seleccionó.
/// }
/// ```
#[derive(AutoDefault, Clone, Debug, Getters)]
pub struct Field {
    /// Devuelve identificador, clases CSS, atributos HTML y valores extra del componente.
    props: Props,
    /// Devuelve el nombre compartido por todos los botones de opción del grupo.
    name: AttrName,
    /// Devuelve la etiqueta del grupo.
    label: Lc,
    /// Devuelve el texto de ayuda del grupo.
    help: Lc,
    /// Devuelve las opciones del grupo.
    items: Vec<Item>,
    /// Devuelve el valor que marca la opción.
    value: Option<String>,
    /// Devuelve si la selección de alguna opción del grupo es obligatoria.
    required: bool,
    /// Devuelve si todo el grupo está deshabilitado.
    disabled: bool,
    /// Devuelve si los botones se muestran en línea horizontalmente.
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

        // Clases CSS del contenedor del grupo de opciones.
        self.alter_prop(PropsOp::prepend_classes("form-field form-field-radios"));
    }

    async fn prepare(&self, cx: &mut Context) -> Result<Markup, ComponentError> {
        // En `setup()` se garantiza que `name` e `id` están definidos antes del renderizado.
        let name = self.name().as_deref().unwrap();
        let container_id = self.id().unwrap();
        // El contenedor agrupa las opciones: su etiqueta y su texto de ayuda describen al grupo.
        // Dice también si es obligatorio: ARIA lo marca en el grupo, no en cada botón, y no todos
        // los lectores de pantalla anuncian el `required` de un botón de opción.
        let label =
            form::parts::Label::group(self.label(), &container_id).with_required(*self.required());
        let help = form::parts::Help::new(self.help(), Some(&container_id));

        Ok(html! {
            div
                (self.props().unpack(cx))
                role="radiogroup"
                aria-required=[self.required().then_some("true")]
                aria-labelledby=[label.id()]
                aria-describedby=[help.id()]
            {
                (label.render(cx))
                @let item_classes = if *self.inline() {
                    "form-check form-check-inline"
                } else {
                    "form-check"
                };
                @let checked_at = self.checked_index();
                @for (index, item) in self.items().iter().enumerate() {
                    @let i = (index + 1).to_string();
                    @let item_id = util::join!(&container_id, "-radio-", &i);
                    div class=(item_classes) {
                        input
                            type="radio"
                            id=(&item_id)
                            class="form-check-input"
                            name=(name)
                            value=[item.value().as_deref()]
                            checked[checked_at == Some(index)]
                            required[*self.required()]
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

    /// Establece el nombre compartido por todos los botones de opción del grupo.
    ///
    /// Todas las opciones [`form::radio::Item`](Item) del grupo llevarán este mismo `name`, lo que
    /// garantiza la exclusividad de la selección. Es imprescindible establecer un `name`; sin él
    /// los botones no se envían al servidor.
    ///
    /// Si se omite, se asigna un nombre generado automáticamente. Para deserializar los campos en
    /// el servidor es recomendable establecer un `name` explícito.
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

    /// Añade una opción al grupo.
    ///
    /// Las opciones se muestran en el orden en que se añaden. La opción puede ser también una
    /// tupla `(valor, etiqueta)`.
    pub fn with_item(mut self, item: impl Into<Item>) -> Self {
        self.items.push(item.into());
        self
    }

    /// Añade varias opciones al grupo, en el orden dado.
    ///
    /// Recibe tuplas `(valor, etiqueta)` u opciones [`Item`], pero una lista no mezcla las dos
    /// formas. Una opción deshabilitada tiene que ser un [`Item`]: va en una lista de [`Item`] o,
    /// si la lista es de tuplas, aparte, con [`with_item()`](Self::with_item).
    ///
    /// ```rust,no_run
    /// # use pagetop::prelude::*;
    /// let field = form::radio::Field::new()
    ///     .with_name("frequency")
    ///     .with_list([("daily", Lc::n("Daily")), ("weekly", Lc::n("Weekly"))]);
    /// ```
    pub fn with_list(mut self, list: impl IntoIterator<Item = impl Into<Item>>) -> Self {
        self.items.extend(list.into_iter().map(Into::into));
        self
    }

    /// Establece el valor de la opción marcada.
    ///
    /// Va marcada la opción con ese valor. Se compara sin los espacios de los extremos y
    /// distinguiendo mayúsculas, igual que se guarda el valor de cada opción. Si varias opciones
    /// tienen ese valor, sólo se marca la primera.
    pub fn with_value(mut self, value: impl AsRef<str>) -> Self {
        self.value = Some(value.as_ref().trim().to_owned());
        self
    }

    /// Establece si la selección de alguna opción del grupo es obligatoria.
    ///
    /// El atributo `required` se propaga a todos los botones del grupo para cumplir con la
    /// especificación HTML, y el contenedor lleva `aria-required` para los lectores de pantalla.
    pub fn with_required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Establece si todo el grupo está deshabilitado.
    ///
    /// Cuando está activo, se combina con el estado `disabled` de cada [`Item`].
    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Establece si los botones se muestran en línea horizontalmente.
    ///
    /// Al activar este modo, se añade la clase `form-check-inline` al contenedor de cada opción.
    pub fn with_inline(mut self, inline: bool) -> Self {
        self.inline = inline;
        self
    }

    // **< Field GETTERS >**************************************************************************

    /// Devuelve la posición de la opción marcada: la primera con el valor del grupo.
    ///
    /// Es `None` sin valor o si ninguna opción lo tiene. Sirve, por ejemplo, a los temas que pintan
    /// su propio grupo de botones de opción.
    pub fn checked_index(&self) -> Option<usize> {
        let value = self.value()?;
        self.items()
            .iter()
            .position(|item| item.value().as_deref().unwrap_or("") == value)
    }
}
