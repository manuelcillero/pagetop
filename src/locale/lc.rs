use crate::html::{Markup, PreEscaped, Render};
use crate::{AutoDefault, CowStr, include_locales};

use super::{LangId, LangIdExt, Locale};

include_locales!(LOCALES_PAGETOP);

use fluent_templates::Loader;
use fluent_templates::StaticLoader as Locales;
use fluent_templates::fluent_bundle::FluentValue;

use std::collections::HashMap;

use std::fmt;

// **< LcKind >*************************************************************************************

// Tipo de localización a aplicar.
//
// * `None` - No se aplica ninguna localización.
// * `Text` - Con una cadena literal que se devolverá tal cual.
// * `Translate` - Con la clave a resolver en el `Locales` indicado.
#[derive(AutoDefault, Clone, Debug)]
enum LcKind {
    #[default]
    None,
    Text(CowStr),
    Translate(CowStr),
}

// **< LcArg >**************************************************************************************

// Valor de un argumento de la traducción.
//
// `Text` resuelve a `FluentValue::String` para interpolar cualquier texto; pero no aplica el
// selector de plural de Fluent (`{ $n -> [one] ... *[other] ... }`). Para eso está `Number`, que
// resuelve a `FluentValue::Number` y es el único tipo con el que Fluent consulta las reglas de
// plural del idioma. `Markup` es marcado HTML de confianza, que `markup()` no escapa. `Lc` es otro
// texto localizado, que se resuelve en el mismo idioma que el que lo contiene.
#[derive(Clone, Debug)]
enum LcArg {
    Text(CowStr),
    Number(u32),
    Markup(String),
    Lc(Box<Lc>),
}

impl LcArg {
    // Valor para Fluent. Con `escape`, el texto se escapa para insertarse en marcado HTML.
    fn to_fluent(&self, language: &impl LangId, escape: bool) -> FluentValue<'_> {
        match self {
            LcArg::Text(s) => text_value(s, escape),
            LcArg::Number(n) => (*n).into(),
            LcArg::Markup(s) => s.as_str().into(),
            LcArg::Lc(lc) => match &lc.op {
                // Un texto fijo no pasa por Fluent: se trata como `Text`, sin copiarlo.
                LcKind::Text(s) => text_value(s, escape),
                _ => lc.resolve(language, escape).unwrap_or_default().into(),
            },
        }
    }
}

// Valor para Fluent de un argumento de texto: prestado o, si hace falta, escapado.
fn text_value(text: &str, escape: bool) -> FluentValue<'_> {
    if escape && needs_escape(text) {
        text.render().into_string().into()
    } else {
        text.into()
    }
}

// Indica si el texto contiene algún carácter que Maud escapa. Sin ninguno, el texto escapado es
// idéntico al original y se interpola prestado, sin reservar memoria para una copia.
fn needs_escape(text: &str) -> bool {
    text.bytes().any(|b| matches!(b, b'&' | b'<' | b'>' | b'"'))
}

// **< Lc >*****************************************************************************************

/// Crea instancias para traducir *textos localizados*.
///
/// Cada instancia puede representar:
///
/// - Un texto puro (`n()`) que no requiere traducción.
/// - Una clave para traducir un texto del conjunto de traducciones predefinidas de PageTop (`l()`).
/// - Una clave para traducir de un conjunto concreto de traducciones (`t()`).
/// - Ningún contenido (`none()`), para representar la ausencia en un campo `Lc` opcional.
///
/// # ¿Cuál usar, `get()`, `lookup()` o `markup()`?
///
/// Los tres métodos resuelven la traducción; difieren en el tipo que devuelven y en la fuente de
/// idioma que aceptan.
///
/// - [`get()`] y [`lookup()`] devuelven `Option<String>`: el texto traducido en bruto, con el
///   escapado habitual de cualquier `String` al interpolarlo, y `None` si no aplica o no hay
///   traducción. Son la opción adecuada para cualquier valor de atributo (`attr=[...]` en
///   [`html!`]), como `title`, `aria-label` o `alt`.
///
///   Entre ambos, la opción habitual es [`lookup()`], que acepta una fuente de idioma explícita
///   (`&impl LangId`, normalmente `cx: &Context`). [`get()`] queda para los casos marginales en los
///   que no hay `Context` ni otra fuente de idioma a mano, y resuelve con el idioma por defecto o
///   de respaldo de la aplicación.
///
/// - [`markup()`] devuelve [`Markup`] para presentar al usuario, listo para insertarse en el
///   contenido de una plantilla (`(x.markup(cx))` dentro de [`html!`]). Nunca devuelve `None`, por
///   lo que una traducción no encontrada se convierte en marcado vacío. Para `n()` se escapa el
///   texto, y también los argumentos de texto de `l()`/`t()`, para evitar HTML no controlado. Para
///   valores de atributo, usa siempre [`lookup()`].
///
/// # Ejemplo
///
/// Los argumentos dinámicos se añaden con `with_arg()` o `with_args()`.
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// // Texto literal sin traducción.
/// let raw = Lc::n("© 2025 PageTop").get();
///
/// // Traducción simple con clave y argumentos.
/// let hello = Lc::l("greeting")
///     .with_arg("name", "Manuel")
///     .get();
/// ```
///
/// También sirve para traducciones contra un conjunto de recursos concreto. Dentro del *crate* que
/// los declara se escribe con la función `t()` que crea [`include_locales!`], atajo de `Lc::t()`
/// para ese conjunto.
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// include_locales!(LOCALES_CUSTOM);
///
/// // Traducción con clave, conjunto de traducciones y fuente de idioma.
/// let bye = t("goodbye").lookup(&Locale::resolve("it"));
///
/// // Lo mismo sin el atajo.
/// let bye = Lc::t("goodbye", &LOCALES_CUSTOM).lookup(&Locale::resolve("it"));
/// ```
///
/// [`get()`]: Self::get
/// [`lookup()`]: Self::lookup
/// [`markup()`]: Self::markup
/// [`html!`]: crate::html::html
/// [`include_locales!`]: crate::include_locales
#[derive(AutoDefault, Clone)]
pub struct Lc {
    op: LcKind,
    #[default(&LOCALES_PAGETOP)]
    locales: &'static Locales,
    args: Vec<(CowStr, LcArg)>,
}

impl fmt::Debug for Lc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Lc")
            .field("op", &self.op)
            .field("args", &self.args)
            // No se puede mostrar `locales`; se representa con un texto fijo.
            .field("locales", &"<StaticLoader>")
            .finish()
    }
}

impl Lc {
    /// **n** = «native». Crea una instancia con una cadena literal sin traducción.
    pub fn n(text: impl Into<CowStr>) -> Self {
        Self {
            op: LcKind::Text(text.into()),
            ..Default::default()
        }
    }

    /// **l** = «library». Crea una instancia con una clave del conjunto de traducciones
    /// predefinidas propias de PageTop.
    pub fn l(key: impl Into<CowStr>) -> Self {
        Self {
            op: LcKind::Translate(key.into()),
            ..Default::default()
        }
    }

    /// **t** = «translate». Crea una instancia con una clave de un conjunto de traducciones
    /// específico.
    ///
    /// Dentro del *crate* que declara las traducciones se usa el atajo `t(key)` que crea
    /// [`include_locales!`], sin repetir el conjunto en cada llamada.
    ///
    /// [`include_locales!`]: crate::include_locales
    pub fn t(key: impl Into<CowStr>, locales: &'static Locales) -> Self {
        Self {
            op: LcKind::Translate(key.into()),
            locales,
            ..Default::default()
        }
    }

    /// Crea una instancia **sin contenido**: no traduce nada y no representa ningún texto.
    ///
    /// Equivale a [`Lc::default()`], con un nombre más explícito. Útil para representar la
    /// ausencia en un campo `Lc` opcional sin requerir `Option<Lc>`: [`get()`] y [`lookup()`]
    /// devuelven `None`, y [`markup()`] devuelve un marcado vacío.
    ///
    /// ```rust
    /// # use pagetop::prelude::*;
    /// assert_eq!(Lc::none().get(), None);
    /// ```
    ///
    /// [`Lc::default()`]: Default::default
    /// [`get()`]: Self::get
    /// [`lookup()`]: Self::lookup
    /// [`markup()`]: Self::markup
    pub fn none() -> Self {
        Self::default()
    }

    // **< Lc BUILDER >*****************************************************************************

    /// Añade un argumento `{$arg}` => `value` a la traducción.
    ///
    /// `value` se interpreta siempre como texto: [`markup()`] lo escapa, así que puede venir de
    /// datos de usuario sin riesgo de inyectar marcado. Para insertar marcado HTML de confianza hay
    /// que utilizar [`with_markup()`]. Si se necesita un argumento numérico que además deba
    /// seleccionar plural (`{ $n -> [one] ... *[other] ... }`), hay que utilizar [`with_number()`].
    ///
    /// [`markup()`]: Self::markup
    /// [`with_markup()`]: Self::with_markup
    /// [`with_number()`]: Self::with_number
    pub fn with_arg(mut self, arg: impl Into<CowStr>, value: impl Into<CowStr>) -> Self {
        self.args.push((arg.into(), LcArg::Text(value.into())));
        self
    }

    /// Añade varios argumentos de texto a la traducción de una vez (p. ej. usando la macro
    /// [`util::kv!`] o también `vec![("k", "v")]`, incluso un array de duplas u otras colecciones).
    /// Aplica sólo a texto, como [`with_arg()`].
    ///
    /// [`with_arg()`]: Self::with_arg
    /// [`util::kv!`]: crate::util::kv
    pub fn with_args<I, K, V>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<CowStr>,
        V: Into<CowStr>,
    {
        self.args.extend(
            args.into_iter()
                .map(|(k, v)| (k.into(), LcArg::Text(v.into()))),
        );
        self
    }

    /// Añade un argumento numérico `{$arg}` => `n` a la traducción.
    ///
    /// A diferencia de [`with_arg()`], `n` se interpola como un número real, el único tipo en el
    /// que Fluent aplica las reglas de plural del idioma para que un selector
    /// `{ $n -> [one] ... *[other] ... }` elija correctamente entre singular y plural.
    ///
    /// # Ejemplo
    ///
    /// ```rust,no_run
    /// # use pagetop::prelude::*;
    /// // "1 año" / "3 años", según el idioma y el valor de `n`.
    /// let text = Lc::l("years_count").with_number("n", 3).get();
    /// ```
    ///
    /// [`with_arg()`]: Self::with_arg
    pub fn with_number(mut self, arg: impl Into<CowStr>, n: u32) -> Self {
        self.args.push((arg.into(), LcArg::Number(n)));
        self
    }

    /// Añade un argumento `{$arg}` => `markup` con marcado HTML de confianza, que [`markup()`]
    /// inserta sin escapar.
    ///
    /// A diferencia de [`with_arg()`], sirve para incluir en la traducción un fragmento HTML
    /// generado por la aplicación, como un enlace. No debe contener datos de usuario sin escapar
    /// (construirlo con [`html!`] los escapa): permitirían inyectar marcado, p. ej. un enlace
    /// fraudulento en un correo legítimo de la aplicación. Con [`get()`] y [`lookup()`] el marcado
    /// se interpola como texto.
    ///
    /// # Ejemplo
    ///
    /// ```rust,no_run
    /// # use pagetop::prelude::*;
    /// let link = html! { a href="https://pagetop.cillero.es" { "PageTop" } };
    /// let text = Lc::l("poweredby_pagetop")
    ///     .with_markup("pagetop_link", link)
    ///     .markup(&Locale::resolve("es"));
    /// ```
    ///
    /// [`markup()`]: Self::markup
    /// [`with_arg()`]: Self::with_arg
    /// [`get()`]: Self::get
    /// [`lookup()`]: Self::lookup
    /// [`html!`]: crate::html::html
    pub fn with_markup(mut self, arg: impl Into<CowStr>, markup: Markup) -> Self {
        self.args
            .push((arg.into(), LcArg::Markup(markup.into_string())));
        self
    }

    /// Añade un argumento `{$arg}` => `lc` con otro texto localizado, que se traduce en el mismo
    /// idioma que éste al resolverlo.
    ///
    /// Sirve para componer un texto con otro que todavía no se puede traducir porque aún no se
    /// conoce el idioma, como una etiqueta formada con el título de un elemento que declara otra
    /// extensión. Con [`markup()`] se trata como si se insertara por sí solo: un texto fijo (`n()`)
    /// se escapa, como los argumentos de [`with_arg()`], y una traducción se inserta como texto de
    /// confianza, con sus propios argumentos escapados.
    ///
    /// # Ejemplo
    ///
    /// ```rust,no_run
    /// # use pagetop::prelude::*;
    /// let title = Lc::l("language");
    /// let label = Lc::l("greeting").with_lc("name", title);
    /// let text = label.lookup(&Locale::resolve("es"));
    /// ```
    ///
    /// [`markup()`]: Self::markup
    /// [`with_arg()`]: Self::with_arg
    pub fn with_lc(mut self, arg: impl Into<CowStr>, lc: Lc) -> Self {
        self.args.push((arg.into(), LcArg::Lc(Box::new(lc))));
        self
    }

    // **< Lc GETTERS >*****************************************************************************

    /// Indica si la instancia está **sin contenido** ([`Lc::none()`]).
    ///
    /// Que no lo esté no garantiza que haya traducción: una clave sin traducir también devuelve
    /// `None` con [`lookup()`].
    ///
    /// ```rust
    /// # use pagetop::prelude::*;
    /// assert!(Lc::none().is_none());
    /// assert!(!Lc::n("Hello").is_none());
    /// ```
    ///
    /// [`lookup()`]: Self::lookup
    pub fn is_none(&self) -> bool {
        matches!(self.op, LcKind::None)
    }

    /// Indica si es una clave de traducción que existe en su conjunto de traducciones.
    ///
    /// Busca la clave sólo en el idioma de respaldo del conjunto (`"en-US"` en los que declara
    /// [`include_locales!`]), así que la respuesta no depende del idioma en que se vaya a mostrar
    /// el texto: una clave que falte en ese idioma no existe, aunque esté traducida en otros. A
    /// diferencia de [`lookup()`], no avisa en desarrollo de una clave que no existe: sirve para
    /// elegir una clave antes de mostrar el texto, como una propia de un caso o, si no la hay, la
    /// genérica.
    ///
    /// Un mensaje con variables se busca con los argumentos del texto, como al traducirlo, y sin
    /// ellos no tiene traducción. Para un texto fijo ([`n()`]) o vacío ([`none()`]) devuelve
    /// siempre `false`.
    ///
    /// # Ejemplo
    ///
    /// ```rust
    /// # use pagetop::prelude::*;
    /// assert!(Lc::l("test_hello_world").has_key());
    /// assert!(!Lc::l("test_hello_nobody").has_key());
    /// assert!(Lc::l("test_hello_user").with_arg("userName", "Ana").has_key());
    /// assert!(!Lc::l("test_hello_user").has_key());
    /// assert!(!Lc::n("Hello world!").has_key());
    /// ```
    ///
    /// [`n()`]: Self::n
    /// [`none()`]: Self::none
    /// [`lookup()`]: Self::lookup
    /// [`include_locales!`]: crate::include_locales
    pub fn has_key(&self) -> bool {
        let LcKind::Translate(key) = &self.op else {
            return false;
        };
        let fallback = Locale::Resolved(self.locales.fallback());
        self.locales
            .lookup_single_language(
                fallback.langid(),
                key.as_ref(),
                self.fluent_args(&fallback, false).as_ref(),
            )
            .is_ok()
    }

    /// Resuelve la traducción usando el idioma por defecto o, si no procede, el de respaldo de la
    /// aplicación.
    ///
    /// Devuelve `None` si no aplica o no encuentra una traducción válida.
    ///
    /// # Ejemplo
    ///
    /// ```rust,no_run
    /// # use pagetop::prelude::*;
    /// let text = Lc::l("greeting").with_arg("name", "Manuel").get();
    /// ```
    pub fn get(&self) -> Option<String> {
        self.lookup(&Locale::default())
    }

    /// Resuelve la traducción usando la fuente de idioma proporcionada.
    ///
    /// Devuelve `None` si no aplica o no encuentra una traducción válida.
    ///
    /// Es la opción adecuada para cualquier valor de atributo (`attr=[...]` en [`html!`]). Para
    /// insertar el resultado directamente en el contenido de una plantilla, utiliza [`markup()`] en
    /// su lugar, que ya devuelve [`Markup`] con el escapado adecuado y nunca `None`.
    ///
    /// # Ejemplo
    ///
    /// ```rust,no_run
    /// # use pagetop::prelude::*;
    /// struct ResourceLang;
    ///
    /// impl LangId for ResourceLang {
    ///     fn langid(&self) -> &'static LanguageIdentifier {
    ///         Locale::resolve("es-MX").langid()
    ///     }
    /// }
    ///
    /// let r = ResourceLang;
    /// let text = Lc::l("greeting").with_arg("name", "Usuario").lookup(&r);
    /// ```
    ///
    /// [`markup()`]: Self::markup
    /// [`html!`]: crate::html::html
    pub fn lookup(&self, language: &impl LangId) -> Option<String> {
        self.resolve(language, false)
    }

    /// Traduce el texto y lo devuelve como [`Markup`] usando la fuente de idioma proporcionada.
    ///
    /// Devuelve un marcado vacío si no aplica o no encuentra una traducción válida.
    ///
    /// Las claves de traducción (`l()`/`t()`) son texto de confianza, con traducciones en ficheros
    /// `.ftl` que pueden incluir marcado HTML (p. ej. `<strong>`, enlaces, etc.) que se insertan
    /// tal cual. El texto literal (`n()`) y los argumentos de texto ([`with_arg()`]), en cambio,
    /// suelen venir de datos en tiempo de ejecución que no deben interpretarse como marcado, por lo
    /// que se escapan igual que cualquier otro valor interpolado con [`html!`]. El marcado de
    /// confianza que se pasa como argumento con [`with_markup()`] se inserta sin escapar.
    ///
    /// No debe usarse para un valor de atributo (`attr=(...)` en [`html!`]): el marcado de
    /// confianza que se aplica en `l()`/`t()` no tiene sentido ahí, y podría romper el delimitador
    /// del atributo si la traducción contuviera una comilla. Para atributos, usa siempre
    /// [`lookup()`] en su lugar.
    ///
    /// # Ejemplo
    ///
    /// ```rust,no_run
    /// # use pagetop::prelude::*;
    /// let html = Lc::l("welcome.message").markup(&Locale::resolve("es"));
    /// ```
    ///
    /// [`with_arg()`]: Self::with_arg
    /// [`with_markup()`]: Self::with_markup
    /// [`lookup()`]: Self::lookup
    /// [`html!`]: crate::html::html
    pub fn markup(&self, language: &impl LangId) -> Markup {
        match &self.op {
            LcKind::Text(text) => text.render(),
            _ => PreEscaped(self.resolve(language, true).unwrap_or_default()),
        }
    }

    // Resuelve la traducción. Con `escape`, los argumentos de texto se escapan para `markup()`.
    fn resolve(&self, language: &impl LangId, escape: bool) -> Option<String> {
        match &self.op {
            LcKind::None => None,
            LcKind::Text(text) => Some(text.clone().into_owned()),
            LcKind::Translate(key) => {
                let langid = language.langid();
                let args = self.fluent_args(language, escape);
                // `try_lookup_complete()` negocia el idioma en cada llamada, con varias reservas de
                // memoria, aunque `langid` sea casi siempre un idioma disponible. Se prueba antes
                // el idioma exacto, que es lo primero que elige la negociación, por lo que el
                // resultado no cambia; sólo si falla se recorre la cadena de idiomas de respaldo.
                let text = self
                    .locales
                    .lookup_single_language(langid, key.as_ref(), args.as_ref())
                    .ok()
                    .or_else(|| {
                        self.locales
                            .try_lookup_complete(langid, key.as_ref(), args.as_ref())
                    });
                // Sin `panic!`: `lookup()` devuelve `None` por contrato. Sólo en desarrollo, porque
                // una clave ausente se repetiría en cada renderizado.
                #[cfg(debug_assertions)]
                if text.is_none() {
                    crate::trace::warn!("No translation for key \"{key}\" in \"{langid}\"");
                }
                text
            }
        }
    }

    /// Calcula la clave del texto traducido para ordenarlo alfabéticamente en el idioma.
    ///
    /// Permite ordenar listados de textos traducidos (títulos, etiquetas, etc.) de forma natural
    /// para quien lee, sin distinguir mayúsculas ni, en general, acentos: es la clave que da el
    /// idioma para la traducción ([`LangIdExt::collation_key()`]), con su criterio (también para
    /// la `ñ`, que se conserva como letra propia entre `n` y `o`).
    ///
    /// El resultado es una clave a comparar con [`str::cmp()`] o [`String::cmp()`], no un texto
    /// para mostrar.
    ///
    /// # Ejemplo
    ///
    /// ```rust
    /// # use pagetop::prelude::*;
    /// let mut groups = vec![
    ///     Lc::n("Ñu"),
    ///     Lc::n("Nube"),
    ///     Lc::n("Oso"),
    ///     Lc::n("Café"),
    ///     Lc::n("Anual"),
    ///     Lc::n("Año"),
    /// ];
    /// groups.sort_by_key(|g| g.collation_key(&Locale::default()));
    ///
    /// let order: Vec<_> = groups.iter().map(|g| g.get().unwrap()).collect();
    /// assert_eq!(order, vec!["Anual", "Año", "Café", "Nube", "Ñu", "Oso"]);
    /// ```
    pub fn collation_key(&self, language: &impl LangId) -> String {
        language.collation_key(self.lookup(language).unwrap_or_default())
    }

    // Los argumentos para Fluent, si los hay. Con `escape`, los de texto se escapan para
    // `markup()`.
    fn fluent_args(
        &self,
        language: &impl LangId,
        escape: bool,
    ) -> Option<HashMap<CowStr, FluentValue<'_>>> {
        (!self.args.is_empty()).then(|| {
            let mut args = HashMap::with_capacity(self.args.len());
            for (k, v) in self.args.iter() {
                args.insert(k.clone(), v.to_fluent(language, escape));
            }
            args
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // `needs_escape()` must flag every character that Maud escapes; otherwise `markup()` would
    // interpolate it unescaped. Compares every character up to U+02FF with Maud's own escaping.
    #[test]
    fn needs_escape_matches_maud() {
        for c in (0..=0x2ffu32).filter_map(char::from_u32) {
            let text = c.to_string();
            let escaped = text.as_str().render().into_string();
            assert_eq!(needs_escape(&text), escaped != text, "mismatch for {c:?}");
        }
    }
}
