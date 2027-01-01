use crate::prelude::*;

use crate::base::component::form;

/// Componente para crear un **formulario**.
///
/// Renderiza un formulario estándar con soporte para los atributos más habituales:
///
/// - `id`: identificador opcional del formulario.
/// - `classes`: clases CSS adicionales (p. ej. utilidades CSS).
/// - `action`: URL/ruta de destino para el envío.
/// - `method`: método usado por el formulario para el envío de los datos (ver [`form::Method`]).
/// - `enctype`: codificación de los datos enviados (ver [`form::Enctype`]); los formularios con
///   archivos necesitan [`form::Enctype::Multipart`].
/// - `accept-charset`: juego de caracteres aceptado (por defecto es `"UTF-8"`).
/// - `novalidate`: el formulario se envía sin que el navegador compruebe sus campos (ver
///   [`Form::with_novalidate()`]).
/// - Foco: el primer campo que se escribe con el teclado lo recibe al cargar la página (ver
///   [`Form::with_autofocus()`]).
/// - `children`: contenido del formulario.
///
/// Con el método `POST`, el formulario empieza con un campo oculto, `pagetop_expected_user`, con el
/// identificador del usuario para el que se pinta (vacío si es anónimo). PageTop lo comprueba al
/// recibir el envío y lo quita antes de llegar al *handler*, para no aceptar lo que se envía desde
/// la página de otro usuario (ver [Páginas de otro
/// usuario](crate::web#páginas-de-otro-usuario) en el módulo `web`). Por eso los formularios que
/// envían con `POST` se crean siempre con `Form`, y un tema que pinte su propio formulario debe
/// conservar ese campo en primer lugar y, si el formulario pide el foco, ofrecerlo a sus campos con
/// [`set_form_autofocus()`](Contextual::set_form_autofocus).
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
///
/// let form_login = Form::new()
///     .with_id("login")
///     .with_action("/login")
///     .with_child(
///         form::input::Field::email()
///             .with_name("email")
///             .with_label(Lc::n("Email"))
///             .with_required(true),
///     )
///     .with_child(
///         form::input::Field::password()
///             .with_name("password")
///             .with_label(Lc::n("Password"))
///             .with_required(true),
///     )
///     .with_child(
///         form::Checkbox::check()
///             .with_name("remember")
///             .with_label(Lc::n("Remember me")),
///     )
///     .with_child(
///         Button::submit(Lc::n("Sign in"))
///     );
/// ```
#[derive(AutoDefault, Clone, Debug, Getters)]
pub struct Form {
    /// Devuelve identificador, clases CSS, atributos HTML y valores extra del componente.
    props: Props,
    /// Devuelve la ruta de destino del formulario.
    action: Route,
    /// Devuelve el método para enviar el formulario.
    method: form::Method,
    /// Devuelve la codificación de los datos enviados por el formulario.
    enctype: form::Enctype,
    /// Devuelve el juego de caracteres aceptado por el formulario.
    #[default(_code = "AttrValue::new(\"UTF-8\")")]
    charset: AttrValue,
    /// Devuelve si el formulario se envía sin que el navegador compruebe sus campos.
    novalidate: bool,
    /// Devuelve si el primer campo del formulario recibe el foco al cargar la página.
    autofocus: bool,
    /// Devuelve la lista de componentes del formulario.
    children: Children,
}

#[async_trait]
impl Component for Form {
    fn new() -> Self {
        Self::default()
    }

    fn id(&self) -> Option<String> {
        self.props.get_id()
    }

    fn setup(&mut self, _cx: &mut Context) {
        self.alter_prop(PropsOp::prepend_classes("form"));
    }

    async fn prepare(&self, cx: &mut Context) -> Result<Markup, ComponentError> {
        let method = match self.method() {
            form::Method::Post => Some("post"),
            form::Method::Get => None,
        };
        let enctype = match self.enctype() {
            form::Enctype::UrlEncoded => None,
            form::Enctype::Multipart => Some("multipart/form-data"),
        };
        // Primer campo, para que llegue en la primera parte de un envío `multipart`.
        let mut buffer = itoa::Buffer::new();
        let expected_user = match (method, cx.current_user().id()) {
            (None, _) => None,
            (Some(_), None) => Some(""),
            (Some(_), Some(id)) => Some(buffer.format(id)),
        };
        // El primer campo que se escribe lo toma en su `setup()` (ver `with_autofocus()`); se quita
        // después aunque no haya ninguno, para que no llegue a un campo de fuera.
        cx.set_form_autofocus(*self.autofocus());
        let children = self.children().render(cx).await;
        cx.set_form_autofocus(false);
        Ok(html! {
            form
                (self.props().unpack(cx))
                action=[self.action().try_resolve(cx)]
                method=[method]
                enctype=[enctype]
                accept-charset=[self.charset().as_deref()]
                novalidate[*self.novalidate()]
            {
                @if let Some(expected_user) = expected_user {
                    input type="hidden" name=(web::expected_user::FIELD) value=(expected_user);
                }
                (children)
            }
        })
    }
}

#[builder_impl]
impl Form {
    // **< Form BUILDER >***************************************************************************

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

    /// Establece la ruta de destino del formulario.
    ///
    /// Acepta un literal, un `String`, o una [`Route`] explícita construida con [`Route::with()`]
    /// para rutas que dependan del contexto de renderizado.
    pub fn with_action(mut self, action: impl Into<Route>) -> Self {
        self.action = action.into();
        self
    }

    /// Establece el método para enviar el formulario.
    ///
    /// - `GET`: el atributo `method` se omite.
    /// - `POST`: se establece `method="post"`.
    pub fn with_method(mut self, method: form::Method) -> Self {
        self.method = method;
        self
    }

    /// Establece la codificación de los datos enviados por el formulario.
    ///
    /// - `UrlEncoded`: el atributo `enctype` se omite (por defecto).
    /// - `Multipart`: se establece `enctype="multipart/form-data"`, necesario para subir archivos.
    pub fn with_enctype(mut self, enctype: form::Enctype) -> Self {
        self.enctype = enctype;
        self
    }

    /// Establece el juego de caracteres aceptado por el formulario.
    ///
    /// Por defecto se utiliza `"UTF-8"`.
    pub fn with_charset(mut self, charset: impl AsRef<str>) -> Self {
        self.charset.alter_str(charset);
        self
    }

    /// Establece si el formulario se envía sin que el navegador compruebe sus campos.
    ///
    /// Por defecto, el navegador no envía un formulario con algún campo que no cumple lo que pide
    /// (un campo obligatorio vacío, una longitud, un formato con
    /// [`with_pattern()`](form::input::Field::with_pattern), un correo o una URL mal escritos):
    /// lleva el foco al primero que falla y muestra un mensaje junto a él. Con `true` se pinta el
    /// atributo `novalidate` y el formulario se envía tal cual: sólo lo comprueba el servidor, que
    /// debe hacerlo siempre, y su respuesta dice qué falla. El tema puede seguir destacando los
    /// campos que no cumplen tras cambiarlos y salir de ellos (Basic y Bootsier lo hacen).
    ///
    /// Para no comprobarlos sólo al pulsar uno de los botones, como uno que guarda un borrador,
    /// está [`Button::with_novalidate()`].
    pub fn with_novalidate(mut self, novalidate: bool) -> Self {
        self.novalidate = novalidate;
        self
    }

    /// Establece si el primer campo del formulario recibe el foco al cargar la página.
    ///
    /// Con `true`, el primer campo que se escribe con el teclado y se puede usar (ni desactivado ni
    /// de sólo lectura), esté donde esté dentro del formulario (en un [`Grid`], en un
    /// [`form::Fieldset`]...), se pinta con el atributo `autofocus`, sin JavaScript. Son de este
    /// tipo [`form::input::Field`], [`form::Textarea`], [`form::date::Field`], [`form::Number`] y
    /// [`form::select::Autocomplete`], que con
    /// [`with_open_on_focus()`](form::select::Autocomplete::with_open_on_focus) despliega además
    /// sus opciones al cargar la página. Un campo propio lo toma igual, con
    /// [`take_form_autofocus()`](Contextual::take_form_autofocus), y un formulario propio lo
    /// ofrece a sus campos con [`set_form_autofocus()`](Contextual::set_form_autofocus).
    ///
    /// Los demás (una lista, una casilla, un archivo...) nunca lo reciben: no se escriben, y en una
    /// lista o una casilla una tecla pulsada sin mirar cambiaría su valor. El foco pasa al
    /// siguiente campo que se escribe. Si el formulario empieza por uno de ellos, quizá no convenga
    /// pedirlo: el foco dejaría atrás los primeros campos, y el navegador desplazaría la página si
    /// el que lo recibe queda lejos.
    ///
    /// Es para los formularios que se rellenan desde el principio, como un alta, y lo decide quien
    /// lo construye: no conviene al editar, donde se suele cambiar un solo campo y el foco en el
    /// primero desplazaría la página o podría abrir el teclado de un móvil, ni al volver a
    /// mostrarlo con errores, cuando hay que leer antes los mensajes. Por defecto es `false`.
    ///
    /// Cada formulario resuelve su foco por separado, y un campo con su propio
    /// `with_autofocus(true)` lo recibe igualmente. Si en la página quedan varios campos con
    /// `autofocus` (dos formularios que lo piden, o uno y un campo con el suyo), el navegador da el
    /// foco al primero que se puede enfocar.
    ///
    /// Un campo dentro de un [`form::Fieldset`] desactivado no está desactivado por sí mismo: si es
    /// el primero, toma el foco y el navegador lo salta. Ningún otro campo del formulario lo
    /// recibe, aunque sí otro `autofocus` que haya después en la página.
    ///
    /// # Ejemplo
    ///
    /// ```rust,no_run
    /// # use pagetop::prelude::*;
    /// # let errors: Vec<Lc> = Vec::new();
    /// let form = Form::new()
    ///     .with_action("/notes/new")
    ///     // El alta de una nota empieza en el título, salvo si vuelve con errores.
    ///     .with_autofocus(errors.is_empty())
    ///     .with_child(form::input::Field::text().with_name("title").with_label(Lc::n("Title")))
    ///     .with_child(form::Textarea::new().with_name("body").with_label(Lc::n("Text")))
    ///     .with_child(Button::submit(Lc::n("Save")));
    /// ```
    pub fn with_autofocus(mut self, autofocus: bool) -> Self {
        self.autofocus = autofocus;
        self
    }

    /// Añade un nuevo componente al formulario o modifica la lista de componentes (`children`) con
    /// una operación [`ChildOp`].
    pub fn with_child(mut self, op: impl Into<ChildOp>) -> Self {
        self.children.alter_child(op.into());
        self
    }
}
