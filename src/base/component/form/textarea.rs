//! Definiciones para crear áreas de texto en formularios.

use crate::prelude::*;

/// Componente para crear un **área de texto** de formulario.
///
/// Permite escribir en un área de texto de más de una línea, con una etiqueta opcional y atributos
/// como el número de filas a presentar, longitud mínima (`minlength`) y máxima (`maxlength`), texto
/// indicativo (`placeholder`) o autocompletado (`autocomplete`).
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
///
/// let descripcion = form::Textarea::new()
///     .with_name("description")
///     .with_label(Lc::n("Description"))
///     .with_rows(Some(8))
///     .with_maxlength(Some(500))
///     .with_placeholder(Lc::n("Write here..."))
///     .with_required(true);
/// ```
///
/// Al enviar el formulario el navegador transmite `name=valor`. Un área de texto siempre envía su
/// valor, incluso si está vacía. En el servidor se deserializa como `String`:
///
/// ```rust,ignore
/// #[derive(serde::Deserialize)]
/// struct FormData {
///     description: String, // Siempre presente; cadena vacía si el usuario no escribió nada.
/// }
/// ```
#[derive(AutoDefault, Clone, Debug, Getters)]
pub struct Textarea {
    /// Devuelve identificador, clases CSS, atributos HTML y valores extra del componente.
    props: Props,
    /// Devuelve el nombre del campo.
    name: AttrName,
    /// Devuelve el valor inicial del área de texto.
    value: AttrValue,
    /// Devuelve la etiqueta del campo.
    label: Lc,
    /// Devuelve el texto de ayuda del campo.
    help: Lc,
    /// Devuelve el número de filas visibles del área de texto.
    #[getters(copy)]
    rows: Option<u16>,
    /// Devuelve la longitud mínima permitida en caracteres.
    #[getters(copy)]
    minlength: Option<u16>,
    /// Devuelve la longitud máxima permitida en caracteres.
    #[getters(copy)]
    maxlength: Option<u16>,
    /// Devuelve el texto indicativo del área de texto.
    placeholder: Lc,
    /// Devuelve la configuración de autocompletado del campo (`off` por defecto).
    autocomplete: form::Autocomplete,
    /// Devuelve si el campo recibe el foco automáticamente al cargar la página.
    autofocus: bool,
    /// Devuelve si el campo es de sólo lectura.
    readonly: bool,
    /// Devuelve si el campo es obligatorio.
    required: bool,
    /// Devuelve si el campo está deshabilitado.
    disabled: bool,
}

#[async_trait]
impl Component for Textarea {
    fn new() -> Self {
        Self::default()
    }

    fn id(&self) -> Option<String> {
        self.props.get_id()
    }

    fn setup(&mut self, cx: &mut Context) {
        // Toma el foco del formulario si es su primer campo usable (ver `Form::with_autofocus()`).
        if !self.disabled && !self.readonly && cx.take_form_autofocus() {
            self.autofocus = true;
        }

        if let Some(container_id) = self
            .id()
            .or_else(|| self.name().as_deref().map(|n| util::join!("edit-", n)))
        {
            self.alter_prop(PropsOp::ensure_id(container_id));
        }

        // Clases CSS del contenedor del área de texto.
        self.alter_prop(PropsOp::prepend_classes("form-field form-field-textarea"));
    }

    async fn prepare(&self, cx: &mut Context) -> Result<Markup, ComponentError> {
        let container_id = self.id();
        let textarea_id = container_id
            .as_deref()
            .map(|id| util::join!(id, "-textarea"));
        let help = form::parts::Help::new(self.help(), textarea_id.as_deref());
        let label = form::parts::Label::new(self.label(), textarea_id.as_deref())
            .with_required(*self.required());

        Ok(html! {
            div (self.props().unpack(cx)) {
                (label.render(cx))
                textarea
                    id=[textarea_id.as_deref()]
                    aria-describedby=[help.id()]
                    class="form-control"
                    name=[self.name().as_deref()]
                    rows=[self.rows()]
                    minlength=[self.minlength()]
                    maxlength=[self.maxlength()]
                    placeholder=[self.placeholder().lookup(cx)]
                    autocomplete=(self.autocomplete())
                    autofocus[*self.autofocus()]
                    readonly[*self.readonly()]
                    required[*self.required()]
                    disabled[*self.disabled()]
                {
                    @if let Some(value) = self.value().as_deref() {
                        (value)
                    }
                }
                (help.render(cx))
            }
        })
    }
}

#[builder_impl]
impl Textarea {
    // **< Textarea BUILDER >***********************************************************************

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
    /// Sin él, el valor del campo no se transmite al servidor al enviar el formulario. Para
    /// deserializar el campo en el servidor es recomendable establecer un `name` explícito.
    pub fn with_name(mut self, name: impl AsRef<str>) -> Self {
        self.name.alter_name(name);
        self
    }

    /// Establece el valor inicial del área de texto.
    pub fn with_value(mut self, value: impl AsRef<str>) -> Self {
        self.value.alter_str(value);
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

    /// Establece el número de filas visibles del área de texto.
    ///
    /// Sin valor o pasando `None`, el área muestra su altura predeterminada, dos filas según el
    /// estándar.
    pub fn with_rows(mut self, rows: impl Into<Option<u16>>) -> Self {
        self.rows = rows.into();
        self
    }

    /// Establece la longitud mínima permitida en caracteres.
    pub fn with_minlength(mut self, minlength: impl Into<Option<u16>>) -> Self {
        self.minlength = minlength.into();
        self
    }

    /// Establece la longitud máxima permitida en caracteres.
    pub fn with_maxlength(mut self, maxlength: impl Into<Option<u16>>) -> Self {
        self.maxlength = maxlength.into();
        self
    }

    /// Establece el texto indicativo del área de texto (usa [`Lc::none()`] para quitarlo).
    ///
    /// Este texto aparece en el área de texto y desaparece en cuanto el usuario empieza a escribir.
    /// Al ser texto visible para el usuario se acepta [`Lc`] para poder localizarlo.
    pub fn with_placeholder(mut self, placeholder: Lc) -> Self {
        self.placeholder = placeholder;
        self
    }

    /// Establece la configuración de autocompletado del campo.
    ///
    /// Por defecto es `autocomplete="off"`, que pide al navegador no sugerir ni rellenar el
    /// contenido del área de texto con valores guardados. Para activarlo, se indica el dato que
    /// recoge con los métodos de [`form::Autocomplete`] (p. ej. una dirección postal:
    /// `form::Autocomplete::token(form::AutofillField::StreetAddress)`).
    pub fn with_autocomplete(mut self, autocomplete: form::Autocomplete) -> Self {
        self.autocomplete = autocomplete;
        self
    }

    /// Establece si el campo recibe el foco automáticamente al cargar la página.
    ///
    /// Para dar el foco al primer campo de un formulario, ver
    /// [`Form::with_autofocus()`](Form::with_autofocus).
    pub fn with_autofocus(mut self, autofocus: bool) -> Self {
        self.autofocus = autofocus;
        self
    }

    /// Establece si el campo es de sólo lectura.
    pub fn with_readonly(mut self, readonly: bool) -> Self {
        self.readonly = readonly;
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
}
