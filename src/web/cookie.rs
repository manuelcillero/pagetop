use crate::web::http::{HeaderMap, header};
use crate::{global, trace, util};

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use std::fmt::Write;
use std::sync::LazyLock;

// Longitud máxima del prefijo de las *cookies*. Acota lo que añade a cada *cookie* de cada petición
// y permite componer en la pila el nombre de las de los listados.
pub(crate) const PREFIX_MAX_LEN: usize = 32;

// Prefijo cuando el nombre de la aplicación no deja ninguno.
const FALLBACK_PREFIX: &str = "pagetop";

// Va delante del nombre de las *cookies* de toda la aplicación cuando son `Secure` (ver
// `secure()`): el navegador sólo admite la *cookie* si llega por HTTPS, con `Secure` y `Path=/` y
// sin `Domain`, así que ningún otro servidor puede colocarla.
const HOST_PREFIX: &str = "__Host-";

// Prefijo de las *cookies* de la aplicación: `cookie_prefix` de `[server]` o, si está vacío, el que
// se deriva de `name` de `[app]`.
static PREFIX: LazyLock<String> = LazyLock::new(|| {
    let configured = &global::SETTINGS.server.cookie_prefix;
    if configured.is_empty() {
        derive_prefix(&global::SETTINGS.app.name).unwrap_or_else(|| FALLBACK_PREFIX.to_owned())
    } else {
        configured.clone()
    }
});

// Fija el prefijo al arrancar e indica en las trazas de dónde sale; avisa si el nombre de la
// aplicación no deja ninguno y se usa el de respaldo, que comparten todas las aplicaciones en esa
// situación.
pub(crate) fn init() {
    let prefix = PREFIX.as_str();
    let name = &global::SETTINGS.app.name;
    if !global::SETTINGS.server.cookie_prefix.is_empty() {
        trace::debug!("Cookie prefix \"{prefix}\" (from config)");
    } else if derive_prefix(name).is_some() {
        trace::debug!("Cookie prefix \"{prefix}\" (from app name: \"{name}\")");
    } else {
        trace::warn!(
            "Cookie prefix \"{prefix}\" (fallback, app name \"{name}\" has no ASCII letters or \
             digits). Set [server].cookie_prefix"
        );
    }
}

// Prefijo de las *cookies* de la aplicación.
pub(crate) fn prefix() -> &'static str {
    &PREFIX
}

/// Devuelve el nombre de una *cookie* de la aplicación que vale para todas sus rutas.
///
/// Es el prefijo de la aplicación, `_` y `suffix`. En una aplicación llamada «Gestión de equipos»,
/// `cookie_name("theme")` devuelve `gestion_de_equipos_theme`. Si las *cookies* son `Secure` (con
/// [`secure_cookies`](crate::global::ServerSettings::secure_cookies) de `[server]` activado o con
/// HTTPS en el propio servidor, ver [`TlsSettings`](crate::global::TlsSettings)), lleva además
/// `__Host-` delante (`__Host-gestion_de_equipos_theme`): el navegador sólo acepta la
/// *cookie* si la crea la propia aplicación por HTTPS para todas sus rutas, así que otro servidor
/// del mismo dominio (otro subdominio) no puede colocar una con ese nombre.
///
/// El prefijo es [`cookie_prefix`](crate::global::ServerSettings::cookie_prefix) de `[server]` o,
/// si no se indica, el que se deriva del nombre de la aplicación (ver
/// [*Cookies*](crate::web#cookies)). Así, dos aplicaciones con prefijos distintos en el mismo
/// servidor no se pisan las *cookies*, aunque el navegador se las envíe a las dos.
///
/// - `suffix` sólo puede contener minúsculas ASCII, cifras y `_`.
/// - La *cookie* debe crearse con [`cookie_header()`] y la ruta `"/"`: con `__Host-` delante, el
///   navegador rechaza cualquier otra.
///
/// Compone el nombre en cada llamada; si se usa en cada petición, conviene guardarlo una vez:
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// use std::sync::LazyLock;
///
/// static THEME_COOKIE: LazyLock<String> = LazyLock::new(|| web::cookie_name("theme"));
///
/// fn remember_theme(theme: &str) -> String {
///     web::cookie_header(&THEME_COOKIE, theme, "/", Some(31_536_000))
/// }
/// ```
pub fn cookie_name(suffix: &str) -> String {
    debug_assert!(
        !suffix.is_empty()
            && suffix
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
        "cookie_name(): invalid suffix {suffix:?}, expected lowercase ASCII letters, digits and `_`"
    );
    compose(prefix(), suffix, secure(&global::SETTINGS.server))
}

// Si las *cookies* van con `Secure` (y las de toda la aplicación, con `__Host-`): con
// `secure_cookies` o cuando el propio servidor atiende HTTPS.
fn secure(server: &global::ServerSettings) -> bool {
    server.secure_cookies || server.tls.mode != global::TlsMode::Off
}

fn compose(prefix: &str, suffix: &str, secure: bool) -> String {
    let host = if secure { HOST_PREFIX } else { "" };
    util::join!(host, prefix, "_", suffix)
}

// Prefijo que se deriva del nombre de la aplicación: sin tildes ni otros diacríticos
// (descomposición NFD), en minúsculas, con `_` en lugar de lo que no sea una letra o una cifra
// ASCII, sin repetirlo ni en los extremos, y con `PREFIX_MAX_LEN` caracteres como mucho. `None` si
// no queda nada, como en un nombre sin letras latinas.
fn derive_prefix(name: &str) -> Option<String> {
    let mut prefix = String::with_capacity(PREFIX_MAX_LEN);
    let mut separate = false;
    for c in name.nfd().filter(|&c| !is_combining_mark(c)) {
        if !c.is_ascii_alphanumeric() {
            separate = !prefix.is_empty();
            continue;
        }
        if prefix.len() + usize::from(separate) >= PREFIX_MAX_LEN {
            break;
        }
        if separate {
            prefix.push('_');
            separate = false;
        }
        prefix.push(c.to_ascii_lowercase());
    }
    (!prefix.is_empty()).then_some(prefix)
}

// Si `prefix` vale como `cookie_prefix` de `[server]`: lo mismo que puede salir del nombre de la
// aplicación, para que cualquier nombre compuesto con él sea válido, también con `__Host-` delante.
pub(crate) fn is_valid_prefix(prefix: &str) -> bool {
    prefix.len() <= PREFIX_MAX_LEN
        && prefix.split('_').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// Devuelve el valor de una cabecera `Set-Cookie` con los atributos comunes de PageTop.
///
/// Toda *cookie* lleva `HttpOnly`, para que el código JavaScript de la página no pueda leerla, y
/// `SameSite=Lax`, para que el navegador no la envíe en las peticiones que otros sitios hacen a la
/// aplicación, salvo cuando llevan al usuario a una de sus páginas con `GET` (al seguir un enlace,
/// por ejemplo). Lleva además `Secure` si está activado
/// [`secure_cookies`](crate::global::ServerSettings::secure_cookies) en `[server]` o si el propio
/// servidor atiende HTTPS (ver [`TlsSettings`](crate::global::TlsSettings)).
///
/// - `name` y `value` sólo pueden contener caracteres válidos en una *cookie* (RFC 6265), y `path`
///   no puede contener `;`. La función no los comprueba ni los codifica: un `;` añadiría atributos
///   a la *cookie*. Para una *cookie* de toda la aplicación, el nombre se obtiene con
///   [`cookie_name()`], que le añade el prefijo de la aplicación.
/// - `path` es la ruta a partir de la cual el navegador envía la *cookie*, `"/"` para toda la
///   aplicación.
/// - `max_age` son los segundos que dura. Con `None` es una *cookie* de sesión, que el navegador
///   borra al cerrarse; con `Some(0)` borra la que tenga el navegador con el mismo nombre y ruta.
///
/// Es la función que usan las *cookies* de PageTop y de sus extensiones propias, para que todas
/// sigan el mismo criterio. Cualquier *cookie* nueva debe cumplir además los criterios de
/// [*Cookies*](crate::web#cookies) para no requerir la aceptación del usuario.
///
/// ```rust
/// # use pagetop::prelude::*;
/// let name = web::cookie_name("theme");
/// let cookie = web::cookie_header(&name, "dark", "/", Some(3600));
/// assert!(cookie.starts_with(&format!("{name}=dark; Path=/; HttpOnly; SameSite=Lax")));
/// assert!(cookie.ends_with("; Max-Age=3600"));
/// ```
pub fn cookie_header(name: &str, value: &str, path: &str, max_age: Option<u64>) -> String {
    debug_assert!(
        !name.starts_with(HOST_PREFIX) || path == "/",
        "cookie_header(): cookie {name:?} needs the path \"/\", the browser rejects a `__Host-` \
         cookie with any other"
    );
    build(name, value, path, max_age, secure(&global::SETTINGS.server))
}

fn build(name: &str, value: &str, path: &str, max_age: Option<u64>, secure: bool) -> String {
    let mut cookie = String::with_capacity(name.len() + value.len() + path.len() + 64);
    cookie.push_str(name);
    cookie.push('=');
    cookie.push_str(value);
    cookie.push_str("; Path=");
    cookie.push_str(path);
    cookie.push_str("; HttpOnly; SameSite=Lax");
    if secure {
        cookie.push_str("; Secure");
    }
    if let Some(secs) = max_age {
        // Escribir en un `String` nunca falla.
        let _ = write!(cookie, "; Max-Age={secs}");
    }
    cookie
}

// Valor de la *cookie* `name`, si la petición la trae, sin validar toda la cabecera. Con HTTP/2 el
// navegador puede repartir las *cookies* en varias cabeceras `cookie`.
pub(crate) fn cookie_value<'a>(headers: &'a HeaderMap, name: &[u8]) -> Option<&'a [u8]> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .flat_map(|value| value.as_bytes().split(|&b| b == b';'))
        .filter_map(|part| part.trim_ascii().strip_prefix(name)?.strip_prefix(b"="))
        .find(|value| !value.is_empty())
}

// Separa el valor de una *cookie* ligada al usuario que la guardó en ese usuario (`None` si era
// anónimo) y lo que guarda: `<id>:<valor>`, o `:<valor>` sin usuario. `None` si no tiene esa forma.
// Así la guardan el estado de los listados y la densidad elegida en ellos.
pub(crate) fn split_owner(value: &str) -> Option<(Option<i32>, &str)> {
    let (owner, rest) = value.split_once(':')?;
    let owner = match owner {
        "" => None,
        id => Some(id.parse().ok()?),
    };
    Some((owner, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_owner_of_a_value_is_kept_apart_from_it() {
        assert_eq!(split_owner("42:q=a:b"), Some((Some(42), "q=a:b")));
        assert_eq!(split_owner(":q=acer"), Some((None, "q=acer")));
        // Without an owner (saved before values had one) or with a broken one, there is no value.
        assert_eq!(split_owner("q=acer"), None);
        assert_eq!(split_owner("q=a:b"), None);
        assert_eq!(split_owner("x1:q=acer"), None);
    }

    #[test]
    fn session_cookie_without_secure() {
        assert_eq!(
            build("app_list_x", "q=a", "/items", None, false),
            "app_list_x=q=a; Path=/items; HttpOnly; SameSite=Lax"
        );
    }

    #[test]
    fn secure_goes_before_max_age() {
        assert_eq!(
            build("__Host-app_session", "sid", "/", Some(1_209_600), true),
            "__Host-app_session=sid; Path=/; HttpOnly; SameSite=Lax; Secure; Max-Age=1209600"
        );
    }

    #[test]
    fn expired_cookie_keeps_secure() {
        assert_eq!(
            build("__Host-app_flash", "", "/", Some(0), true),
            "__Host-app_flash=; Path=/; HttpOnly; SameSite=Lax; Secure; Max-Age=0"
        );
    }

    #[test]
    fn names_take_the_host_prefix_only_with_secure_cookies() {
        assert_eq!(compose("app", "session", false), "app_session");
        assert_eq!(compose("app", "session", true), "__Host-app_session");
    }

    #[test]
    fn cookies_are_secure_whenever_the_server_itself_serves_https() {
        let mut server = global::ServerSettings::default();
        assert!(!secure(&server));
        server.secure_cookies = true;
        assert!(secure(&server));
        // With HTTPS served by the application, `secure_cookies = false` does not apply.
        server.secure_cookies = false;
        for mode in [global::TlsMode::Files, global::TlsMode::SelfSigned] {
            server.tls.mode = mode;
            assert!(secure(&server));
        }
    }

    #[test]
    fn prefix_is_derived_from_the_app_name() {
        assert_eq!(derive_prefix("Hemune").as_deref(), Some("hemune"));
        assert_eq!(derive_prefix("PageTop App").as_deref(), Some("pagetop_app"));
        assert_eq!(derive_prefix("Zenso 2").as_deref(), Some("zenso_2"));
        // Diacritics are dropped, and runs of other characters become a single `_`, never at the
        // ends.
        assert_eq!(
            derive_prefix("  ¡Gestión -- de  Equipos! ").as_deref(),
            Some("gestion_de_equipos")
        );
        assert_eq!(derive_prefix("Ñandú").as_deref(), Some("nandu"));
        // Letters with no ASCII base are separators too.
        assert_eq!(derive_prefix("Straße").as_deref(), Some("stra_e"));
    }

    #[test]
    fn names_without_ascii_letters_or_digits_give_no_prefix() {
        assert_eq!(derive_prefix(""), None);
        assert_eq!(derive_prefix("Учёт"), None);
        assert_eq!(derive_prefix("会計 · 管理"), None);
    }

    #[test]
    fn long_names_are_cut_without_a_trailing_separator() {
        let long = derive_prefix("Sistema de información para la gestión de redes").unwrap();
        assert_eq!(long, "sistema_de_informacion_para_la_g");
        assert_eq!(long.len(), PREFIX_MAX_LEN);
        // A word that would start right at the limit is left out with its separator.
        let name = format!("{} b", "a".repeat(PREFIX_MAX_LEN - 1));
        assert_eq!(
            derive_prefix(&name).unwrap(),
            "a".repeat(PREFIX_MAX_LEN - 1)
        );
    }

    #[test]
    fn derived_prefixes_are_valid_prefixes() {
        for name in [
            "Hemune",
            "  ¡Gestión -- de  Equipos! ",
            "Sistema de información para la",
        ] {
            assert!(is_valid_prefix(&derive_prefix(name).unwrap()), "{name}");
        }
    }

    #[test]
    fn valid_prefixes_are_lowercase_words_joined_by_underscores() {
        assert!(is_valid_prefix("hemune"));
        assert!(is_valid_prefix("app_2"));
        assert!(is_valid_prefix(&"a".repeat(PREFIX_MAX_LEN)));
        for invalid in [
            "",
            "Hemune",
            "_app",
            "app_",
            "app__x",
            "app-x",
            "app x",
            "__Host-app",
        ] {
            assert!(!is_valid_prefix(invalid), "{invalid}");
        }
        assert!(!is_valid_prefix(&"a".repeat(PREFIX_MAX_LEN + 1)));
    }
}
