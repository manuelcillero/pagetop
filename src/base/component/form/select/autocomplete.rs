use crate::prelude::*;

// Sufijo del nombre del campo con el texto escrito; el nombre del campo, sin sufijo, es el del
// valor de la opción elegida.
const TEXT_SUFFIX: &str = "_text";

/// Componente para crear un **campo de texto con sugerencias** de una lista.
///
/// Es un campo de texto de una línea que, mientras se escribe, despliega debajo las opciones que
/// empiezan por lo escrito, por orden alfabético y sin distinguir mayúsculas ni tildes («alca»
/// encuentra «Alcalá»), o que lo tienen al principio de una palabra o en cualquier parte (ver
/// [`with_match()`](Self::with_match)). Se eligen como en un desplegable, con las flechas e
/// `Intro` o con el ratón, y cada opción tiene su valor, el que se guarda (un código), y su texto,
/// el que se ve. Con un mínimo de 3 caracteres y un máximo de 5 opciones, en un campo de ciudades:
///
/// | Lo que se escribe | Lo que se despliega                                            |
/// |-------------------|----------------------------------------------------------------|
/// | `Al`              | nada, faltan caracteres                                        |
/// | `alc`             | «Alcalá de Henares», «Alcobendas», «Alcorcón»                  |
/// | `san`             | las 5 primeras que empiezan por «San», y que hay más           |
/// | `xyz`             | que no hay coincidencias (`autocomplete_no_match`)             |
///
/// Las opciones se añaden con [`with_item()`](Self::with_item), o varias a la vez con
/// [`with_list()`](Self::with_list). Si son muchas, mejor buscarlas en el servidor (ver
/// [`with_external_search()`](Self::with_external_search)).
/// [`with_min_chars()`](Self::with_min_chars) fija desde cuántos caracteres se despliegan (1 por
/// defecto) y [`with_max_options()`](Self::with_max_options), cuántas se muestran como mucho (10
/// por defecto); si hay más, la lista lo dice y pide seguir escribiendo (`autocomplete_more`).
///
/// Con pocas opciones conocidas de antemano, el campo puede comportarse como un desplegable que
/// se elige sólo con el teclado: con [`with_min_chars(0)`](Self::with_min_chars),
/// [`with_open_on_focus()`](Self::with_open_on_focus) y
/// [`with_auto_highlight()`](Self::with_auto_highlight), al entrar en el campo vacío se despliegan
/// todas con la primera resaltada, y basta `Intro` para elegirla (o las flechas para elegir otra).
///
/// # Cómo se compara
///
/// Sin distinguir mayúsculas, tildes ni otras marcas, en cualquier alfabeto; algunas letras que no
/// llevan una marca aparte, como «ł» o «ß», se buscan con las que se teclean en su lugar, y todo lo
/// que no es una letra o una cifra sólo separa palabras (ver [`util::search_key()`]):
///
/// | Lo escrito           | Encuentra                   |
/// |----------------------|-----------------------------|
/// | `avila` o `ÁVILA`    | «Ávila»                     |
/// | `lodz`               | «Łódź»                      |
/// | `giessen`            | «Gießen»                    |
/// | `l hospitalet`       | «L'Hospitalet de Llobregat» |
/// | `escaldes engordany` | «Escaldes-Engordany»        |
///
/// Las opciones que se buscan en el servidor las elige la aplicación: comparando con
/// [`util::search_key()`] encuentra lo mismo que el campo.
///
/// # Lo que se envía
///
/// Dos campos: el valor de la opción elegida, con el nombre del campo, y el texto escrito, con el
/// nombre seguido de `_text`. Con `with_name("city")`:
///
/// | Lo que hace el usuario                             | `city`  | `city_text`  |
/// |----------------------------------------------------|---------|--------------|
/// | Elige «Alcorcón»                                   | `28007` | `Alcorcón`   |
/// | Escribe «Villanueva», que no está, con texto libre | vacío   | `Villanueva` |
/// | Lo deja en blanco                                  | vacío   | vacío        |
///
/// El valor no se separa de su texto: si se cambia el texto de la opción elegida, su valor se borra
/// hasta que se elija otra o se vuelva a ella. Sin texto libre, un texto escrito que no es el de
/// ninguna opción no se envía (ver
/// [Al salir del campo sin elegir](#al-salir-del-campo-sin-elegir)).
///
/// # Al salir del campo sin elegir
///
/// Como en un desplegable, el valor sale siempre de una opción de la lista. Si lo escrito es el
/// texto de una opción, comparado como al buscar, se elige ésa (con texto libre, si tiene también
/// sus signos; ver más abajo); si no, depende de lo que quede en la lista con lo escrito. Con las
/// opciones «Alcalá de Henares», «Alcobendas» y «Alcorcón», y «Alcorcón» elegida antes de escribir:
///
/// | Lo escrito   | Por defecto         | Con `with_free_text()`  |
/// |--------------|---------------------|-------------------------|
/// | `alcobendas` | elige «Alcobendas»  | elige «Alcobendas»      |
/// | `alcob`      | elige «Alcobendas»  | `alcob`, sin valor      |
/// | `alc`        | vuelve a «Alcorcón» | `alc`, sin valor        |
/// | `Villanueva` | vuelve a «Alcorcón» | `Villanueva`, sin valor |
///
/// - **Por defecto**, si sólo queda una opción en la lista, se elige ésa: lo escrito sólo puede ser
///   ella. Si quedan varias o ninguna, el campo vuelve a lo que tenía antes de escribir (o se queda
///   vacío, si no tenía nada) y lo escrito se descarta.
/// - **Con [`with_free_text()`](Self::with_free_text)**, lo escrito vale tal cual: se envía el
///   texto sin valor, para que quien recibe el formulario lo dé de alta.
///
/// Los signos, que al buscar no cuentan, deciden entre las opciones con el mismo texto: con
/// «Planta 1» y «Planta -1», `planta -1` elige la segunda. Y con texto libre, lo escrito sólo es
/// una opción si tiene también sus signos (ver [`util::fold_key()`]): con «Planta 1» como única
/// opción, `Planta -1` vale tal cual, sin valor; sin texto libre, sólo puede ser ella, y se elige.
///
/// Con texto libre se puede corregir cómo está escrito el texto que ya tenía el campo, si el valor
/// de la opción es su propio texto: con «sotano» elegida, `Sótano` vale tal cual, sin valor. Si el
/// campo no la tenía, `Sótano` elige «sotano», y basta escribirlo otra vez para corregirla. Con
/// otro valor (un código), se elige siempre la opción, para no perderlo.
///
/// Si lo escrito es el texto de varias opciones, también con sus signos, el campo vuelve a lo que
/// tenía, también con texto libre: hay que elegir una de ellas. Si es el de una deshabilitada, no
/// se elige: vale como texto libre o, si no, el campo vuelve a lo que tenía. Igual con sólo signos
/// (`--`), que no se buscan.
///
/// `Intro` sin una opción resaltada resuelve lo escrito igual, antes de enviar el formulario, salvo
/// cuando el campo volvería a lo que tenía: entonces despliega las opciones que quedan y no envía
/// el formulario, para que se elija una.
///
/// # Alta de una opción
///
/// Con [`with_create()`](Self::with_create), la lista termina siempre con una opción más, la del
/// alta, con el texto del botón indicado («Nueva ciudad»), también cuando lo escrito no encuentra
/// ninguna. Elegirla pulsa el botón, que normalmente abre un [`Dialog`] con el formulario de alta;
/// al guardarse, pone en el campo el valor nuevo (ver [Desde JavaScript](#desde-javascript)). Al
/// salir del campo no se pulsa nunca: lo escrito se resuelve como en la tabla anterior.
///
/// # Sin JavaScript
///
/// El campo funciona como un campo de texto en el que el navegador sugiere las opciones a su manera
/// (con un `<datalist>`), y sólo llega el texto: el campo del valor no se envía, tampoco el de la
/// opción elegida al mostrarlo, que podría no ser la del texto (sí en un campo de sólo lectura,
/// cuyo texto no cambia). Por eso, y porque el navegador puede enviar cualquier valor, quien recibe
/// el formulario debe comprobarlo siempre: el valor, que existe y se puede elegir; sin valor, el
/// texto, buscándolo entre las opciones o dándolo de alta.
///
/// # Desde JavaScript
///
/// El campo no depende de ninguna librería, y dos eventos lo conectan con quien quiera:
///
/// - `autocomplete:search`, que lanza el campo cuando hay que buscar sus opciones fuera (ver
///   [`with_external_search()`](Self::with_external_search)), con el texto en `detail.text`.
/// - `autocomplete:select`, que el campo atiende para tomar un valor y su texto (`detail.value` y
///   `detail.text`). Se lanza con `bubbles: true` en el propio campo o en cualquier otro elemento,
///   con el `id` del campo de texto en `detail.input` (ver [`input_id()`](Self::input_id)), como
///   hace la respuesta de un alta en un diálogo.
///
/// El script del campo se carga siempre, también con el campo desactivado o de sólo lectura, para
/// que funcione el campo habilitado que lo sustituya después en un fragmento (al completar otro
/// campo, por ejemplo). Un campo que llega en un fragmento a una página que no tenía ninguno se
/// queda sin él.
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
///
/// let fruit = form::select::Autocomplete::new()
///     .with_name("fruit")
///     .with_label(Lc::n("Fruit"))
///     .with_list([
///         ("apple", Lc::n("Apple")),
///         ("apricot", Lc::n("Apricot")),
///         ("banana", Lc::n("Banana")),
///     ])
///     .with_value("apricot")
///     .with_required(true);
/// ```
///
/// En el servidor se deserializan los dos campos como `String`, vacíos si no llegan (sin
/// JavaScript no llega el valor, salvo de sólo lectura, y con el campo deshabilitado, ninguno de
/// los dos):
///
/// ```rust,ignore
/// #[derive(AutoDefault, serde::Deserialize)]
/// #[serde(default)]
/// struct FormData {
///     fruit: String,      // Valor de la opción elegida; vacío si no se eligió ninguna.
///     fruit_text: String, // Texto escrito; vacío si el usuario no escribió nada.
/// }
/// ```
#[derive(AutoDefault, Clone, Debug, Getters)]
pub struct Autocomplete {
    /// Devuelve identificador, clases CSS, atributos HTML y valores extra del componente.
    props: Props,
    /// Devuelve el nombre del campo.
    name: AttrName,
    /// Devuelve el valor de la opción elegida al mostrar el campo.
    value: AttrValue,
    /// Devuelve el texto que se muestra en el campo, si no es el de la opción elegida.
    text: AttrValue,
    /// Devuelve la etiqueta del campo.
    label: Lc,
    /// Devuelve el texto de ayuda del campo.
    help: Lc,
    /// Devuelve el aviso del campo.
    warning: Lc,
    /// Devuelve el texto indicativo del campo.
    placeholder: Lc,
    /// Devuelve la longitud mínima permitida en caracteres.
    #[getters(copy)]
    minlength: Option<u16>,
    /// Devuelve la longitud máxima permitida en caracteres.
    #[getters(copy)]
    maxlength: Option<u16>,
    /// Devuelve la sugerencia de teclado virtual para el campo.
    #[getters(copy)]
    inputmode: Option<form::input::Mode>,
    /// Devuelve si el campo recibe el foco automáticamente al cargar la página.
    autofocus: bool,
    /// Devuelve si el campo es de sólo lectura.
    readonly: bool,
    /// Devuelve si el campo es obligatorio.
    required: bool,
    /// Devuelve si el campo está deshabilitado.
    disabled: bool,
    /// Devuelve las opciones de la lista.
    items: Vec<form::select::Item>,
    /// Devuelve desde cuántos caracteres escritos se despliegan las opciones.
    #[default(1)]
    #[getters(copy)]
    min_chars: u16,
    /// Devuelve cuántas opciones se muestran como mucho.
    #[default(10)]
    #[getters(copy)]
    max_options: u16,
    /// Devuelve si las opciones se despliegan al entrar en el campo.
    open_on_focus: bool,
    /// Devuelve si se resalta la primera opción al desplegarse.
    auto_highlight: bool,
    /// Devuelve dónde se busca lo escrito en el texto de las opciones.
    #[getters(copy)]
    matching: form::select::Match,
    /// Devuelve si se admite un texto que no es el de ninguna opción.
    free_text: bool,
    /// Devuelve el botón del alta, que pulsa la última opción de la lista.
    create: Embed<Button>,
    /// Devuelve si las opciones se buscan fuera del campo.
    external_search: bool,
    /// Devuelve cuánto se espera la respuesta de una búsqueda fuera del campo.
    #[default(Duration::seconds(5))]
    #[getters(copy)]
    search_timeout: Duration,
}

#[async_trait]
impl Component for Autocomplete {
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

        if let Some(container_id) = self.container_id() {
            self.alter_prop(PropsOp::ensure_id(container_id));
        }
        self.alter_prop(PropsOp::prepend_classes(
            "form-field form-field-autocomplete",
        ));
        if !self.warning().is_none() {
            self.alter_prop(PropsOp::add_classes("form-field-warning"));
        }
    }

    async fn prepare(&self, cx: &mut Context) -> Result<Markup, ComponentError> {
        let container_id = self.id();
        let input_id = container_id.as_deref().map(|id| util::join!(id, "-input"));
        let options_id = container_id
            .as_deref()
            .map(|id| util::join!(id, "-options"));
        let list_id = container_id.as_deref().map(|id| util::join!(id, "-list"));
        let help = form::parts::Help::new(self.help(), input_id.as_deref());
        let warning = form::parts::Warning::new(self.warning(), input_id.as_deref());
        let label = form::parts::Label::new(self.label(), input_id.as_deref())
            .with_required(*self.required());
        // El texto de ayuda y el aviso describen el campo, en ese orden.
        let described_by = util::join_pair!(
            help.id().unwrap_or_default(),
            " ",
            warning.id().unwrap_or_default()
        );
        let notice = warning.render(cx).await;
        let text_name = self
            .name()
            .as_deref()
            .map(|name| util::join!(name, TEXT_SUFFIX));

        // El texto del campo: el indicado o, si no, el de la opción elegida.
        let value = self.value().as_deref();
        let text = match self.text().as_deref() {
            Some(text) => Some(text.to_owned()),
            None => value.and_then(|value| {
                self.items()
                    .iter()
                    .find(|item| item.value().as_deref() == Some(value))
                    .and_then(|item| item.label().lookup(cx))
            }),
        };
        // Un valor sin texto no se envía: el campo se vería vacío y guardaría la opción anterior.
        let value = value.filter(|_| text.is_some());

        // Sin poder escribir en el campo no hace falta la opción del alta. El script se carga
        // igual, para el campo habilitado que pueda sustituir a éste más tarde.
        let interactive = !*self.disabled() && !*self.readonly();
        let external = *self.external_search();
        let create = if interactive {
            self.create().render(cx).await
        } else {
            html! {}
        };
        cx.alter_assets(
            JavaScript::defer("/pagetop/js/autocomplete.min.js").with_version(PAGETOP_VERSION),
        );

        Ok(html! {
            div
                (self.props().unpack(cx))
                data-min-chars=(self.min_chars())
                data-max-options=(self.max_options())
                data-open-on-focus[*self.open_on_focus()]
                data-auto-highlight[*self.auto_highlight()]
                data-match=(self.matching())
                data-free-text[*self.free_text()]
                data-external-search[external]
                data-search-timeout=[external.then(|| self.search_timeout().num_milliseconds())]
                data-no-match=[t!("autocomplete_no_match").lookup(cx)]
                data-more=[t!("autocomplete_more").lookup(cx)]
                // Sólo con el alta sin texto libre: lo escrito se queda sin valer hasta guardarla.
                data-invalid=[
                    (!create.is_empty() && !*self.free_text())
                        .then(|| t!("autocomplete_invalid").lookup(cx))
                        .flatten()
                ]
                data-unavailable=[
                    external
                        .then(|| t!("autocomplete_unavailable").lookup(cx))
                        .flatten()
                ]
            {
                (label.render(cx))
                // Sin `autocomplete="off"`, el navegador mostraría su propia lista de valores ya
                // escritos encima de la del campo.
                input
                    type="text"
                    id=[input_id.as_deref()]
                    aria-describedby=[util::non_blank(&described_by)]
                    class="form-control"
                    name=[text_name.as_deref()]
                    value=[text.as_deref()]
                    list=[options_id.as_deref()]
                    minlength=[self.minlength()]
                    maxlength=[self.maxlength()]
                    placeholder=[self.placeholder().lookup(cx)]
                    inputmode=[self.inputmode()]
                    autocomplete="off"
                    autofocus[*self.autofocus()]
                    readonly[*self.readonly()]
                    required[*self.required()]
                    disabled[*self.disabled()];
                // Si se puede escribir en el campo, el valor sólo lo envía el script, que lo borra
                // al cambiar el texto: sin él, se enviaría el valor inicial con cualquier texto.
                // Sin `autocomplete="off"`, Firefox le devolvería al recargar la página el valor
                // que tenía, pero al campo de texto no.
                input
                    type="hidden"
                    name=[self.name().as_deref()]
                    value=[value]
                    autocomplete="off"
                    disabled[*self.disabled() || interactive];
                (datalist(options_id.as_deref(), self.items(), cx))
                @if interactive {
                    div class="autocomplete-popup" hidden {
                        ul id=[list_id.as_deref()] class="autocomplete-list" role="listbox" {}
                        div class="autocomplete-message" aria-hidden="true" {}
                    }
                    span class="autocomplete-status visually-hidden" role="status" {}
                    @if !create.is_empty() {
                        div class="autocomplete-create" hidden { (create) }
                    }
                }
                (help.render(cx))
                (notice)
            }
        })
    }
}

#[builder_impl]
impl Autocomplete {
    // **< Autocomplete BUILDER >*******************************************************************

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
    /// Es el nombre con el que se envía el valor de la opción elegida; el texto escrito se envía
    /// con el mismo nombre seguido de `_text`. Sin nombre, no se envía ninguno de los dos.
    pub fn with_name(mut self, name: impl AsRef<str>) -> Self {
        self.name.alter_name(name);
        self
    }

    /// Establece el valor de la opción elegida al mostrar el campo.
    ///
    /// El campo muestra el texto de la opción con ese valor. Sin una opción con ese valor ni un
    /// texto ([`with_text()`](Self::with_text)), el campo se ve vacío y no envía el valor.
    pub fn with_value(mut self, value: impl AsRef<str>) -> Self {
        self.value.alter_str(value);
        self
    }

    /// Establece el texto que se muestra en el campo.
    ///
    /// Sólo hace falta si no es el de la opción elegida: un texto que no está en la lista (al
    /// volver a mostrar el formulario con un error) o el de una opción que no se ha añadido, como
    /// la elegida en un campo que busca sus opciones en el servidor.
    pub fn with_text(mut self, text: impl AsRef<str>) -> Self {
        self.text.alter_str(text);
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
    /// Dice algo que conviene saber del valor con el que se muestra el campo sin impedir enviarlo,
    /// como que la opción elegida ya no está activa. Se muestra debajo del campo, tras el texto de
    /// ayuda, con un icono, y el tema destaca también el campo ([`form::parts::Warning`]). No
    /// desaparece si se elige otra opción antes de enviar el formulario.
    pub fn with_warning(mut self, warning: Lc) -> Self {
        self.warning = warning;
        self
    }

    /// Establece el texto indicativo del campo (usa [`Lc::none()`] para quitarlo).
    pub fn with_placeholder(mut self, placeholder: Lc) -> Self {
        self.placeholder = placeholder;
        self
    }

    /// Establece la longitud mínima del texto en caracteres (`None` para no imponer mínimo).
    pub fn with_minlength(mut self, minlength: impl Into<Option<u16>>) -> Self {
        self.minlength = minlength.into();
        self
    }

    /// Establece la longitud máxima del texto en caracteres (`None` para no imponer límite).
    pub fn with_maxlength(mut self, maxlength: impl Into<Option<u16>>) -> Self {
        self.maxlength = maxlength.into();
        self
    }

    /// Establece el modo de entrada sugerido para el teclado virtual en dispositivos móviles.
    pub fn with_inputmode(mut self, inputmode: impl Into<Option<form::input::Mode>>) -> Self {
        self.inputmode = inputmode.into();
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
    ///
    /// Exige un texto; que sea el de una opción lo exige el campo salvo con
    /// [`with_free_text()`](Self::with_free_text).
    pub fn with_required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Establece si el campo está deshabilitado. Deshabilitado, no envía nada.
    pub fn with_disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Añade una opción a la lista, con su valor y su texto.
    ///
    /// El orden da igual: se muestran por orden alfabético del texto, según el idioma de la página
    /// (con [`with_match()`](Self::with_match), primero las que empiezan por lo escrito).
    /// Una opción deshabilitada se muestra, pero no se puede elegir. La opción puede ser también
    /// una tupla `(valor, texto)`.
    pub fn with_item(mut self, item: impl Into<form::select::Item>) -> Self {
        self.items.push(item.into());
        self
    }

    /// Añade varias opciones a la lista.
    ///
    /// Recibe tuplas `(valor, texto)` u opciones [`form::select::Item`], pero una lista no mezcla
    /// las dos formas. Una opción deshabilitada tiene que ser un [`form::select::Item`]: va en una
    /// lista de ellos o, si la lista es de tuplas, aparte, con [`with_item()`](Self::with_item).
    ///
    /// ```rust,no_run
    /// # use pagetop::prelude::*;
    /// let fruit = form::select::Autocomplete::new()
    ///     .with_name("fruit")
    ///     .with_list([
    ///         ("apple", Lc::n("Apple")),
    ///         ("apricot", Lc::n("Apricot")),
    ///         ("banana", Lc::n("Banana")),
    ///     ]);
    /// ```
    pub fn with_list(
        mut self,
        list: impl IntoIterator<Item = impl Into<form::select::Item>>,
    ) -> Self {
        self.items.extend(list.into_iter().map(Into::into));
        self
    }

    /// Establece desde cuántos caracteres se despliegan las opciones (1 por defecto).
    ///
    /// Con 0, se despliegan también con el campo vacío, al pulsar la flecha abajo, al borrar lo
    /// escrito o, con [`with_open_on_focus()`](Self::with_open_on_focus), al entrar en el campo.
    pub fn with_min_chars(mut self, min_chars: u16) -> Self {
        self.min_chars = min_chars;
        self
    }

    /// Establece cuántas opciones se muestran como mucho (10 por defecto; al menos 1).
    pub fn with_max_options(mut self, max_options: u16) -> Self {
        self.max_options = max_options.max(1);
        self
    }

    /// Establece si las opciones se despliegan al entrar en el campo.
    ///
    /// Sólo si el campo no tiene una opción elegida, y con lo escrito, si llega a
    /// [`with_min_chars()`](Self::with_min_chars): con el campo vacío, sólo con 0. No al volver de
    /// otra ventana. Si el campo recibe el foco al cargar la página (con
    /// [`with_autofocus()`](Self::with_autofocus) o
    /// [`Form::with_autofocus()`](Form::with_autofocus)), también entonces.
    pub fn with_open_on_focus(mut self, open_on_focus: bool) -> Self {
        self.open_on_focus = open_on_focus;
        self
    }

    /// Establece si se resalta la primera opción al desplegarse, para elegirla con `Intro`.
    ///
    /// Se resalta la primera que se puede elegir, también la del alta (ver
    /// [`with_create()`](Self::with_create)) si es la única. Con
    /// [`with_free_text()`](Self::with_free_text), `Intro` elige entonces la opción resaltada en
    /// lugar de dejar lo escrito, que sólo vale como texto libre al salir del campo o si no queda
    /// ninguna opción (tampoco la del alta).
    pub fn with_auto_highlight(mut self, auto_highlight: bool) -> Self {
        self.auto_highlight = auto_highlight;
        self
    }

    /// Establece dónde se busca lo escrito en el texto de las opciones.
    ///
    /// Por defecto, desde el principio del texto ([`form::select::Match::Prefix`]); también puede
    /// ser desde el principio de cualquier palabra o en cualquier parte. Sólo para las opciones del
    /// propio campo: las que se buscan fuera (ver
    /// [`with_external_search()`](Self::with_external_search)) llegan ya filtradas.
    pub fn with_match(mut self, matching: form::select::Match) -> Self {
        self.matching = matching;
        self
    }

    /// Establece si se admite un texto que no es el de ninguna opción.
    ///
    /// Se envía entonces el texto sin valor, para darlo de alta al recibir el formulario.
    pub fn with_free_text(mut self, free_text: bool) -> Self {
        self.free_text = free_text;
        self
    }

    /// Establece el botón del alta, que pulsa la última opción de la lista.
    ///
    /// La lista termina siempre con una opción más con el texto del botón (ver
    /// [Alta de una opción](#alta-de-una-opción)), y elegirla, con `Intro` o con el ratón, pulsa el
    /// botón. Normalmente abre un [`Dialog`] con el formulario de alta (con el vocabulario
    /// `data-dialog-*`), que puede cargar con el texto escrito, el valor del campo con el `id` de
    /// [`input_id()`](Self::input_id). El botón no se ve, y si no se pinta (p. ej. por el acceso de
    /// su ruta), la lista no tiene esa opción. Debe ser uno que no envíe el formulario, como
    /// [`Button::plain()`].
    ///
    /// Al guardar el alta, el evento `autocomplete:select` pone en el campo el valor nuevo (ver
    /// [Desde JavaScript](#desde-javascript)). Hasta entonces, la opción elegida se queda, por si
    /// se cancela; sin ninguna, lo escrito se queda y, sin
    /// [`with_free_text()`](Self::with_free_text), el campo no es válido (`autocomplete_invalid`):
    /// el formulario no se envía. El diálogo devuelve el foco al campo al cerrarse.
    pub fn with_create(mut self, button: impl Into<Option<Button>>) -> Self {
        self.create.alter_component(button);
        self
    }

    /// Establece si las opciones se buscan fuera del campo, normalmente en el servidor.
    ///
    /// El campo deja entonces de filtrarlas: lanza el evento `autocomplete:search` con el texto
    /// escrito (`detail.text`) cuando hay que buscarlas, y muestra, en el orden en que llegan, las
    /// que alguien ponga en su lista sustituyendo su `<datalist>` por el de
    /// [`render_options()`](Self::render_options). Si llegan más de
    /// [`with_max_options()`](Self::with_max_options), muestra ésas y que hay más. Toma cada
    /// `<datalist>` que llega como la respuesta de la última búsqueda: quien responde sustituye el
    /// elemento entero y descarta las respuestas de las búsquedas anteriores, como
    /// `hx_autocomplete` de `pagetop-htmx`, que cancela la anterior.
    ///
    /// Lanza el evento al dejar de escribir con al menos [`with_min_chars()`](Self::with_min_chars)
    /// caracteres, y también al salir del campo con un texto que no se ha buscado, para comprobar
    /// si es el de alguna opción. Mientras espera esa respuesta, el formulario no se envía: se
    /// envía al resolver el texto, con el mismo botón, salvo si tras `Intro` hay que elegir o si se
    /// vuelve al campo (ver
    /// [`with_search_timeout()`](Self::with_search_timeout)).
    pub fn with_external_search(mut self, external_search: bool) -> Self {
        self.external_search = external_search;
        self
    }

    /// Establece cuánto se espera la respuesta de una búsqueda fuera (5 s por defecto).
    ///
    /// Al menos 1 s. Si la respuesta no llega a tiempo (la ruta falla, o la red), el campo deja de
    /// esperar: no es válido (`autocomplete_unavailable`), salvo con
    /// [`with_free_text()`](Self::with_free_text). Se busca otra vez al volver a salir del campo o
    /// con `Intro` en él (al enviar el formulario, el navegador muestra el mensaje y lleva al
    /// campo). Sólo con [`with_external_search()`](Self::with_external_search).
    pub fn with_search_timeout(mut self, timeout: Duration) -> Self {
        // Por encima de `i32::MAX` milisegundos (casi 25 días), `setTimeout()` vence al momento.
        self.search_timeout = timeout.clamp(
            Duration::seconds(1),
            Duration::milliseconds(i32::MAX.into()),
        );
        self
    }

    // **< Autocomplete GETTERS >*******************************************************************

    /// Devuelve el identificador del campo de texto.
    ///
    /// Es `edit-<nombre>-input`, salvo que el componente tenga un identificador propio
    /// (`<id>-input`).
    pub fn input_id(&self) -> Option<String> {
        self.container_id().map(|id| util::join!(id, "-input"))
    }

    /// Pinta las opciones `items` con las que una búsqueda sustituye las del campo.
    ///
    /// Ver [`with_external_search()`](Self::with_external_search).
    pub fn render_options(items: &[form::select::Item], cx: &Context) -> Markup {
        datalist(None, items, cx)
    }

    // Identificador del contenedor: el propio o, si no, el derivado del nombre del campo.
    fn container_id(&self) -> Option<String> {
        self.id()
            .or_else(|| self.name().as_deref().map(|n| util::join!("edit-", n)))
    }
}

// Lista de opciones para el navegador sin JavaScript y para el script del campo: el texto de cada
// una en `value` (lo que el navegador escribe en el campo) y su valor en `data-value`.
fn datalist(id: Option<&str>, items: &[form::select::Item], cx: &Context) -> Markup {
    html! {
        datalist id=[id] {
            @for item in items {
                @if let Some(label) = item.label().lookup(cx) {
                    option
                        value=(label)
                        data-value=(item.value().as_deref().unwrap_or(""))
                        disabled[*item.disabled()] {}
                }
            }
        }
    }
}
