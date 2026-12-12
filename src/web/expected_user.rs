// Usuario que espera cada página, el mismo para el que se pintó, para no aceptar lo que se envía
// desde la página de otro usuario.
//
// Ana tiene un formulario abierto en una pestaña y, en otra, cambia de usuario y entra Luis (o
// cierra sesión y entra con otra cuenta). La primera pestaña sigue con el formulario de Ana, pero
// el navegador ya envía la sesión de Luis: lo que se guardara desde ella quedaría a su nombre.
//
// Cada página declara el usuario que espera (el id del usuario para el que se pintó, vacío si es
// anónimo): `Form` lo añade como primer campo oculto de los formularios `POST`
// (`pagetop_expected_user`), y `Page` lo declara en `<body>` con `hx-headers` para que HTMX lo
// envíe en la cabecera `PageTop-Expected-User` de todas sus peticiones. Esta capa, entre el
// *middleware* de las extensiones (que resuelve `CurrentUser`) y el acceso de cada ruta, lo compara
// con el usuario de la sesión:
//
// - Comprueba las peticiones de HTMX, también con los métodos seguros, para que una página no
//   reciba fragmentos de otro usuario, y todas las que usan un método no seguro. No comprueba la
//   restauración del historial, que pide la página entera, como una navegación.
// - La marca es la cabecera, si llega, o el campo de un formulario: en un cuerpo `urlencoded`, en
//   cualquier posición; en uno `multipart`, sólo en la primera parte, donde la pone `Form` (un
//   campo de fuera del formulario asociado con `form=` que esté antes en la página va delante, y
//   con HTMX, también lo que añade `hx-include`). Con un método no seguro, el campo se quita del
//   cuerpo antes de llegar al *handler* allí donde se busca, también cuando decide la cabecera o
//   no se compara.
// - Lo que llega de otra aplicación de `server.trusted_origins` pasa sin comparar la marca: si la
//   lleva, es de un usuario de aquélla.
// - Sin marca, sólo se rechaza lo que llega de una página de la propia aplicación con la sesión
//   iniciada (con el criterio de la protección CSRF): sin sesión o fuera del navegador (`curl`,
//   otros servidores, las pruebas), pasa.
// - Si no coincide, HTMX recarga la página (`HX-Refresh`) con un aviso, y el resto recibe la página
//   409 (`ErrorPage::Conflict`).
//
// Va ligada al usuario, no a la sesión: quien vuelve a entrar con su cuenta no pierde sus
// formularios. Si la sesión con la que se pintó la página ha terminado, la página 409 y el aviso de
// HTMX lo dicen, y la página pide iniciarla de nuevo. No protege de ningún ataque (el id no es
// secreto, y de las peticiones de otros orígenes ya se ocupa la protección CSRF), sino de un envío
// hecho por error.

use crate::auth::CurrentUser;
use crate::core::component::{Context, MessageLevel};
use crate::locale::Lc;
use crate::response::{ErrorPage, ResponseExt};
use crate::web::http::request::Parts;
use crate::web::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use crate::web::{HttpRequest, IntoResponse, Request, Response};
use crate::{global, trace};

use axum::body::{Body, Bytes, HttpBody};
use http_body::{Frame, SizeHint};
use tower::{Layer, Service};

use super::{csrf, htmx};

use std::convert::Infallible;
use std::ops::Range;
use std::pin::Pin;
use std::task::{Context as TaskContext, Poll};

// Nombre del campo oculto que añade `Form`.
pub(crate) const FIELD: &str = "pagetop_expected_user";

// Cabecera que envía HTMX con la marca de `<body>` (ver `htmx::expected_user_headers()`).
const HEADER: HeaderName = HeaderName::from_static("pagetop-expected-user");

// Lo más que se lee de un cuerpo `multipart` para encontrar la marca en su primera parte. Un
// navegador la envía en poco más de cien bytes.
const MAX_FIRST_PART: usize = 1024;

// **< CheckLayer >*********************************************************************************

// Capa que rechaza lo que llega desde la página de otro usuario. Ver el comentario del módulo.
//
// Es un servicio de Tower y no `middleware::from_fn()` porque está en el camino de todas las
// peticiones y casi todas sólo la atraviesan (`GET` sin HTMX): así pasan al servicio interior sin
// reservar memoria. Con `from_fn()` costaba unos 0,5 µs más por petición.
#[derive(Clone)]
pub(crate) struct CheckLayer;

impl<S> Layer<S> for CheckLayer {
    type Service = Check<S>;

    fn layer(&self, inner: S) -> Self::Service {
        Check { inner }
    }
}

#[derive(Clone)]
pub(crate) struct Check<S> {
    inner: S,
}

impl<S> Service<Request> for Check<S>
where
    S: Service<Request, Response = Response, Error = Infallible> + Clone + Send + 'static,
    S::Future: Send + Unpin + 'static,
{
    type Response = Response;
    type Error = Infallible;
    type Future = CheckFuture<S::Future>;

    fn poll_ready(&mut self, cx: &mut TaskContext<'_>) -> Poll<Result<(), Infallible>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: Request) -> Self::Future {
        let not_safe = !matches!(
            *request.method(),
            Method::GET | Method::HEAD | Method::OPTIONS
        );
        // Una restauración del historial pide la página entera, como una navegación. HTMX 2 la
        // envía por defecto con `HX-Request`, pero sin `hx-headers`, y no atiende `HX-Refresh`.
        let htmx =
            htmx::is_request(request.headers()) && !htmx::is_history_restore(request.headers());
        if !not_safe && !htmx {
            return CheckFuture::Pass(self.inner.call(request));
        }
        // El servicio que ha dicho estar listo es el que atiende la petición; se queda un clon.
        let clone = self.inner.clone();
        let ready = std::mem::replace(&mut self.inner, clone);
        CheckFuture::Check(Box::pin(check(request, not_safe, htmx, ready)))
    }
}

pub(crate) enum CheckFuture<F> {
    Pass(F),
    Check(Pin<Box<dyn Future<Output = Result<Response, Infallible>> + Send>>),
}

impl<F> Future for CheckFuture<F>
where
    F: Future<Output = Result<Response, Infallible>> + Unpin,
{
    type Output = Result<Response, Infallible>;

    fn poll(self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<Self::Output> {
        match self.get_mut() {
            Self::Pass(future) => Pin::new(future).poll(cx),
            Self::Check(future) => future.as_mut().poll(cx),
        }
    }
}

async fn check<S>(
    request: Request,
    not_safe: bool,
    htmx: bool,
    mut inner: S,
) -> Result<Response, Infallible>
where
    S: Service<Request, Response = Response, Error = Infallible>,
{
    let (mut parts, body) = request.into_parts();
    let (body, field) = if not_safe {
        match take_field(&mut parts.headers, body).await {
            Ok(taken) => taken,
            Err(status) => return Ok(status.into_response()),
        }
    } else {
        (body, None)
    };

    let user = parts
        .extensions
        .get::<CurrentUser>()
        .and_then(CurrentUser::id);
    let mark = parts
        .headers
        .get(HEADER)
        .map(HeaderValue::as_bytes)
        .or(field.as_deref());
    let accepted = match (mark, csrf::source(&parts.headers, parts.uri.authority())) {
        // La marca de una página de otra aplicación (`server.trusted_origins`) es de un usuario de
        // aquélla, no de ésta: no se compara.
        (_, csrf::Source::OtherOrigin) => true,
        (Some(mark), _) => is_mark_of(mark, user),
        (None, csrf::Source::OwnPage) => user.is_none(),
        (None, csrf::Source::Unknown) => true,
    };
    if accepted {
        return inner.call(Request::from_parts(parts, body)).await;
    }
    trace::info!(
        "Request from a page of another user rejected: {} {} (page: {}, session: {})",
        parts.method,
        parts.uri.path(),
        describe_mark(mark),
        user.map_or_else(|| "anonymous".to_owned(), |id| id.to_string()),
    );
    // Sin sesión sólo se rechaza una marca con usuario: la sesión de la página ha terminado.
    Ok(reject(&mut parts, htmx, user.is_none()))
}

// Si la marca es la del usuario de la sesión: su id, o vacía si es anónimo.
fn is_mark_of(mark: &[u8], user: Option<i32>) -> bool {
    match user {
        None => mark.is_empty(),
        Some(id) => itoa::Buffer::new().format(id).as_bytes() == mark,
    }
}

// La marca para las trazas, sin copiar lo que haya escrito quien envía la petición. Un id que no
// está escrito como se compara (`007`, `+7`) es una marca no válida, no la de ese usuario.
fn describe_mark(mark: Option<&[u8]>) -> String {
    match mark {
        None => "no mark".to_owned(),
        Some([]) => "anonymous".to_owned(),
        Some(mark) => std::str::from_utf8(mark)
            .ok()
            .and_then(|text| text.parse::<i32>().ok())
            .filter(|&id| is_mark_of(mark, Some(id)))
            .map_or_else(|| "invalid mark".to_owned(), |id| id.to_string()),
    }
}

// HTMX recarga la página entera, que ya se pinta para el usuario de la sesión, y el aviso llega en
// un mensaje *flash*: `HX-Refresh` se atiende antes de mirar el código de estado, así que no se
// sustituye nada con la respuesta. Un envío normal recibe la página 409, desde la que se puede
// volver atrás para recuperar lo escrito. Las dos dicen si la sesión de la página ha terminado.
fn reject(parts: &mut Parts, htmx: bool, session_ended: bool) -> Response {
    if htmx {
        let cx = Context::new(HttpRequest::from_parts(parts));
        let notice = if session_ended {
            "error409_session_ended_reloaded"
        } else {
            "error409_reloaded"
        };
        (StatusCode::CONFLICT, [(htmx::REFRESH, "true")])
            .into_response()
            .with_message(&cx, MessageLevel::Warning, Lc::l(notice))
    } else {
        if session_ended {
            parts.extensions.insert(SessionEnded);
        }
        ErrorPage::Conflict(HttpRequest::from_parts(parts)).into_response()
    }
}

// Avisa a la página 409 de que la sesión con la que se pintó la página ha terminado, para que lo
// diga y pida iniciarla de nuevo en lugar de recargar. Lo pone sólo esta capa: un
// `ErrorPage::Conflict` que devuelva una aplicación por otro motivo no lo lleva.
#[derive(Clone, Copy)]
pub(crate) struct SessionEnded;

// **< Campo del formulario >***********************************************************************

// Tipo de contenido de un formulario.
enum FormBody {
    UrlEncoded,
    // Con el delimitador que separa las partes, `\r\n--<boundary>`.
    Multipart(Vec<u8>),
}

// Si el cuerpo es un formulario, quita de él el campo de la marca y lo devuelve. Con otro tipo de
// contenido devuelve el cuerpo sin leerlo.
async fn take_field(
    headers: &mut HeaderMap,
    body: Body,
) -> Result<(Body, Option<Bytes>), StatusCode> {
    match form_body(headers) {
        Some(FormBody::UrlEncoded) => {
            let bytes = read_to_end(body).await?;
            let original = bytes.len();
            let (bytes, field) = take_urlencoded(bytes);
            shorten_content_length(headers, original - bytes.len());
            Ok((Body::from(bytes), field))
        }
        Some(FormBody::Multipart(delimiter)) => {
            let (body, field, removed) = take_first_part(body, &delimiter).await?;
            shorten_content_length(headers, removed);
            Ok((body, field))
        }
        None => Ok((body, None)),
    }
}

fn form_body(headers: &HeaderMap) -> Option<FormBody> {
    let value = headers.get(header::CONTENT_TYPE)?.to_str().ok()?;
    let (essence, params) = value.split_once(';').unwrap_or((value, ""));
    let essence = essence.trim();
    if essence.eq_ignore_ascii_case("application/x-www-form-urlencoded") {
        return Some(FormBody::UrlEncoded);
    }
    if !essence.eq_ignore_ascii_case("multipart/form-data") {
        return None;
    }
    let boundary = params.split(';').find_map(|param| {
        let (name, value) = param.split_once('=')?;
        name.trim()
            .eq_ignore_ascii_case("boundary")
            .then(|| value.trim().trim_matches('"'))
    })?;
    (!boundary.is_empty()).then(|| {
        let mut delimiter = Vec::with_capacity(boundary.len() + 4);
        delimiter.extend_from_slice(b"\r\n--");
        delimiter.extend_from_slice(boundary.as_bytes());
        FormBody::Multipart(delimiter)
    })
}

// Si se quita el campo, `Content-Length` debe seguir diciendo lo que mide el cuerpo.
fn shorten_content_length(headers: &mut HeaderMap, removed: usize) {
    if removed == 0 {
        return;
    }
    let length = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<usize>().ok());
    if let Some(length) = length {
        headers.insert(
            header::CONTENT_LENGTH,
            HeaderValue::from(length.saturating_sub(removed)),
        );
    }
}

// Siguiente trozo de datos del cuerpo, sin los *trailers*. Un error al leerlo (la conexión se ha
// cortado, un cuerpo mal formado) es un `400`.
async fn next_chunk(body: &mut Body) -> Result<Option<Bytes>, StatusCode> {
    loop {
        let frame = std::future::poll_fn(|cx| Pin::new(&mut *body).poll_frame(cx)).await;
        match frame {
            None => return Ok(None),
            Some(Err(_)) => return Err(StatusCode::BAD_REQUEST),
            Some(Ok(frame)) => {
                if let Ok(data) = frame.into_data() {
                    return Ok(Some(data));
                }
            }
        }
    }
}

// Lee el cuerpo entero con el límite que `limit_body()` fija para lo que no es `multipart`
// (`server.max_body_size`): uno mayor se rechaza con `413`, como lo rechazaría el *handler*. Un
// cuerpo que llega en un solo trozo no se copia.
async fn read_to_end(mut body: Body) -> Result<Bytes, StatusCode> {
    let limit = match global::SETTINGS.server.max_body_size {
        0 => usize::MAX,
        max => max,
    };
    // Lo que mide como mínimo, que con `Content-Length` es lo que mide: si pasa del límite se
    // rechaza sin leerlo, y si llega en varios trozos se reserva de una vez.
    let announced = usize::try_from(body.size_hint().lower()).unwrap_or(usize::MAX);
    if announced > limit {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    let Some(first) = next_chunk(&mut body).await? else {
        return Ok(Bytes::new());
    };
    if first.len() > limit {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    let Some(second) = next_chunk(&mut body).await? else {
        return Ok(first);
    };
    let mut bytes = Vec::with_capacity(announced.max(first.len() + second.len()));
    bytes.extend_from_slice(&first);
    let mut chunk = second;
    loop {
        if bytes.len() + chunk.len() > limit {
            return Err(StatusCode::PAYLOAD_TOO_LARGE);
        }
        bytes.extend_from_slice(&chunk);
        match next_chunk(&mut body).await? {
            Some(next) => chunk = next,
            None => return Ok(Bytes::from(bytes)),
        }
    }
}

// Quita el campo de la marca de un cuerpo `urlencoded` y devuelve su valor. Lo normal es que sea el
// primero, y entonces el cuerpo que queda no se copia; puede ir detrás si un campo con nombre de
// fuera del formulario se asocia a él con `form=` y está antes en la página.
fn take_urlencoded(body: Bytes) -> (Bytes, Option<Bytes>) {
    let mut start = 0;
    while start < body.len() {
        let end = body[start..]
            .iter()
            .position(|&byte| byte == b'&')
            .map_or(body.len(), |at| start + at);
        let is_mark = body[start..end]
            .strip_prefix(FIELD.as_bytes())
            .is_some_and(|rest| rest.first() == Some(&b'='));
        if is_mark {
            let value = body.slice(start + FIELD.len() + 1..end);
            let rest = if start == 0 {
                body.slice((end + 1).min(body.len())..)
            } else {
                let mut rest = Vec::with_capacity(body.len() - (end - start) - 1);
                rest.extend_from_slice(&body[..start - 1]);
                rest.extend_from_slice(&body[end..]);
                Bytes::from(rest)
            };
            return (rest, Some(value));
        }
        start = end + 1;
    }
    (body, None)
}

// Lee de un cuerpo `multipart` lo justo para ver su primera parte y, si es la de la marca, la quita
// y devuelve su valor y los bytes quitados. El resto del cuerpo sigue sin leer: un archivo grande
// llega al *handler* como llegaba.
async fn take_first_part(
    mut body: Body,
    delimiter: &[u8],
) -> Result<(Body, Option<Bytes>, usize), StatusCode> {
    let mut read = Bytes::new();
    let mut ended = false;
    let found = loop {
        match first_part(&read, delimiter) {
            FirstPart::Incomplete if !ended && read.len() < MAX_FIRST_PART => {
                match next_chunk(&mut body).await? {
                    Some(chunk) if read.is_empty() => read = chunk,
                    Some(chunk) => {
                        let mut joined = Vec::with_capacity(read.len() + chunk.len());
                        joined.extend_from_slice(&read);
                        joined.extend_from_slice(&chunk);
                        read = Bytes::from(joined);
                    }
                    None => ended = true,
                }
            }
            FirstPart::Mark { value, rest } => break Some((value, rest)),
            FirstPart::Incomplete | FirstPart::Other => break None,
        }
    };
    let (prefix, field, removed) = match found {
        Some((value, rest)) => (read.slice(rest..), Some(read.slice(value)), rest),
        None => (read, None, 0),
    };
    let body = Body::new(Prefixed {
        prefix: (!prefix.is_empty()).then_some(prefix),
        rest: body,
    });
    Ok((body, field, removed))
}

enum FirstPart {
    // Hacen falta más bytes para decidir.
    Incomplete,
    // La primera parte no es la de la marca, o el cuerpo no empieza por una parte.
    Other,
    // La primera parte es la de la marca: su valor, y dónde empieza el delimitador de la segunda.
    Mark { value: Range<usize>, rest: usize },
}

// Examina la primera parte de lo leído de un cuerpo `multipart`, hasta `MAX_FIRST_PART` bytes.
// Empieza con `--<boundary>\r\n`, sigue con sus cabeceras hasta una línea vacía y luego su valor,
// hasta el delimitador de la siguiente, `\r\n--<boundary>`.
fn first_part(read: &[u8], delimiter: &[u8]) -> FirstPart {
    let read = &read[..read.len().min(MAX_FIRST_PART)];
    let opening = &delimiter[2..];
    if read.len() < opening.len() + 2 {
        let expected = opening.iter().chain(b"\r\n");
        return if read.iter().zip(expected).all(|(a, b)| a == b) {
            FirstPart::Incomplete
        } else {
            FirstPart::Other
        };
    }
    if !read.starts_with(opening) || &read[opening.len()..opening.len() + 2] != b"\r\n" {
        return FirstPart::Other;
    }
    // Desde el salto de línea del delimitador, para encontrar también una parte sin cabeceras.
    let from = opening.len();
    let Some(blank) = find(&read[from..], b"\r\n\r\n") else {
        return FirstPart::Incomplete;
    };
    let headers = &read[(from + 2).min(from + blank)..from + blank];
    if !is_mark_headers(headers) {
        return FirstPart::Other;
    }
    let start = from + blank + 4;
    match find(&read[start..], delimiter) {
        Some(length) => FirstPart::Mark {
            value: start..start + length,
            rest: start + length + 2,
        },
        None => FirstPart::Incomplete,
    }
}

// Si las cabeceras de una parte son las del campo de la marca: `form-data` con ese nombre y sin
// archivo.
fn is_mark_headers(headers: &[u8]) -> bool {
    let Ok(headers) = std::str::from_utf8(headers) else {
        return false;
    };
    let Some(disposition) = headers.split("\r\n").find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case("content-disposition")
            .then_some(value)
    }) else {
        return false;
    };
    let mut params = disposition.split(';').map(str::trim);
    if !params
        .next()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("form-data"))
    {
        return false;
    }
    let mut named = false;
    for param in params {
        let Some((key, value)) = param.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.eq_ignore_ascii_case("filename") {
            return false;
        }
        if key.eq_ignore_ascii_case("name") {
            named = value.trim().trim_matches('"') == FIELD;
        }
    }
    named
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

// Cuerpo que entrega primero lo que ya se ha leído y después el resto, sin leer.
struct Prefixed {
    prefix: Option<Bytes>,
    rest: Body,
}

impl HttpBody for Prefixed {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, axum::Error>>> {
        if let Some(prefix) = self.prefix.take() {
            return Poll::Ready(Some(Ok(Frame::data(prefix))));
        }
        Pin::new(&mut self.rest).poll_frame(cx)
    }

    fn is_end_stream(&self) -> bool {
        self.prefix.is_none() && self.rest.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        let prefix = self.prefix.as_ref().map_or(0, |prefix| prefix.len() as u64);
        let rest = self.rest.size_hint();
        let mut hint = SizeHint::new();
        hint.set_lower(rest.lower() + prefix);
        if let Some(upper) = rest.upper() {
            hint.set_upper(upper + prefix);
        }
        hint
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urlencoded(body: &'static str) -> (String, Option<String>) {
        let (rest, value) = take_urlencoded(Bytes::from_static(body.as_bytes()));
        let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).unwrap();
        (text(&rest), value.as_deref().map(text))
    }

    #[test]
    fn the_mark_is_taken_from_any_position_of_an_urlencoded_body() {
        let mark = |value: &str| Some(value.to_owned());
        assert_eq!(
            urlencoded("pagetop_expected_user=7&a=1"),
            ("a=1".into(), mark("7"))
        );
        assert_eq!(
            urlencoded("pagetop_expected_user=&a=1"),
            ("a=1".into(), mark(""))
        );
        assert_eq!(
            urlencoded("pagetop_expected_user=7"),
            ("".into(), mark("7"))
        );
        assert_eq!(
            urlencoded("a=1&pagetop_expected_user=7&b=2"),
            ("a=1&b=2".into(), mark("7"))
        );
        assert_eq!(
            urlencoded("a=1&pagetop_expected_user=7"),
            ("a=1".into(), mark("7"))
        );
        // Only the first one is taken.
        assert_eq!(
            urlencoded("pagetop_expected_user=7&pagetop_expected_user=8"),
            ("pagetop_expected_user=8".into(), mark("7"))
        );
    }

    #[test]
    fn similar_names_are_not_the_mark() {
        for body in [
            "",
            "a=1",
            "pagetop_expected_user",
            "pagetop_expected_userx=7",
            "xpagetop_expected_user=7",
            "a=pagetop_expected_user",
        ] {
            assert_eq!(urlencoded(body), (body.into(), None), "{body}");
        }
    }

    const DELIMITER: &[u8] = b"\r\n--XyZ";

    fn part(read: &str) -> FirstPart {
        first_part(read.as_bytes(), DELIMITER)
    }

    #[test]
    fn the_first_part_is_the_mark_only_with_its_name_and_no_file() {
        let body = concat!(
            "--XyZ\r\nContent-Disposition: form-data; name=\"pagetop_expected_user\"\r\n\r\n",
            "7\r\n--XyZ\r\nmore"
        );
        let FirstPart::Mark { value, rest } = part(body) else {
            panic!("the mark was not found");
        };
        assert_eq!(&body[value], "7");
        assert!(body[rest..].starts_with("--XyZ\r\nmore"));

        let lower =
            "--XyZ\r\ncontent-disposition:form-data;name=pagetop_expected_user\r\n\r\n\r\n--XyZ--";
        let FirstPart::Mark { value, .. } = part(lower) else {
            panic!("the mark was not found");
        };
        assert!(value.is_empty());

        let other = "--XyZ\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nx\r\n--XyZ--";
        assert!(matches!(part(other), FirstPart::Other));
        let file = concat!(
            "--XyZ\r\nContent-Disposition: form-data; name=\"pagetop_expected_user\";",
            " filename=\"a\"\r\n\r\n7\r\n--XyZ--"
        );
        assert!(matches!(part(file), FirstPart::Other));
        let no_headers = "--XyZ\r\n\r\n7\r\n--XyZ--";
        assert!(matches!(part(no_headers), FirstPart::Other));
        assert!(matches!(part("--Abc\r\n"), FirstPart::Other));
        assert!(matches!(part("preamble"), FirstPart::Other));
    }

    #[test]
    fn a_first_part_cut_short_asks_for_more() {
        let body = concat!(
            "--XyZ\r\nContent-Disposition: form-data; name=\"pagetop_expected_user\"\r\n\r\n",
            "7\r\n--XyZ\r\n"
        );
        for end in [0, 3, 7, 20, 64, body.len() - 9] {
            assert!(matches!(part(&body[..end]), FirstPart::Incomplete), "{end}");
        }
        // The decision is taken within the first bytes, whatever follows.
        let long = format!("--XyZ\r\nX-Padding: {}", "a".repeat(MAX_FIRST_PART));
        assert!(matches!(part(&long), FirstPart::Incomplete));
    }

    // A body that arrives in two chunks, split at `at`.
    fn split_body(body: &'static str, at: usize) -> Body {
        let (head, tail) = body.as_bytes().split_at(at);
        Body::new(Prefixed {
            prefix: Some(Bytes::from_static(head)),
            rest: Body::from(Bytes::from_static(tail)),
        })
    }

    async fn read_text(body: Body) -> String {
        let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    #[tokio::test]
    async fn the_first_part_is_taken_even_split_across_chunks() {
        let body = concat!(
            "--XyZ\r\nContent-Disposition: form-data; name=\"pagetop_expected_user\"\r\n\r\n",
            "7\r\n--XyZ\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\n1\r\n--XyZ--\r\n"
        );
        let rest = "--XyZ\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\n1\r\n--XyZ--\r\n";
        for at in [1, 9, 40, 70, 75, 80, body.len() - 1] {
            let (taken, field, removed) = take_first_part(split_body(body, at), DELIMITER)
                .await
                .unwrap();
            assert_eq!(field.as_deref(), Some(&b"7"[..]), "{at}");
            assert_eq!(removed, body.len() - rest.len(), "{at}");
            assert_eq!(read_text(taken).await, rest, "{at}");
        }
    }

    #[tokio::test]
    async fn a_body_without_the_mark_arrives_untouched() {
        let body = "--XyZ\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\n1\r\n--XyZ--\r\n";
        for at in [1, 9, 40, body.len() - 1] {
            let (taken, field, removed) = take_first_part(split_body(body, at), DELIMITER)
                .await
                .unwrap();
            assert_eq!((field, removed), (None, 0), "{at}");
            assert_eq!(read_text(taken).await, body, "{at}");
        }
    }

    // A body that arrives in `chunks` and announces at least `announced` bytes.
    struct Chunks {
        chunks: std::collections::VecDeque<Bytes>,
        announced: u64,
    }

    impl HttpBody for Chunks {
        type Data = Bytes;
        type Error = axum::Error;

        fn poll_frame(
            mut self: Pin<&mut Self>,
            _cx: &mut TaskContext<'_>,
        ) -> Poll<Option<Result<Frame<Bytes>, axum::Error>>> {
            Poll::Ready(self.chunks.pop_front().map(|chunk| Ok(Frame::data(chunk))))
        }

        fn size_hint(&self) -> SizeHint {
            let mut hint = SizeHint::new();
            hint.set_lower(self.announced);
            hint
        }
    }

    fn chunks(chunks: &[&str], announced: usize) -> Body {
        Body::new(Chunks {
            chunks: chunks
                .iter()
                .map(|c| Bytes::copy_from_slice(c.as_bytes()))
                .collect(),
            announced: announced as u64,
        })
    }

    #[tokio::test]
    async fn an_urlencoded_body_is_read_whole_up_to_the_limit() {
        for announced in [0, 3, 11] {
            let body = chunks(&["a=1", "&b=2", "&c=3"], announced);
            assert_eq!(
                read_to_end(body).await.unwrap(),
                "a=1&b=2&c=3",
                "{announced}"
            );
        }
        let limit = global::SETTINGS.server.max_body_size;
        assert!(limit > 0, "the test needs a body size limit");
        let half = "x".repeat(limit / 2 + 1);
        let whole = "x".repeat(limit + 1);
        for (body, announced) in [
            // Announced: rejected before reading it.
            (vec!["a=1"], limit + 1),
            // Not announced: rejected when it goes over.
            (vec![whole.as_str()], 0),
            (vec![half.as_str(), half.as_str()], 0),
        ] {
            let result = read_to_end(chunks(&body, announced)).await;
            assert_eq!(
                result.unwrap_err(),
                StatusCode::PAYLOAD_TOO_LARGE,
                "{announced}"
            );
        }
    }

    #[test]
    fn the_mark_is_compared_with_the_user_of_the_session() {
        assert!(is_mark_of(b"", None));
        assert!(is_mark_of(b"7", Some(7)));
        assert!(!is_mark_of(b"7", None));
        assert!(!is_mark_of(b"", Some(7)));
        assert!(!is_mark_of(b"8", Some(7)));
        assert!(!is_mark_of(b"07", Some(7)));
        assert!(!is_mark_of(b"+7", Some(7)));
    }

    #[test]
    fn the_traces_show_only_valid_marks() {
        assert_eq!(describe_mark(None), "no mark");
        assert_eq!(describe_mark(Some(b"")), "anonymous");
        assert_eq!(describe_mark(Some(b"7")), "7");
        for mark in [&b"007"[..], b"+7", b"x", b"99999999999"] {
            assert_eq!(describe_mark(Some(mark)), "invalid mark");
        }
    }

    #[test]
    fn the_boundary_is_read_from_the_content_type() {
        let kind = |value: &'static str| {
            let mut headers = HeaderMap::new();
            headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(value));
            match form_body(&headers) {
                Some(FormBody::Multipart(delimiter)) => Some(delimiter),
                _ => None,
            }
        };
        assert_eq!(
            kind("multipart/form-data; boundary=XyZ").unwrap(),
            DELIMITER
        );
        assert_eq!(
            kind("Multipart/Form-Data;boundary=\"XyZ\"").unwrap(),
            DELIMITER
        );
        assert_eq!(kind("multipart/form-data"), None);
        assert_eq!(kind("multipart/form-data; boundary="), None);
        assert_eq!(kind("text/plain; boundary=XyZ"), None);
    }

    #[test]
    fn htmx_sends_the_mark_in_the_header_checked_here() {
        let declared = htmx::expected_user_headers(Some(42)).to_ascii_lowercase();
        assert_eq!(declared, format!(r#"{{"{}":"42"}}"#, HEADER.as_str()));
    }
}
