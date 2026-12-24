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
//! La macro declara también la función `t()`, que traduce con las claves de esos recursos.
//! Declarada en la raíz del *crate*, se usa en cualquiera de sus módulos con `use crate::t;`:
//!
//! ```rust,no_run
//! # use pagetop::prelude::*;
//! # include_locales!(LOCALES_SAMPLE);
//! let hello = t("hello-user").with_arg("userName", "Ana");
//! ```
//!
//! `t("hello-user")` equivale a `Lc::t("hello-user", &LOCALES_SAMPLE)`. Dónde declararla y qué
//! cuidar, en [`include_locales!`](crate::include_locales).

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
/// - `$core_locales`, que añade un conjunto de traducciones que se cargan para **todos** los
///   idiomas. Sirve para definir textos comunes que no tienen por qué duplicarse en cada
///   subdirectorio de idioma.
///
/// Cada extensión o tema puede definir sus propios recursos de traducción usando esta macro. Para
/// más detalles sobre el sistema de localización consulta el módulo [`locale`](crate::locale).
///
/// # Qué declara
///
/// La macro declara dos elementos en el módulo donde se invoca, los dos con alcance de *crate*
/// (`pub(crate)`):
///
/// - La variable estática `$LOCALES`, con las traducciones.
/// - La función `t(key)`, que crea un [`Lc`](crate::locale::Lc) con una clave de esas
///   traducciones. Es el atajo de [`Lc::t()`](crate::locale::Lc::t) para el propio *crate*:
///   `t("greeting")` equivale a `Lc::t("greeting", &LOCALES_SAMPLE)`. La clave puede ser un
///   literal o una cadena que se calcula, como `t(util::join!("color-", name))`.
///
/// Dentro del *crate* se traduce siempre con `t()`. Si no se usa, no hay aviso de código sin usar.
///
/// # Dónde se declara
///
/// Una sola vez, en la raíz del *crate* (`lib.rs`, o `main.rs` en una aplicación sin biblioteca),
/// para que las traducciones y `t()` estén al alcance de todos sus módulos:
///
/// - En la raíz, `t()` se usa directamente.
/// - En cualquier otro módulo, se importa con `use crate::t;`.
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// // En la raíz del crate:
/// include_locales!(LOCALES_SAMPLE);
///
/// fn welcome(name: &str) -> Lc {
///     t("welcome").with_arg("name", name.to_owned())
/// }
///
/// // En cualquier otro módulo:
/// mod notices {
///     use pagetop::prelude::*;
///
///     use crate::t;
///
///     pub fn count(total: u32) -> Lc {
///         t("notices").with_number("total", total)
///     }
/// }
/// # fn main() {}
/// ```
///
/// Al declarar `t`, la macro no compila dos veces en un mismo módulo, ni en uno que ya declare o
/// importe por su nombre una función, una constante o una variable estática `t`. Y dentro del
/// ámbito de una variable llamada `t` (`|t| ...`, `for t in ...`), la variable tapa la función: hay
/// que renombrar la variable.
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
/// Uso indicando recursos comunes (además de `"src/locale"`):
///
/// ```rust,ignore
/// include_locales!(LOCALES_SAMPLE, "src/core-locale");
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

        // Sin `allow(dead_code)`, avisaría en todo crate que declare traducciones y no use `t()`.
        #[allow(dead_code)]
        pub(crate) fn t(key: impl Into<$crate::CowStr>) -> $crate::locale::Lc {
            $crate::locale::Lc::t(key, &$LOCALES)
        }
    };
}
