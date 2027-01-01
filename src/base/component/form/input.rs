//! Definiciones para crear campos de texto de una línea.

use crate::prelude::*;

use std::fmt;

// **< Kind >***************************************************************************************

/// Tipo de campo para un [`form::input::Field`].
///
/// Determina el tipo de entrada que acepta, así como el comportamiento del navegador al interactuar
/// con el campo. Implícitamente se aplica al crear el control usando [`text()`] o [`password()`],
/// [`strict_text()`] o [`strict_password()`], [`search()`], [`email()`], [`telephone()`] o
/// [`url()`].
///
/// [`text()`]: Field::text
/// [`password()`]: Field::password
/// [`strict_text()`]: Field::strict_text
/// [`strict_password()`]: Field::strict_password
/// [`search()`]: Field::search
/// [`email()`]: Field::email
/// [`telephone()`]: Field::telephone
/// [`url()`]: Field::url
#[derive(AutoDefault, Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Entrada de texto genérico (`type="text"`). Es el tipo por defecto.
    #[default]
    Text,
    /// Entrada de una contraseña (`type="password"`). El contenido aparece enmascarado.
    Password,
    /// Texto genérico blindado contra el autorrelleno del navegador (`type="text"`).
    ///
    /// Ver [`Field::strict_text()`].
    StrictText,
    /// Contraseña blindada contra el autorrelleno del navegador (`type="text"`).
    ///
    /// Ver [`Field::strict_password()`].
    StrictPassword,
    /// Campo de búsqueda (`type="search"`). Es un tipo semántico para los cuadros de búsqueda.
    Search,
    /// Entrada de un correo electrónico (`type="email"`). Permite validar el formato del correo.
    Email,
    /// Entrada de un teléfono (`type="tel"`). Activa el teclado de llamadas en móviles.
    Telephone,
    /// Entrada de una URL (`type="url"`). Comprueba que la entrada sea una URL bien formada.
    Url,
}

impl Kind {
    /// Devuelve `true` si el tipo aplica el conjunto de medidas contra el autorrelleno del
    /// navegador.
    ///
    /// Ver [`Field::strict_text()`] y [`Field::strict_password()`].
    pub fn is_strict(self) -> bool {
        matches!(self, Kind::StrictText | Kind::StrictPassword)
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Kind::Text | Kind::StrictText | Kind::StrictPassword => "text",
            Kind::Password => "password",
            Kind::Search => "search",
            Kind::Email => "email",
            Kind::Telephone => "tel",
            Kind::Url => "url",
        })
    }
}

// **< Mode >***************************************************************************************

/// Sugerencia para el teclado virtual de un [`form::input::Field`].
///
/// Indica al navegador qué tipo de teclado virtual mostrar en dispositivos móviles o táctiles al
/// editar el campo. A diferencia del atributo `type` ([`form::input::Kind`]), no restringe los
/// valores aceptados ni activa la validación del navegador; es sólo una sugerencia de presentación.
///
/// Se establece con [`form::input::Field::with_inputmode()`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// Suprime el teclado virtual. Útil en campos con teclado personalizado basado en JavaScript.
    None,
    /// Teclado de texto genérico.
    Text,
    /// Teclado decimal, con dígitos y separador decimal.
    Decimal,
    /// Teclado numérico, con sólo dígitos.
    Numeric,
    /// Teclado de teléfono, con dígitos y símbolos `+`, `*` y `#`.
    Tel,
    /// Teclado optimizado para búsquedas (puede incluir tecla de búsqueda).
    Search,
    /// Teclado optimizado para correo electrónico (incluye `@` y `.`).
    Email,
    /// Teclado optimizado para URL (incluye `/`, `.` y `.com`).
    Url,
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Mode::None => "none",
            Mode::Text => "text",
            Mode::Decimal => "decimal",
            Mode::Numeric => "numeric",
            Mode::Tel => "tel",
            Mode::Search => "search",
            Mode::Email => "email",
            Mode::Url => "url",
        })
    }
}

// **< TextCase >***********************************************************************************

/// Mayúsculas o minúsculas con que se muestra el texto de un [`form::input::Field`].
///
/// Sólo cambia cómo se ve: el navegador envía el valor tal como se escribió. Además, indica al
/// teclado virtual de los móviles si debe poner mayúsculas por su cuenta.
///
/// Se establece con [`form::input::Field::with_text_case()`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextCase {
    /// Todo en mayúsculas, y el teclado virtual escribe en mayúsculas.
    Upper,
    /// Todo en minúsculas, y el teclado virtual no pone ninguna mayúscula por su cuenta.
    Lower,
}

impl TextCase {
    /// Devuelve la declaración CSS que lo muestra (`text-transform`).
    pub const fn style(self) -> &'static str {
        match self {
            TextCase::Upper => "text-transform: uppercase;",
            TextCase::Lower => "text-transform: lowercase;",
        }
    }

    /// Devuelve el valor del atributo `autocapitalize` para el teclado virtual.
    pub const fn autocapitalize(self) -> &'static str {
        match self {
            TextCase::Upper => "characters",
            TextCase::Lower => "none",
        }
    }
}

// **< Field >**************************************************************************************

/// Componente para crear un **campo de texto de una línea**.
///
/// Renderiza los tipos más habituales en formularios:
///
/// - [`Field::text()`]: campo de texto genérico (`type="text"`, por defecto).
/// - [`Field::password()`]: contraseña (`type="password"`).
/// - [`Field::strict_text()`]: texto genérico blindado contra el autorrelleno del navegador.
/// - [`Field::strict_password()`]: contraseña blindada contra el autorrelleno del navegador.
/// - [`Field::search()`]: búsqueda (`type="search"`).
/// - [`Field::email()`]: correo electrónico (`type="email"`).
/// - [`Field::telephone()`]: teléfono (`type="tel"`).
/// - [`Field::url()`]: URL (`type="url"`).
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
///
/// let email = form::input::Field::email()
///     .with_name("email")
///     .with_label(Lc::n("Email address"))
///     .with_placeholder(Lc::n("user@example.com"))
///     .with_autocomplete(form::Autocomplete::email())
///     .with_required(true);
/// ```
///
/// Al enviar el formulario el navegador transmite `name=valor`. Un campo de texto siempre envía su
/// valor, incluso si está vacío. En el servidor se deserializa como `String`:
///
/// ```rust,ignore
/// #[derive(serde::Deserialize)]
/// struct FormData {
///     email: String, // Siempre presente; cadena vacía si el usuario no escribió nada.
/// }
/// ```
#[derive(AutoDefault, Clone, Debug, Getters)]
pub struct Field {
    /// Devuelve identificador, clases CSS, atributos HTML y valores extra del componente.
    props: Props,
    /// Devuelve el tipo de campo.
    kind: Kind,
    /// Devuelve el nombre del campo.
    name: AttrName,
    /// Devuelve el valor inicial del campo.
    value: AttrValue,
    /// Devuelve la etiqueta del campo.
    label: Lc,
    /// Devuelve el texto de ayuda del campo.
    help: Lc,
    /// Devuelve el aviso del campo.
    warning: Lc,
    /// Devuelve la longitud mínima permitida en caracteres.
    #[getters(copy)]
    minlength: Option<u16>,
    /// Devuelve la longitud máxima permitida en caracteres.
    #[getters(copy)]
    maxlength: Option<u16>,
    /// Devuelve la expresión regular que debe cumplir el valor del campo.
    pattern: Option<CowStr>,
    /// Devuelve el texto indicativo del campo.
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
    /// Devuelve si el campo se muestra como texto plano sin bordes ni fondo.
    plaintext: bool,
    /// Devuelve la sugerencia de teclado virtual para el campo.
    #[getters(copy)]
    inputmode: Option<Mode>,
    /// Devuelve si el texto del campo se muestra en mayúsculas o en minúsculas.
    #[getters(copy)]
    text_case: Option<TextCase>,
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

        // Clases CSS del contenedor del campo de texto.
        if self.kind().is_strict() {
            self.alter_prop(PropsOp::prepend_classes("form-field-strict"));
        }
        self.alter_prop(PropsOp::prepend_classes(util::join!(
            "form-field form-field-",
            self.kind().to_string()
        )));
        if !self.warning().is_none() {
            self.alter_prop(PropsOp::add_classes("form-field-warning"));
        }
    }

    async fn prepare(&self, cx: &mut Context) -> Result<Markup, ComponentError> {
        let container_id = self.id();
        let input_id = container_id.as_deref().map(|id| util::join!(id, "-input"));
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
        let input_class = if *self.plaintext() {
            "form-control-plaintext"
        } else {
            "form-control"
        };
        let strict = self.kind().is_strict();
        let autocomplete = if strict {
            &form::Autocomplete::Off
        } else {
            self.autocomplete()
        };

        Ok(html! {
            div (self.props().unpack(cx)) {
                (label.render(cx))
                input
                    type=(self.kind())
                    id=[input_id.as_deref()]
                    aria-describedby=[util::non_blank(&described_by)]
                    class=(input_class)
                    name=[self.name().as_deref()]
                    value=[self.value().as_deref()]
                    minlength=[self.minlength()]
                    maxlength=[self.maxlength()]
                    pattern=[self.pattern()]
                    placeholder=[self.placeholder().lookup(cx)]
                    inputmode=[self.inputmode()]
                    autocomplete=(autocomplete)
                    spellcheck=[strict.then_some("false")]
                    autocorrect=[strict.then_some("off")]
                    autocapitalize=[self.input_autocapitalize()]
                    style=[self.input_style()]
                    autofocus[*self.autofocus()]
                    readonly[*self.readonly() || *self.plaintext() || strict]
                    onfocus=[strict.then_some("this.removeAttribute('readonly')")]
                    required[*self.required()]
                    disabled[*self.disabled()];
                (help.render(cx))
                (notice)
            }
        })
    }
}

#[builder_impl]
impl Field {
    /// Crea un campo de **texto genérico** (`type="text"`).
    ///
    /// Es el tipo por defecto. Adecuado para nombres, apellidos, ciudades y cualquier entrada
    /// textual sin restricciones de formato específicas.
    pub fn text() -> Self {
        Self::default()
    }

    /// Crea un campo de **contraseña** (`type="password"`).
    ///
    /// El navegador oculta los caracteres introducidos. En un formulario de acceso o de registro
    /// se completa con [`with_autocomplete()`](Self::with_autocomplete)
    /// ([`current_password()`](form::Autocomplete::current_password) o
    /// [`new_password()`](form::Autocomplete::new_password)) para que el navegador ofrezca la
    /// contraseña guardada o sugiera una nueva.
    pub fn password() -> Self {
        Self {
            kind: Kind::Password,
            ..Default::default()
        }
    }

    /// Crea un campo de **texto genérico blindado** contra el autorrelleno del navegador.
    ///
    /// Algunos navegadores rellenan los campos de texto con datos ya guardados (como usuario,
    /// email, etc.) aplicando heurísticas por nombre o posición, incluso con `autocomplete="off"`.
    /// Este método mantiene `autocomplete="off"` aunque se pida otro valor con
    /// [`with_autocomplete()`](Self::with_autocomplete), desactiva corrección ortográfica y
    /// autocorrección, y permanece de sólo lectura hasta que el usuario hace foco (ya que
    /// normalmente el navegador respeta el `readonly` en la carga aunque ignore
    /// `autocomplete="off"`).
    ///
    /// Soporte por motor de navegador (Blink: Chrome, Edge, Opera; Gecko: Firefox; WebKit: Safari):
    ///
    /// | Medida                        | Blink      | Gecko      | WebKit                   |
    /// |-------------------------------|------------|------------|--------------------------|
    /// | `autocomplete="off"` ignorado | Sí         | Sí         | Lo respeta mejor         |
    /// | `spellcheck="false"`          | Sí         | Sí         | Sí                       |
    /// | `autocorrect="off"`           | Sin efecto | Sin efecto | Sí (origen del atributo) |
    ///
    /// El truco `readonly` + `onfocus` compensa específicamente la agresividad de Chrome/Blink al
    /// autorrellenar campos nada más cargar la página; su fiabilidad varía entre versiones y no
    /// está documentada de forma oficial. Ninguna de estas medidas es infalible frente a gestores
    /// de contraseñas de terceros, que usan heurísticas propias.
    ///
    /// Ver también [`Field::strict_password()`].
    pub fn strict_text() -> Self {
        Self {
            kind: Kind::StrictText,
            ..Default::default()
        }
    }

    /// Crea un campo de **contraseña blindada** contra el autorrelleno del navegador.
    ///
    /// Aplica las mismas medidas que [`Field::strict_text()`] y, además, enmascara el contenido
    /// visualmente vía CSS (usando `-webkit-text-security`) en lugar de usar `type="password"`. Al
    /// no ser un campo de contraseña para el navegador, evita el gestor nativo de contraseñas, el
    /// icono de mostrar/ocultar y el aviso de guardar la contraseña.
    ///
    /// Útil en formularios de acceso donde ese comportamiento no es deseable (como puestos
    /// compartidos o paneles administrativos sensibles).
    ///
    /// La propiedad `-webkit-text-security` está soportada de forma nativa en Blink (Chrome, Edge,
    /// Opera) y en WebKit (Safari, su origen); Firefox lo soporta desde la versión 114 (2023) con
    /// el mismo nombre.
    pub fn strict_password() -> Self {
        Self {
            kind: Kind::StrictPassword,
            ..Default::default()
        }
    }

    /// Crea un campo de **búsqueda** (`type="search"`).
    ///
    /// Semánticamente equivalente a `text` pero optimizado para búsquedas: algunos navegadores
    /// añaden un botón para borrar el contenido.
    pub fn search() -> Self {
        Self {
            kind: Kind::Search,
            ..Default::default()
        }
    }

    /// Crea un campo de **correo electrónico** (`type="email"`).
    ///
    /// El navegador valida el formato de la dirección antes de enviar el formulario. En
    /// dispositivos móviles muestra un teclado adaptado para introducir direcciones de correo.
    pub fn email() -> Self {
        Self {
            kind: Kind::Email,
            ..Default::default()
        }
    }

    /// Crea un campo de **teléfono** (`type="tel"`).
    ///
    /// No impone ninguna restricción de formato (los formatos de teléfono varían por país), pero
    /// en dispositivos móviles muestra el teclado numérico de llamadas.
    pub fn telephone() -> Self {
        Self {
            kind: Kind::Telephone,
            ..Default::default()
        }
    }

    /// Crea un campo de **URL** (`type="url"`).
    ///
    /// El navegador valida que el valor sea una URL bien formada antes de enviar el formulario.
    pub fn url() -> Self {
        Self {
            kind: Kind::Url,
            ..Default::default()
        }
    }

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
    /// Sin él, el valor del campo no se transmite al servidor al enviar el formulario. Para
    /// deserializar el campo en el servidor es recomendable establecer un `name` explícito.
    pub fn with_name(mut self, name: impl AsRef<str>) -> Self {
        self.name.alter_name(name);
        self
    }

    /// Establece el valor inicial del campo.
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

    /// Establece el aviso del campo (usa [`Lc::none()`] para quitarlo).
    ///
    /// Dice algo que conviene saber del valor con el que se muestra el campo sin impedir enviarlo,
    /// como que una fecha ya ha pasado. Se muestra debajo del campo, tras el texto de ayuda, con un
    /// icono, y el tema destaca también el campo ([`form::parts::Warning`]). No desaparece si se
    /// cambia el valor antes de enviar el formulario.
    pub fn with_warning(mut self, warning: Lc) -> Self {
        self.warning = warning;
        self
    }

    /// Establece la longitud mínima permitida en caracteres (`None` para no imponer mínimo).
    pub fn with_minlength(mut self, minlength: impl Into<Option<u16>>) -> Self {
        self.minlength = minlength.into();
        self
    }

    /// Establece la longitud máxima permitida en caracteres (`None` para no imponer límite).
    pub fn with_maxlength(mut self, maxlength: impl Into<Option<u16>>) -> Self {
        self.maxlength = maxlength.into();
        self
    }

    /// Establece la expresión regular que debe cumplir el valor (atributo `pattern`).
    ///
    /// Al enviar el formulario, el navegador comprueba el valor y, si no la cumple, no lo envía:
    /// lleva el foco al primer campo que falla y muestra junto a él un mensaje genérico. El tema
    /// puede destacar además los campos que fallan (Basic y Bootsier los enmarcan en el color de
    /// error). Así el usuario corrige el formato sin esperar la respuesta del servidor, pero **no
    /// sustituye a la comprobación del servidor**, porque una petición puede llegar sin pasar por
    /// el formulario: el servidor comprueba siempre el valor.
    ///
    /// Vale en todos los tipos del campo. Una cadena vacía quita la expresión y el atributo no se
    /// pinta, porque `pattern=""` sólo admitiría el campo vacío.
    ///
    /// # La expresión
    ///
    /// - Es una expresión regular de **JavaScript**, que compila el navegador, no de Rust (el
    ///   *crate* `regex`). Se escribe sin barras (`[0-9]{5}`, no `/[0-9]{5}/`), mejor como cadena
    ///   literal sin escapes (`r"..."`), para que las `\` lleguen tal cual.
    /// - La cumple el **valor entero**, no una parte: el navegador la envuelve en `^(?:` y `)$`,
    ///   así que no hacen falta `^` ni `$`.
    /// - Distingue mayúsculas de minúsculas: para admitir las dos se escriben ambas
    ///   (`[0-9A-Fa-f]`).
    /// - Los espacios cuentan. Si el servidor quita los de los extremos, la expresión los admite
    ///   (`\s*` al principio y al final); si no, el navegador rechazaría un valor pegado con un
    ///   espacio que el servidor aceptaría. `\s` reconoce los mismos espacios que `str::trim()`
    ///   de Rust salvo dos caracteres invisibles: U+FEFF, que sólo reconoce `\s`, y U+0085, que
    ///   sólo quita `trim()`. Con uno de ellos en un extremo, el navegador deja pasar un valor que
    ///   el servidor rechaza, o rechaza uno que el servidor aceptaría.
    /// - Se compila con el indicador `v`, en todos los navegadores desde 2023. Con él, dentro de
    ///   una clase de caracteres se escapan con `\` los signos `(`, `)`, `[`, `]`, `{`, `}`, `/`,
    ///   `-`, `\` y `|` que deban ser literales: `[0-9A-F\-]`, no `[0-9A-F-]`. Fuera de una clase,
    ///   el guion no se escapa (`[A-Z]{3}-[0-9]{4}`).
    /// - **Una expresión que no compila se ignora sin avisar al usuario:** el campo admite
    ///   cualquier valor, y el navegador sólo lo anota en su consola. Se puede probar antes en esa
    ///   consola escrita entre barras, con el mismo indicador: `/[0-9A-F-]/v` da un
    ///   `SyntaxError`, y `/[0-9A-F\-]/v` no.
    ///
    /// # Cuándo no se comprueba
    ///
    /// - Con el campo vacío: para exigir un valor está [`with_required()`](Self::with_required).
    /// - En un campo de sólo lectura (también con [`with_plaintext()`](Self::with_plaintext)) o
    ///   deshabilitado, que el navegador no comprueba. Tampoco en uno blindado
    ///   ([`Field::strict_text()`] o [`Field::strict_password()`]) hasta que recibe el foco, porque
    ///   hasta entonces es de sólo lectura.
    /// - Si el formulario lleva `novalidate` ([`Form::with_novalidate()`]), o el botón que lo
    ///   envía, `formnovalidate` ([`Button::with_novalidate()`]).
    ///
    /// # Cómo informar al usuario sobre el formato
    ///
    /// Como el mensaje del navegador es genérico, el formato se puede explicar en el texto de ayuda
    /// ([`with_help()`](Self::with_help)), que se ve junto al campo y que los lectores de pantalla
    /// leen con él, y, si sirve, con un ejemplo en el texto indicativo
    /// ([`with_placeholder()`](Self::with_placeholder)). Si la expresión ya fija la longitud, sobra
    /// [`with_maxlength()`](Self::with_maxlength): el navegador corta sin avisar lo que se pega y
    /// pasa del máximo, y lo que queda puede no cumplir la expresión sin que se vea por qué, o
    /// cumplirla siendo otro valor (con `[0-9]{5}` y un máximo de 5, `280011` se queda en `28001`,
    /// que se envía).
    ///
    /// # Ejemplos
    ///
    /// Un código postal de cinco cifras, con el teclado numérico en los móviles:
    ///
    /// ```rust,no_run
    /// # use pagetop::prelude::*;
    /// let postal_code = form::input::Field::text()
    ///     .with_name("postal_code")
    ///     .with_label(Lc::n("Postal code"))
    ///     .with_help(Lc::n("Five digits, such as 28001."))
    ///     .with_inputmode(form::input::Mode::Numeric)
    ///     .with_pattern("[0-9]{5}");
    /// ```
    ///
    /// Una dirección MAC que se puede pegar tal como la da cada sistema (`9C-C7-D3-22-51-EC`,
    /// `9c:c7:d3:22:51:ec` o `9cc7.d322.51ec`), en mayúsculas o en minúsculas, con o sin
    /// separadores. El servidor quita los espacios de los extremos y los separadores, comprueba que
    /// quedan 12 cifras hexadecimales y la guarda siempre en la misma forma; la expresión admite
    /// lo mismo (salvo U+FEFF y U+0085 en los extremos, como se explica arriba), con el guion
    /// escapado en las dos clases:
    ///
    /// ```rust
    /// # use pagetop::prelude::*;
    /// let mac = form::input::Field::text()
    ///     .with_name("mac")
    ///     .with_label(Lc::n("MAC address"))
    ///     .with_help(Lc::n("12 hexadecimal digits, with or without separators."))
    ///     .with_placeholder(Lc::n("9C-C7-D3-22-51-EC"))
    ///     .with_pattern(r"\s*[\-:.]*(?:[0-9A-Fa-f][\-:.]*){12}\s*");
    ///
    /// // En el servidor, la misma regla.
    /// fn normalize_mac(value: &str) -> Option<String> {
    ///     let digits: String = value
    ///         .trim()
    ///         .chars()
    ///         .filter(|c| !matches!(c, '-' | ':' | '.'))
    ///         .collect();
    ///     if digits.len() != 12 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
    ///         return None;
    ///     }
    ///     let mut normalized = String::with_capacity(17);
    ///     for (i, c) in digits.chars().enumerate() {
    ///         if i > 0 && i % 2 == 0 {
    ///             normalized.push('-');
    ///         }
    ///         normalized.push(c.to_ascii_uppercase());
    ///     }
    ///     Some(normalized)
    /// }
    ///
    /// assert_eq!(normalize_mac(" 9cc7.d322.51ec ").as_deref(), Some("9C-C7-D3-22-51-EC"));
    /// assert_eq!(normalize_mac("9C-C7-D3-22-51-E"), None);
    /// ```
    pub fn with_pattern(mut self, pattern: impl Into<CowStr>) -> Self {
        let pattern = pattern.into();
        self.pattern = (!pattern.is_empty()).then_some(pattern);
        self
    }

    /// Establece el texto indicativo del campo (usa [`Lc::none()`] para quitarlo).
    ///
    /// Este texto aparece en el mismo campo y desaparece en cuanto el usuario empieza a escribir.
    /// Al ser texto visible para el usuario se acepta [`Lc`] para poder localizarlo.
    pub fn with_placeholder(mut self, placeholder: Lc) -> Self {
        self.placeholder = placeholder;
        self
    }

    /// Establece la configuración de autocompletado del campo.
    ///
    /// Por defecto es `autocomplete="off"`, que pide al navegador no sugerir lo escrito antes en el
    /// campo ni rellenarlo con datos guardados (alguno rellena igualmente los que reconoce, como el
    /// usuario o el correo; ver [`Field::strict_text()`]). Para activarlo, se indica el dato que
    /// recoge con los métodos de [`form::Autocomplete`] (p. ej.
    /// [`email()`](form::Autocomplete::email) o
    /// [`current_password()`](form::Autocomplete::current_password)). No tiene efecto en los campos
    /// blindados ([`Field::strict_text()`] y [`Field::strict_password()`]).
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

    /// Establece si el campo se muestra como texto plano (sin bordes ni fondo).
    ///
    /// Útil para mostrar un valor no editable en pantalla que sí se envía al servidor con el
    /// formulario. El efecto visual depende del tema activo.
    pub fn with_plaintext(mut self, plaintext: bool) -> Self {
        self.plaintext = plaintext;
        self
    }

    /// Establece el modo de entrada sugerido para el teclado virtual en dispositivos móviles.
    ///
    /// A diferencia del atributo `type` ([`form::input::Kind`]), no restringe los valores aceptados
    /// ni activa la validación del navegador; es sólo una sugerencia de presentación.
    pub fn with_inputmode(mut self, inputmode: impl Into<Option<Mode>>) -> Self {
        self.inputmode = inputmode.into();
        self
    }

    /// Muestra el texto del campo en mayúsculas o en minúsculas, se escriba como se escriba.
    ///
    /// Sólo cambia cómo se ve: el navegador envía el valor tal como se escribió, y así lo comprueba
    /// también [`with_pattern()`](Self::with_pattern), que debe admitir las dos formas. Quien lo
    /// recibe debe convertirlo si lo necesita (por ejemplo, con `to_uppercase()` antes de
    /// guardarlo). Se aplica al control, también a su texto de ejemplo
    /// ([`with_placeholder()`](Self::with_placeholder)), pero no a la etiqueta ni a la ayuda.
    /// Además, en los móviles, [`TextCase::Upper`] hace que el teclado virtual escriba en
    /// mayúsculas, y [`TextCase::Lower`], que no ponga ninguna por su cuenta, salvo en los campos
    /// de correo, URL y contraseña, en los que el navegador no lo admite. En una
    /// [`strict_password()`](Self::strict_password) no se aplica nada: la máscara lo ocultaría.
    /// Con `None` el texto se muestra como se escribe.
    ///
    /// # Ejemplo
    ///
    /// ```rust,no_run
    /// # use pagetop::prelude::*;
    /// let mac = form::input::Field::text()
    ///     .with_name("mac")
    ///     .with_label(Lc::n("MAC address"))
    ///     .with_placeholder(Lc::n("9C-C7-D3-22-51-EC"))
    ///     .with_text_case(form::input::TextCase::Upper);
    /// ```
    pub fn with_text_case(mut self, text_case: impl Into<Option<TextCase>>) -> Self {
        self.text_case = text_case.into();
        self
    }

    // **< Field GETTERS >**************************************************************************

    /// Devuelve el estilo en línea del control `<input>`: el que oculta los caracteres de una
    /// [`strict_password()`](Self::strict_password) o, en los demás campos, el de
    /// [`with_text_case()`](Self::with_text_case).
    ///
    /// Sirve, por ejemplo, a los temas que pintan su propio campo.
    pub fn input_style(&self) -> Option<&'static str> {
        // En el control y no en el contenedor: Chrome devuelve `text-transform` a `none` en los
        // campos de un formulario, y en el contenedor alcanzaría también a la etiqueta.
        if *self.kind() == Kind::StrictPassword {
            Some("-webkit-text-security: disc; text-security: disc;")
        } else {
            self.text_case().map(TextCase::style)
        }
    }

    /// Devuelve el valor del atributo `autocapitalize` del control `<input>`: el de
    /// [`with_text_case()`](Self::with_text_case), salvo en una
    /// [`strict_password()`](Self::strict_password).
    ///
    /// Sirve, por ejemplo, a los temas que pintan su propio campo.
    pub fn input_autocapitalize(&self) -> Option<&'static str> {
        // En una contraseña blindada, el teclado cambiaría lo tecleado sin que la máscara lo deje
        // ver.
        if *self.kind() == Kind::StrictPassword {
            None
        } else {
            self.text_case().map(TextCase::autocapitalize)
        }
    }
}
