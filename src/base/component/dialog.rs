use crate::prelude::*;

/// Componente para crear un **diálogo modal**.
///
/// Renderiza un cuadro de diálogo con cabecera (título opcional más el botón de cierre), cuerpo y
/// un pie opcional para botones de acción (`Ok`, `Cancelar`, u otros botones personalizados).
///
/// Sin cuerpo ni pie, el componente **no se renderiza**.
///
/// Cualquier [`Button`] que deba abrir o cerrar el diálogo debe usar el siguiente vocabulario de
/// atributos `data-dialog-*`:
///
/// - `data-dialog-toggle="modal"` más `data-dialog-target="#id"` en el `Button` que abre el
///   diálogo.
/// - `data-dialog-dismiss="modal"` en cualquier `Button` que deba cerrarlo (el botón de cierre de
///   la cabecera ya lo lleva). [`Button::dismiss()`] crea el botón «Cancelar» habitual con ese
///   atributo, y se puede añadir a cualquier otro que deba cerrar el diálogo al pulsarlo.
///
/// Sólo en los componentes `Button` **podrán renombrarse automáticamente estos atributos al
/// vocabulario propio de cada tema**; cualquier otro elemento deberá usar directamente el nombre
/// final que el tema en cuestión espera, perdiendo así la portabilidad entre temas que sí tiene un
/// `Button`.
///
/// Para cerrarlo sin un botón, cualquier elemento de su interior puede lanzar el evento JavaScript
/// `dialog:close` con `bubbles: true`, que cada tema atiende con su propio mecanismo. Es lo que
/// hace, por ejemplo, la respuesta de un formulario del diálogo que se guarda sin recargar la
/// página (con HTMX, en la cabecera `HX-Trigger`), para cerrarlo sólo si se guardó.
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
///
/// let dialog = Dialog::new()
///     .with_id("confirm-delete")
///     .with_title(Lc::n("Delete record"))
///     .with_child(
///         Html::with(|_| html! { p { "Are you sure you want to delete this record?" } })
///     )
///     .with_footer(Button::dismiss())
///     .with_footer(
///         Button::delete()
///             .with_prop(PropsOp::set("hx-post", "/items/1/delete"))
///             .with_prop(PropsOp::set("data-dialog-dismiss", "modal")),
///     );
///
/// let opener = Button::delete()
///     .with_prop(PropsOp::set("data-dialog-toggle", "modal"))
///     .with_prop(PropsOp::set("data-dialog-target", "#confirm-delete"));
/// ```
#[derive(AutoDefault, Clone, Debug, Getters)]
pub struct Dialog {
    /// Devuelve identificador, clases CSS, atributos HTML y valores extra del componente.
    props: Props,
    /// Devuelve el título del diálogo.
    title: Lc,
    /// Devuelve la lista de componentes (`children`) del cuerpo del diálogo.
    body: Children,
    /// Devuelve la lista de componentes (`children`) del pie del diálogo.
    footer: Children,
}

#[async_trait]
impl Component for Dialog {
    fn new() -> Self {
        Self::default()
    }

    fn id(&self) -> Option<String> {
        self.props.get_id()
    }

    fn setup(&mut self, cx: &mut Context) {
        // Asegura que el diálogo tiene un identificador único con el que abrirlo.
        self.alter_prop(PropsOp::ensure_id(cx.build_id::<Self>(1)));
        self.alter_prop(PropsOp::prepend_classes("dialog"));
    }

    async fn prepare(&self, cx: &mut Context) -> Result<Markup, ComponentError> {
        let body = self.body().render(cx).await;
        let footer = self.footer().render(cx).await;
        if body.is_empty() && footer.is_empty() {
            return Ok(html! {});
        }

        let title = self.title().markup(cx);
        // `setup()` garantiza que habrá un `id` antes de renderizar. Sin título no hay elemento
        // que etiquete el diálogo, así que `aria-labelledby` se omite en vez de apuntar a un `id`
        // inexistente.
        let id_label = (!title.is_empty()).then(|| util::join!(self.id().unwrap(), "-label"));

        Ok(html! {
            dialog (self.props().unpack(cx)) aria-labelledby=[id_label.as_deref()] {
                div class="dialog-header" {
                    @if let Some(id_label) = &id_label {
                        h2 id=(id_label) class="dialog-title" { (title) }
                    }
                    button
                        type="button"
                        class="dialog-close"
                        data-dialog-dismiss="modal"
                        aria-label=[Self::close_label().lookup(cx)]
                    {}
                }
                div class="dialog-body" { (body) }
                @if !footer.is_empty() {
                    div class="dialog-footer" { (footer) }
                }
            }
        })
    }
}

#[builder_impl]
impl Dialog {
    // **< Dialog BUILDER >*************************************************************************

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

    /// Establece el título del diálogo.
    pub fn with_title(mut self, title: Lc) -> Self {
        self.title = title;
        self
    }

    /// Añade un nuevo componente al cuerpo del diálogo o modifica la lista de componentes
    /// (`children`) del cuerpo con una operación [`ChildOp`].
    pub fn with_child(mut self, op: impl Into<ChildOp>) -> Self {
        self.body.alter_child(op.into());
        self
    }

    /// Añade un nuevo componente al pie del diálogo (normalmente un [`Button`]) o modifica la
    /// lista de componentes (`children`) del pie con una operación [`ChildOp`].
    ///
    /// El pie ya se maqueta en fila y alineado a la derecha por su propia clase CSS
    /// (`dialog-footer`); no requiere ninguna configuración adicional para alinear los botones.
    pub fn with_footer(mut self, op: impl Into<ChildOp>) -> Self {
        self.footer.alter_child(op.into());
        self
    }

    // **< Dialog GETTERS >*************************************************************************

    /// Devuelve el texto del botón de cierre para los lectores de pantalla.
    ///
    /// Usa la clave `dialog_close`. Sirve a los temas que pintan su propio diálogo, para que su
    /// botón de cierre diga lo mismo.
    pub fn close_label() -> Lc {
        t!("dialog_close")
    }
}
