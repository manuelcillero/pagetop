use crate::{global, t, trace, util};

use super::languages::{LANGUAGES, SUPPORTED};
use super::{LanguageIdentifier, Lc, langid};

use std::sync::LazyLock;

// Identificador del idioma configurado para la aplicación, si es válido.
static CONFIG_LANGID: LazyLock<Option<&'static LanguageIdentifier>> = LazyLock::new(|| {
    Locale::resolve(global::SETTINGS.app.language.as_deref().unwrap_or("")).as_option()
});

// Identificador del idioma de respaldo (predefinido a `"en-US"`).
static FALLBACK_LANGID: LazyLock<LanguageIdentifier> = LazyLock::new(|| langid!("en-US"));

/// Representa el identificador de idioma [`LanguageIdentifier`] asociado a un recurso.
///
/// Este trait permite que distintas estructuras expongan su idioma de forma uniforme. Las
/// implementaciones deben garantizar que siempre se devuelve un identificador de idioma válido. Si
/// el recurso no tiene uno asignado, se puede devolver, si procede, el identificador de idioma por
/// defecto de la aplicación ([`Locale::default_langid()`]).
pub trait LangId {
    /// Devuelve el identificador de idioma asociado al recurso.
    fn langid(&self) -> &'static LanguageIdentifier;
}

/// Operaciones que dependen sólo del idioma, para cualquier [`LangId`].
///
/// Está implementado para todo lo que implementa [`LangId`] (un [`Locale`], el contexto de un
/// componente, una página...) y no se puede implementar aparte, así que el resultado depende sólo
/// del idioma, no de quién lo da. Llega con el preludio.
pub trait LangIdExt: LangId {
    /// Calcula la clave de un texto para ordenarlo alfabéticamente en el idioma.
    ///
    /// No distingue mayúsculas y, en general, tampoco acentos, para ordenar listados de forma
    /// natural para quien lee. Reduce a minúsculas y a su letra base las vocales con acento agudo,
    /// grave o circunflejo y con diéresis, `ã`, `õ`, `å` y `ç`, como las ordenan los idiomas que
    /// no las tienen por letras propias.
    ///
    /// Tiene en cuenta como caso especial la letra `ñ` en español. Se conserva como letra propia
    /// entre `n` y `o`. Por ahora no distingue entre idiomas; esta regla, específica del español,
    /// se aplica también a textos en cualquier otro idioma soportado. No supone un problema en la
    /// práctica porque `ñ` no aparece en el resto de idiomas salvo en préstamos puntuales, pero no
    /// es el criterio nativo de otras lenguas (en francés, italiano, alemán o portugués, por
    /// ejemplo, `ñ` no es una letra propia del alfabeto). Tampoco es el orden nativo de los
    /// idiomas que tienen por propia alguna de las letras que reduce, como la `å` en sueco o en
    /// danés, que va tras la `z`.
    ///
    /// El resultado es una clave a comparar con [`str::cmp()`] o [`String::cmp()`], no un texto
    /// para mostrar. Para un texto localizado, [`Lc::collation_key()`] da la de su traducción.
    ///
    /// # Ejemplo
    ///
    /// ```rust
    /// # use pagetop::prelude::*;
    /// let language = Locale::resolve("es-ES");
    /// let mut words = vec!["Ñu", "Nube", "Oso", "Café", "Anual", "Año"];
    /// words.sort_by_cached_key(|w| language.collation_key(w));
    /// assert_eq!(words, ["Anual", "Año", "Café", "Nube", "Ñu", "Oso"]);
    /// ```
    fn collation_key(&self, text: impl AsRef<str>) -> String {
        let text = text.as_ref();
        let mut key = String::with_capacity(text.len());
        for c in text.chars().flat_map(char::to_lowercase) {
            match c {
                'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => key.push('a'),
                'é' | 'è' | 'ë' | 'ê' => key.push('e'),
                'í' | 'ì' | 'ï' | 'î' => key.push('i'),
                'ó' | 'ò' | 'ö' | 'ô' | 'õ' => key.push('o'),
                'ú' | 'ù' | 'ü' | 'û' => key.push('u'),
                'ç' => key.push('c'),
                'ñ' => key.push_str("n\u{10ffff}"),
                _ => key.push(c),
            }
        }
        key
    }
}

impl<T: LangId + ?Sized> LangIdExt for T {}

/// Resultado de resolver un identificador de idioma.
///
/// Utiliza [`Locale::resolve()`] para transformar una cadena de idioma en un [`LanguageIdentifier`]
/// soportado por PageTop.
///
/// # Ejemplos
///
/// ```rust
/// # use pagetop::prelude::*;
/// // Coincidencia exacta.
/// let lang = Locale::resolve("es-ES");
/// assert_eq!(lang.langid().to_string(), "es-ES");
///
/// // Coincidencia parcial (retrocede al idioma base si no hay variante regional).
/// let lang = Locale::resolve("es-EC");
/// assert_eq!(lang.langid().to_string(), "es-ES"); // Porque "es-EC" no está soportado.
///
/// // Idioma no especificado.
/// let lang = Locale::resolve("");
/// assert_eq!(lang, Locale::Unspecified);
///
/// // Idioma no soportado.
/// let lang = Locale::resolve("ja-JP");
/// assert_eq!(lang, Locale::Unsupported("ja-JP".to_string()));
/// ```
///
/// Con la siguiente instrucción siempre se obtiene un [`LanguageIdentifier`] válido, ya sea porque
/// resuelve un idioma soportado o porque se aplica el idioma por defecto o, en último término, el
/// de respaldo (`"en-US"`):
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// // Idioma por defecto si no resuelve.
/// let lang = Locale::resolve("it-IT");
/// let langid = lang.langid();
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Locale {
    /// No se ha especificado ningún identificador de idioma.
    ///
    /// Se usa cuando la cadena de idioma está vacía o no se puede obtener un idioma válido de la
    /// petición HTTP.
    Unspecified,
    /// El identificador se ha resuelto a un idioma soportado por PageTop.
    ///
    /// Se utiliza cuando se encuentra un [`LanguageIdentifier`] en la lista de idiomas soportados
    /// por PageTop que coincide exactamente con el identificador de idioma (p. ej. `"es-ES"`) o
    /// con el identificador del idioma base (p. ej. `"es"`).
    Resolved(&'static LanguageIdentifier),
    /// El identificador de idioma no está soportado por PageTop.
    Unsupported(String),
}

impl Default for Locale {
    /// Resuelve al idioma por defecto y, si no está disponible, al idioma de respaldo (`"en-US"`).
    fn default() -> Self {
        Locale::Resolved(Locale::default_langid())
    }
}

impl Locale {
    /// Resuelve `language` y devuelve la variante [`Locale`] apropiada.
    ///
    /// - Si la cadena está vacía o contiene solo espacios, devuelve [`Locale::Unspecified`].
    /// - Si el idioma se reconoce (ya sea como código completo o como idioma base), devuelve
    ///   [`Locale::Resolved`].
    /// - En caso contrario, devuelve [`Locale::Unsupported`] con la cadena original.
    pub fn resolve(language: impl AsRef<str>) -> Self {
        let Some(language) = util::non_blank(language.as_ref()) else {
            return Self::Unspecified;
        };

        // Intenta aplicar coincidencia exacta con el código completo (p. ej. `"es-MX"`).
        let lang = language.to_ascii_lowercase();
        if let Some(langid) = LANGUAGES.get(lang.as_str()).map(|(langid, _)| langid) {
            return Self::Resolved(langid);
        }

        // Si la variante regional no existe, retrocede al idioma base (p. ej. `"es"`).
        if let Some((base_lang, _)) = lang.split_once('-')
            && let Some(langid) = LANGUAGES.get(base_lang).map(|(langid, _)| langid)
        {
            return Self::Resolved(langid);
        }

        // En caso contrario, indica que el idioma no está soportado.
        Self::Unsupported(language.to_string())
    }

    /// Devuelve el [`LanguageIdentifier`] si el idioma fue reconocido.
    ///
    /// Solo retorna `Some` si la variante es [`Locale::Resolved`]. En cualquier otro caso (por
    /// ejemplo, si el identificador es vacío o no está soportado), devuelve `None`.
    ///
    /// Este método es útil cuando se desea acceder directamente al idioma reconocido sin aplicar el
    /// idioma por defecto ni el de respaldo.
    ///
    /// # Ejemplo
    ///
    /// ```rust
    /// # use pagetop::prelude::*;
    /// let lang = Locale::resolve("es-ES").as_option();
    /// assert_eq!(lang.unwrap().to_string(), "es-ES");
    ///
    /// let lang = Locale::resolve("ja-JP").as_option();
    /// assert!(lang.is_none());
    /// ```
    #[inline]
    pub fn as_option(&self) -> Option<&'static LanguageIdentifier> {
        match self {
            Locale::Resolved(l) => Some(l),
            _ => None,
        }
    }

    /// Devuelve los idiomas soportados por PageTop con su nombre localizado, ordenados por
    /// identificador.
    ///
    /// Incluye una entrada por identificador canónico (p. ej. `"es-ES"`), sin los alias de idioma
    /// base (`"es"`) que [`Locale::resolve()`] también acepta. El nombre es, por tanto, el de la
    /// variante regional (p. ej. «Español (España)», no «Español»). Útil para ofrecer un
    /// selector de idioma.
    ///
    /// # Ejemplo
    ///
    /// ```rust
    /// # use pagetop::prelude::*;
    /// let codes: Vec<String> = Locale::supported_languages()
    ///     .iter()
    ///     .map(|(langid, _)| langid.to_string())
    ///     .collect();
    ///
    /// assert!(codes.contains(&"es-ES".to_string()));
    /// assert!(!codes.contains(&"es".to_string()));
    /// ```
    pub fn supported_languages() -> Vec<(&'static LanguageIdentifier, Lc)> {
        SUPPORTED
            .iter()
            .map(|(langid, key)| (*langid, t!(*key)))
            .collect()
    }

    // **< Locale HELPERS >*************************************************************************

    /// Inicializa el idioma por defecto que utilizará la aplicación.
    ///
    /// Debe llamarse durante la inicialización para indicar si el idioma por defecto procede de la
    /// configuración, de una configuración no válida o del idioma de respaldo.
    pub(crate) fn init() {
        match global::SETTINGS
            .app
            .language
            .as_deref()
            .and_then(util::non_blank)
        {
            Some(raw) => {
                if let Some(langid) = *CONFIG_LANGID {
                    trace::debug!("Default language \"{langid}\" (from config: \"{raw}\")");
                } else {
                    trace::warn!(
                        "Default language \"{}\" (fallback, invalid config: \"{raw}\")",
                        *FALLBACK_LANGID
                    );
                }
            }
            _ => trace::debug!(
                "Default language \"{}\" (fallback, no config)",
                *FALLBACK_LANGID
            ),
        }
    }

    /// Devuelve el identificador de idioma configurado explícitamente, si es válido.
    ///
    /// Si no se ha configurado un idioma por defecto o el valor no es válido, devuelve `None`.
    pub fn try_langid() -> Option<&'static LanguageIdentifier> {
        *CONFIG_LANGID
    }

    /// Devuelve siempre el identificador de idioma de respaldo (`"en-US"`).
    ///
    /// Es el idioma garantizado incluso cuando no haya configuración de la aplicación o cuando
    /// el valor configurado no sea válido.
    pub fn fallback_langid() -> &'static LanguageIdentifier {
        &FALLBACK_LANGID
    }

    /// Devuelve el identificador de idioma configurado o, en su defecto, el de respaldo.
    ///
    /// Este es el idioma que utiliza internamente [`Locale::default()`] y resulta útil como idioma
    /// base cuando no se dispone de un contexto más específico.
    pub fn default_langid() -> &'static LanguageIdentifier {
        (*CONFIG_LANGID).unwrap_or(&FALLBACK_LANGID)
    }
}

/// Permite a [`Locale`] actuar como proveedor de idioma.
///
/// Devuelve el [`LanguageIdentifier`] si la variante es [`Locale::Resolved`]; en caso contrario,
/// devuelve el idioma por defecto de la aplicación y, si tampoco está disponible, el idioma de
/// respaldo (`"en-US"`).
///
/// Resulta útil para usar un valor de [`Locale`] como fuente de traducción en [`Lc::lookup()`] o
/// [`Lc::markup()`].
///
/// [`Lc::lookup()`]: crate::locale::Lc::lookup
/// [`Lc::markup()`]: crate::locale::Lc::markup
impl LangId for Locale {
    #[inline]
    fn langid(&self) -> &'static LanguageIdentifier {
        match self {
            Locale::Resolved(l) => l,
            _ => Locale::default_langid(),
        }
    }
}
