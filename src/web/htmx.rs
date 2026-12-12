// Lo que el núcleo sabe del protocolo de HTMX, todo en este módulo.
//
// El núcleo no carga HTMX ni su JavaScript, ni ofrece API para usarlo: todo eso es de la extensión
// `pagetop-htmx`. Sólo reconoce sus cabeceras, para responder bien a quien las envía, y declara en
// `<body>` la marca de la página (`hx-headers`), para que HTMX la envíe sin más JavaScript (ver
// "Páginas de otro usuario" en la doc de `web`). Vale igual si HTMX lo carga `pagetop-htmx` o la
// propia aplicación.
//
// Cualquier otro uso de HTMX en el núcleo va aquí y debe caber en esta descripción. La única
// excepción es el nombre del atributo `hx-headers`, que `Page` escribe en `html!` (lo exige
// literal) y comprueba que las propiedades del `<body>` no repitan.

use crate::web::http::{HeaderMap, HeaderName};
use crate::{CowStr, util};

const REQUEST: HeaderName = HeaderName::from_static("hx-request");
const HISTORY_RESTORE: HeaderName = HeaderName::from_static("hx-history-restore-request");
const REDIRECT: HeaderName = HeaderName::from_static("hx-redirect");
const LOCATION: HeaderName = HeaderName::from_static("hx-location");

// Cabecera de respuesta que hace a HTMX recargar la página entera.
pub(crate) const REFRESH: HeaderName = HeaderName::from_static("hx-refresh");

// Si la petición la envía HTMX (`HX-Request: true`).
pub(crate) fn is_request(headers: &HeaderMap) -> bool {
    headers
        .get(REQUEST)
        .is_some_and(|value| value.as_bytes() == b"true")
}

// Si HTMX pide la página entera para restaurar el historial (`HX-History-Restore-Request: true`).
pub(crate) fn is_history_restore(headers: &HeaderMap) -> bool {
    headers
        .get(HISTORY_RESTORE)
        .is_some_and(|value| value.as_bytes() == b"true")
}

// Si la respuesta lleva a HTMX a otra página (`HX-Redirect` o `HX-Location`).
pub(crate) fn is_redirect(headers: &HeaderMap) -> bool {
    headers.contains_key(REDIRECT) || headers.contains_key(LOCATION)
}

// Valor de `hx-headers` en el `<body>` de una página pintada para el usuario `user_id`.
pub(crate) fn expected_user_headers(user_id: Option<i32>) -> CowStr {
    match user_id {
        None => CowStr::Borrowed(r#"{"PageTop-Expected-User":""}"#),
        Some(id) => {
            let mut buffer = itoa::Buffer::new();
            let id = buffer.format(id);
            CowStr::Owned(util::join!(r#"{"PageTop-Expected-User":""#, id, r#""}"#))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::web::http::HeaderValue;

    fn headers(name: &'static str, value: &'static str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(name, HeaderValue::from_static(value));
        headers
    }

    #[test]
    fn only_hx_request_true_is_an_htmx_request() {
        assert!(is_request(&headers("hx-request", "true")));
        assert!(!is_request(&headers("hx-request", "false")));
        assert!(!is_request(&HeaderMap::new()));
    }

    #[test]
    fn only_a_true_restore_header_restores_the_history() {
        assert!(is_history_restore(&headers(
            "hx-history-restore-request",
            "true"
        )));
        assert!(!is_history_restore(&headers(
            "hx-history-restore-request",
            "false"
        )));
        assert!(!is_history_restore(&headers("hx-request", "true")));
    }

    #[test]
    fn hx_redirect_and_hx_location_are_redirects() {
        assert!(is_redirect(&headers("hx-redirect", "/next")));
        assert!(is_redirect(&headers("hx-location", "/next")));
        assert!(!is_redirect(&headers("hx-refresh", "true")));
    }

    #[test]
    fn the_page_declares_the_mark_for_htmx() {
        assert_eq!(
            expected_user_headers(None),
            r#"{"PageTop-Expected-User":""}"#
        );
        assert_eq!(
            expected_user_headers(Some(42)),
            r#"{"PageTop-Expected-User":"42"}"#
        );
    }
}
