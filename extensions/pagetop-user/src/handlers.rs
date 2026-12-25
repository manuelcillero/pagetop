//! Handlers HTTP de la extensión.

pub(crate) mod account;
pub(crate) mod admin;
pub(crate) mod auth;

use pagetop::prelude::*;
use pagetop_htmx::prelude::*;

// Página con un único mensaje.
pub(crate) async fn message_page(request: HttpRequest, title: Lc, message: Lc) -> Response {
    Page::new(request)
        .with_title(title)
        .with_child(Html::with(move |cx| html! { p { (message.markup(cx)) } }))
        .render()
        .await
        .into_response()
}

// Página con un mensaje y un botón que envía un formulario a la propia URL, que incluye el
// `{uid}/{token}`: los servidores de correo abren por su cuenta los enlaces de los correos para
// analizarlos, así que el token sólo se consume al pulsar el botón.
pub(crate) async fn confirm_page(
    request: HttpRequest,
    title: Lc,
    message: Lc,
    action: Lc,
) -> Response {
    // Sin `with_action()`: se envía a la propia URL.
    let form = Form::new()
        .with_id("user-confirm-form")
        .with_method(form::Method::Post)
        .with_child(Html::with(move |cx| html! { p { (message.markup(cx)) } }))
        .with_child(Button::submit(action).with_style(button::Style::Solid(Intent::Primary)));
    Page::new(request)
        .with_title(title)
        .with_child(form)
        .render()
        .await
        .into_response()
}

// Añade `Referrer-Policy: no-referrer` a la respuesta de una página con un token en la URL: si el
// tema carga recursos de otro sitio, o el usuario sigue un enlace externo, el navegador no le
// enviará la URL con el token en la cabecera `Referer`.
pub(crate) fn no_referrer(mut response: Response) -> Response {
    response.headers_mut().insert(
        web::http::header::REFERRER_POLICY,
        web::http::HeaderValue::from_static("no-referrer"),
    );
    response
}

// Ruta a la que volver tras iniciar sesión o cambiar de usuario: la pedida, si se puede abrir de
// nuevo, también con `hx-boost` (su `HX-Current-URL` es la página de antes). La de un fragmento
// HTMX o la de un envío puede no admitir `GET`, así que entonces es la página que tenía abierta el
// navegador (`HX-Current-URL` o `Referer`). Un `Referer` de otro sitio, posible con
// `server.trusted_origins`, no dice nada de esta aplicación: se vuelve sin destino.
pub(crate) fn return_path(request: &HttpRequest) -> Option<String> {
    use web::http::{Uri, header};

    let path_of = |uri: Uri| uri.path_and_query().map(|pq| pq.as_str().to_owned());
    let safe = request.method().is_safe();
    if request.is_htmx() && !(safe && request.is_boosted()) {
        return path_of(request.hx_current_url()?.parse().ok()?);
    }
    if safe {
        return Some(request.uri().to_owned());
    }
    let headers = request.headers();
    let referer: Uri = headers.get(header::REFERER)?.to_str().ok()?.parse().ok()?;
    let host = headers.get(header::HOST)?.to_str().ok()?;
    (referer.authority()?.as_str() == host).then(|| path_of(referer))?
}
