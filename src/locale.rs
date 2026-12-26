//! Localización (L10n).
//!
//! PageTop utiliza las especificaciones de [Fluent](https://www.projectfluent.org/) para la
//! localización de aplicaciones, y aprovecha [fluent-templates](https://docs.rs/fluent-templates/)
//! para integrar los recursos de traducción directamente en el binario de la aplicación.
//!
//! # Sintaxis Fluent (FTL)
//!
//! El formato empleado para describir los recursos de traducción se denomina
//! [FTL](https://www.projectfluent.org/fluent/guide/). Está diseñado para ser legible y expresivo,
//! permitiendo representar construcciones complejas del lenguaje natural como el género, el plural
//! o las conjugaciones verbales.
//!
//! # Recursos Fluent
//!
//! Por defecto, las traducciones están en el directorio `src/locale`, con subdirectorios para cada
//! [Identificador de Idioma Unicode](https://unicode.org/reports/tr35/tr35.html#Unicode_language_identifier)
//! válido. Podríamos tener una estructura como esta:
//!
//! ```text
//! src/locale/
//!      ├── common.ftl
//!      ├── en-US/
//!      │   ├── default.ftl
//!      │   └── main.ftl
//!      ├── es-ES/
//!      │   ├── default.ftl
//!      │   └── main.ftl
//!      ├── es-MX/
//!      │   ├── default.ftl
//!      │   └── main.ftl
//!      └── fr-FR/
//!          ├── default.ftl
//!          └── main.ftl
//! ```
//!
//! Ejemplo de un archivo en `src/locale/en-US/main.ftl`:
//!
//! ```text
//! hello-world = Hello world!
//! hello-user = Hello, {$userName}!
//! shared-photos =
//!     {$userName} {$photoCount ->
//!         [one] added a new photo
//!        *[other] added {$photoCount} new photos
//!     } of {$userGender ->
//!         [male] him and his family
//!         [female] her and her family
//!        *[other] the family
//!     }.
//! ```
//!
//! Y su archivo equivalente para español en `src/locale/es-ES/main.ftl`:
//!
//! ```text
//! hello-world = ¡Hola, mundo!
//! hello-user = ¡Hola, {$userName}!
//! shared-photos =
//!     {$userName} {$photoCount ->
//!         [one] ha añadido una nueva foto
//!        *[other] ha añadido {$photoCount} nuevas fotos
//!     } de {$userGender ->
//!         [male] él y su familia
//!         [female] ella y su familia
//!        *[other] la familia
//!     }.
//! ```
//!
//!
//! # Cómo aplicar la localización en tu código
//!
//! Una vez creado el directorio con los recursos FTL, basta con usar la macro
//! [`include_locales!`](crate::include_locales) para integrarlos en la aplicación.
//!
//! Si los recursos se encuentran en el directorio por defecto `src/locale` del *crate*, sólo hay
//! que declarar:
//!
//! ```rust,no_run
//! # use pagetop::prelude::*;
//! include_locales!(LOCALES_SAMPLE);
//! ```
//!
//! Si están ubicados en otro directorio, se puede usar la forma:
//!
//! ```rust,ignore
//! include_locales!(LOCALES_SAMPLE from "ruta/a/las/traducciones");
//! ```
//!
//! Y *voilà*, sólo queda operar con los idiomas soportados por PageTop usando [`Locale`] y traducir
//! textos con [`Lc`].
//!
//! Los textos se traducen con la macro [`t!`](crate::t), que llega con el preludio: `t!("clave")`
//! traduce con las claves de esos recursos.
//!
//! ```rust,no_run
//! # use pagetop::prelude::*;
//! include_locales!(LOCALES_SAMPLE);
//!
//! fn hello(name: &str) -> Lc {
//!     t!("hello-user").with_arg("userName", name.to_owned())
//! }
//! # fn main() {}
//! ```
//!
//! `t!("hello-user")` equivale a `Lc::t("hello-user", &LOCALES_SAMPLE)`. Dónde declarar los
//! recursos y qué cuidar, en [`include_locales!`](crate::include_locales).

pub use fluent_templates;
pub use unic_langid::{CharacterDirection, LanguageIdentifier};

use unic_langid::langid;

mod languages;

mod definition;
pub use definition::{LangId, LangIdExt, Locale};

mod request;
pub use request::RequestLocale;

mod lc;
pub use lc::Lc;

// **< include_locales! >***************************************************************************

/// Incluye un conjunto de recursos **Fluent** con textos de traducción propios.
///
/// Esta macro integra en el binario de la aplicación los archivos FTL ubicados en los siguientes
/// directorios opcionales de recursos Fluent:
///
/// - `$dir_locales`, con los subdirectorios de cada idioma. Por ejemplo, `"files/ftl"` o
///   `"assets/translations"`. Si no se indica, se usará el directorio por defecto `"src/locale"`.
/// - `$core_locales`, un archivo FTL que se carga para **todos** los idiomas, con los textos que
///   no cambian con el idioma (un nombre propio, una marca), para no repetirlos en el subdirectorio
///   de cada uno.
///
/// Cada extensión o tema puede definir sus propios recursos de traducción usando esta macro. Para
/// más detalles sobre el sistema de localización consulta el módulo [`locale`](crate::locale).
///
/// # Qué declara
///
/// La macro declara la variable estática `$LOCALES`, con las traducciones y alcance de *crate*
/// (`pub(crate)`), y un alias oculto con el que la macro [`t!`](crate::t) la encuentra sin
/// nombrarla. Dentro del *crate* se traduce siempre con `t!("clave")`, que equivale a
/// `Lc::t("clave", &LOCALES_SAMPLE)`.
///
/// # Dónde se declara
///
/// Una sola vez, en la raíz del *crate* (`lib.rs`, o `main.rs` en una aplicación sin biblioteca),
/// porque `t!` busca allí las traducciones. La macro `t!` llega con el preludio, así que sirve
/// igual en todos sus módulos:
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// // En la raíz del crate:
/// include_locales!(LOCALES_SAMPLE);
///
/// fn welcome(name: &str) -> Lc {
///     t!("welcome").with_arg("name", name.to_owned())
/// }
///
/// // En cualquier otro módulo:
/// mod notices {
///     use pagetop::prelude::*;
///
///     pub fn count(total: u32) -> Lc {
///         t!("notices").with_number("total", total)
///     }
/// }
/// # fn main() {}
/// ```
///
/// Declarada en otro módulo, `t!("clave")` no compila, porque no encuentra las traducciones en la
/// raíz; declarada dos veces, no compila el alias.
///
/// Cada prueba de `tests/`, cada ejemplo de `examples/` y cada ejemplo de la documentación es un
/// *crate* aparte: si usa `t!`, declara sus propias traducciones. Un ejemplo de la documentación
/// necesita además su propio `fn main()`, porque rustdoc mete en uno el ejemplo que no lo tiene, y
/// entonces la macro ya no está en la raíz.
///
/// # Ejemplos
///
/// Uso básico con el directorio por defecto `"src/locale"`:
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// include_locales!(LOCALES_SAMPLE);
/// ```
///
/// Uso con un archivo para todos los idiomas (además de `"src/locale"`):
///
/// ```rust,ignore
/// include_locales!(LOCALES_SAMPLE, "src/core-locale.ftl");
/// ```
///
/// Uso con un directorio de recursos Fluent alternativo:
///
/// ```rust,ignore
/// include_locales!(LOCALES_SAMPLE from "ruta/a/las/traducciones");
/// ```
#[macro_export]
macro_rules! include_locales {
    ( $LOCALES:ident $(, $core_locales:literal)? ) => {
        $crate::include_locales!($LOCALES from "src/locale" $(, $core_locales)?);
    };
    ( $LOCALES:ident from $dir_locales:literal $(, $core_locales:literal)? ) => {
        $crate::locale::fluent_templates::static_loader! {
            pub(crate) static $LOCALES = {
                locales: $dir_locales,
                $( core_locales: $core_locales, )?
                fallback_language: "en-US",
                // Se desactiva la inserción de marcas de aislamiento Unicode (FSI/PDI) en los
                // argumentos para mejorar la legibilidad y la compatibilidad en ciertos contextos
                // de renderizado.
                customise: |bundle| bundle.set_use_isolating(false),
            };
        }

        // Nombre fijo con el que `t!` encuentra las traducciones en la raíz del crate. Sin
        // `allow(unused_imports)`, avisaría en todo crate que declare traducciones y no use `t!`.
        #[doc(hidden)]
        #[allow(unused_imports)]
        pub(crate) use $LOCALES as __LOCALES;
    };
}

// **< t! >*****************************************************************************************

/// Crea un texto localizado ([`Lc`](crate::locale::Lc)) con una clave de traducción.
///
/// `t!("clave")` traduce con las claves del propio *crate*, las que declara
/// [`include_locales!`](crate::include_locales) en su raíz. Equivale a
/// [`Lc::t("clave", &LOCALES_SAMPLE)`](crate::locale::Lc::t).
///
/// La clave puede ser un literal o una cadena que se calcula, como
/// `t!(util::join!("color-", name))`. El resultado es un `Lc` como cualquier otro: admite
/// argumentos (`with_arg()`, `with_number()`...) y se traduce con `markup()`, `lookup()` o `get()`.
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// include_locales!(LOCALES_SAMPLE);
///
/// fn greeting(name: &str) -> Lc {
///     t!("greeting").with_arg("name", name.to_owned())
/// }
/// # fn main() {}
/// ```
///
/// Cada *crate* traduce sólo con sus claves: las de PageTop y las de otras extensiones no están a
/// su alcance. Así, una extensión se traduce a otro idioma con sus propios archivos, sin tocar
/// PageTop, y cada texto se traduce para la pantalla en que aparece. Un texto que se repite en
/// varios *crates* se traduce en cada uno aunque coincida, porque en otro idioma puede no
/// coincidir: «Active» es «Activo» para un usuario y «Activa» para una cuenta. Es lo que recomienda
/// la guía de buenas prácticas de localización de Mozilla, que creó Fluent:
/// [no reutilizar un texto en contextos distintos](https://mozilla-l10n.github.io/documentation/localization/dev_best_practices.html#dont-reuse-strings-in-different-contexts).
//
// `crate` (y no `$crate`) es deliberado: se resuelve en el crate que invoca la macro, donde
// `include_locales!` declara el alias. La coma final opcional es la que añade `rustfmt` al partir
// una llamada larga.
#[macro_export]
#[allow(clippy::crate_in_macro_def)]
macro_rules! t {
    ( $key:expr $(,)? ) => {
        $crate::locale::Lc::t($key, &crate::__LOCALES)
    };
}
