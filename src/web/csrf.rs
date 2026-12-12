// Protección frente a CSRF (*Cross-Site Request Forgery*) comprobando el origen de las peticiones,
// sin *tokens*, con el mismo criterio que `http.CrossOriginProtection` de Go:
//
// 1. Los métodos seguros (`GET`, `HEAD`, `OPTIONS`) se admiten siempre: no deben cambiar estado.
// 2. Con `Sec-Fetch-Site`, que envían todos los navegadores actuales, sólo se admiten `same-origin`
//    y `none` (dirección escrita a mano o marcador). `same-site` se rechaza también: una página en
//    otro subdominio no es la aplicación, y la cookie `SameSite=Lax` no la frena.
// 3. Sin `Sec-Fetch-Site` (navegadores antiguos, o HTTP sin cifrar fuera de `localhost`) decide
//    `Origin`, que debe coincidir con el servidor de la petición.
// 4. Sin ninguna de las dos no es un navegador (`curl`, otro servidor, las pruebas), o es uno de
//    hace años, anterior a enviar `Origin` en los `POST`. Un ataque CSRF necesita un navegador: se
//    admite.
//
// En los pasos 2 y 3 se admiten además los orígenes de `server.trusted_origins`.

use crate::global;
use crate::response::ErrorPage;
use crate::trace;
use crate::web::http::uri::Authority;
use crate::web::http::{HeaderMap, HeaderName, HeaderValue, Method, header};
use crate::web::{HttpRequest, Request, Response};

use axum::extract::FromRequestParts;
use axum::middleware::Next;
use axum::response::IntoResponse;

const SEC_FETCH_SITE: HeaderName = HeaderName::from_static("sec-fetch-site");

// Rechaza con `403` las peticiones de otro origen que puedan cambiar estado. Va por fuera del
// *middleware* de las extensiones, así que una petición rechazada no llega a cargar la sesión.
pub(crate) async fn reject_cross_origin(request: Request, next: Next) -> Response {
    if is_allowed(
        request.method(),
        request.headers(),
        request.uri().authority(),
    ) {
        return next.run(request).await;
    }
    trace::warn!(
        "Cross-origin request rejected: {} {} (Sec-Fetch-Site: {:?}, Origin: {:?})",
        request.method(),
        request.uri().path(),
        request.headers().get(SEC_FETCH_SITE),
        request.headers().get(header::ORIGIN),
    );
    let (mut parts, _) = request.into_parts();
    let Ok(request) = HttpRequest::from_request_parts(&mut parts, &()).await;
    ErrorPage::AccessDenied(request).into_response()
}

fn is_allowed(method: &Method, headers: &HeaderMap, authority: Option<&Authority>) -> bool {
    if matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) {
        return true;
    }
    // Una cabecera `Origin` ilegible no coincide con nada, pero sigue indicando un navegador.
    let origin = headers
        .get(header::ORIGIN)
        .map(|v| v.to_str().unwrap_or_default());
    if let Some(site) = headers.get(SEC_FETCH_SITE) {
        let site = site.as_bytes();
        return site == b"same-origin" || site == b"none" || origin.is_some_and(is_trusted);
    }
    let Some(origin) = origin else {
        return true;
    };
    is_same_host(origin, headers, authority) || is_trusted(origin)
}

// De dónde viene una petición según el navegador, con el criterio de los pasos 2 y 3. Lo usa la
// comprobación del usuario que espera cada página (`expected_user`).
pub(super) enum Source {
    // Una página de la propia aplicación: `Sec-Fetch-Site: same-origin` o, en los navegadores que
    // no lo envían, `Origin` con el servidor de la petición.
    OwnPage,
    // Otro origen, como otra aplicación de `server.trusted_origins` (si no es de confianza y la
    // petición puede cambiar algo, ya se ha rechazado).
    OtherOrigin,
    // Ninguna página: fuera del navegador (`curl`, otro servidor, las pruebas), o
    // `Sec-Fetch-Site: none` (dirección escrita a mano o marcador).
    Unknown,
}

pub(super) fn source(headers: &HeaderMap, authority: Option<&Authority>) -> Source {
    match headers.get(SEC_FETCH_SITE).map(HeaderValue::as_bytes) {
        Some(b"same-origin") => Source::OwnPage,
        Some(b"none") => Source::Unknown,
        Some(_) => Source::OtherOrigin,
        None => match headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
            Some(origin) if is_same_host(origin, headers, authority) => Source::OwnPage,
            Some(_) => Source::OtherOrigin,
            None => Source::Unknown,
        },
    }
}

// Si `origin` es el servidor de la petición. Con HTTP/2 el servidor llega en la URI (`:authority`)
// y no siempre en `Host`.
fn is_same_host(origin: &str, headers: &HeaderMap, authority: Option<&Authority>) -> bool {
    let host = authority
        .map(|a| a.as_str())
        .or_else(|| headers.get(header::HOST).and_then(|v| v.to_str().ok()));
    origin
        .split_once("://")
        .zip(host)
        .is_some_and(|((_, origin_host), host)| origin_host.eq_ignore_ascii_case(host))
}

// Los orígenes de confianza se normalizan en minúsculas al cargar la configuración.
fn is_trusted(origin: &str) -> bool {
    global::SETTINGS
        .server
        .trusted_origins
        .iter()
        .any(|trusted| trusted.eq_ignore_ascii_case(origin))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(headers: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in headers {
            map.insert(
                HeaderName::from_bytes(name.as_bytes()).unwrap(),
                value.parse().unwrap(),
            );
        }
        map
    }

    fn allowed(method: Method, headers: &[(&str, &str)], authority: Option<&str>) -> bool {
        let authority = authority.map(|a| a.parse().unwrap());
        is_allowed(&method, &map(headers), authority.as_ref())
    }

    fn source_of(headers: &[(&str, &str)], authority: Option<&str>) -> Source {
        let authority = authority.map(|a| a.parse().unwrap());
        source(&map(headers), authority.as_ref())
    }

    #[test]
    fn safe_methods_are_always_allowed() {
        let cross = [("sec-fetch-site", "cross-site")];
        assert!(allowed(Method::GET, &cross, None));
        assert!(allowed(Method::HEAD, &cross, None));
        assert!(allowed(Method::OPTIONS, &cross, None));
    }

    #[test]
    fn sec_fetch_site_decides_when_present() {
        assert!(allowed(
            Method::POST,
            &[("sec-fetch-site", "same-origin")],
            None
        ));
        assert!(allowed(Method::POST, &[("sec-fetch-site", "none")], None));
        // A sibling subdomain is "same-site" but not the application.
        assert!(!allowed(
            Method::POST,
            &[("sec-fetch-site", "same-site")],
            None
        ));
        assert!(!allowed(
            Method::PUT,
            &[("sec-fetch-site", "cross-site")],
            None
        ));
        // A matching Origin does not override a cross-site Sec-Fetch-Site.
        let headers = [
            ("sec-fetch-site", "cross-site"),
            ("origin", "http://example.com"),
        ];
        assert!(!allowed(Method::DELETE, &headers, Some("example.com")));
    }

    #[test]
    fn origin_must_match_the_host_without_sec_fetch_site() {
        let origin = [("origin", "https://example.com"), ("host", "example.com")];
        assert!(allowed(Method::POST, &origin, None));
        let origin = [("origin", "https://EXAMPLE.com:8443")];
        assert!(allowed(Method::POST, &origin, Some("example.com:8443")));
        let origin = [("origin", "https://evil.example"), ("host", "example.com")];
        assert!(!allowed(Method::POST, &origin, None));
        // Opaque origins (sandboxed iframes, some redirects).
        assert!(!allowed(
            Method::POST,
            &[("origin", "null"), ("host", "example.com")],
            None
        ));
        // An unreadable Origin is still a browser's, and matches nothing.
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, "example.com".parse().unwrap());
        headers.insert(
            header::ORIGIN,
            HeaderValue::from_bytes(b"https://ex\xe1mple.com").unwrap(),
        );
        assert!(!is_allowed(&Method::POST, &headers, None));
        // Without a known host nothing can match.
        assert!(!allowed(
            Method::PATCH,
            &[("origin", "https://example.com")],
            None
        ));
    }

    #[test]
    fn requests_without_browser_headers_are_allowed() {
        assert!(allowed(Method::POST, &[], None));
        assert!(allowed(Method::POST, &[("host", "example.com")], None));
    }

    #[test]
    fn the_source_is_an_own_page_another_origin_or_unknown() {
        let own = [("sec-fetch-site", "same-origin")];
        assert!(matches!(source_of(&own, None), Source::OwnPage));
        let typed = [("sec-fetch-site", "none")];
        assert!(matches!(source_of(&typed, None), Source::Unknown));
        for site in ["same-site", "cross-site"] {
            let other = [("sec-fetch-site", site)];
            assert!(
                matches!(source_of(&other, None), Source::OtherOrigin),
                "{site}"
            );
        }
        // `Sec-Fetch-Site` decides over `Origin`.
        let both = [
            ("sec-fetch-site", "same-site"),
            ("origin", "https://example.com"),
            ("host", "example.com"),
        ];
        assert!(matches!(source_of(&both, None), Source::OtherOrigin));

        // Without it, `Origin` against the server of the request, also from the URI (HTTP/2).
        let same = [("origin", "https://example.com"), ("host", "example.com")];
        assert!(matches!(source_of(&same, None), Source::OwnPage));
        let http2 = [("origin", "https://example.com")];
        assert!(matches!(
            source_of(&http2, Some("example.com")),
            Source::OwnPage
        ));
        let port = [
            ("origin", "https://example.com:8080"),
            ("host", "example.com"),
        ];
        assert!(matches!(source_of(&port, None), Source::OtherOrigin));
        assert!(matches!(
            source_of(&[("host", "example.com")], None),
            Source::Unknown
        ));
    }
}
