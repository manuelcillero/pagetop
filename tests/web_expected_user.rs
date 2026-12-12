use pagetop::prelude::*;

use web::http::StatusCode;

// Ana (7) opens pages in one tab; in another one, Luis (8) signs in on the same browser. The test
// middleware plays the authentication extension: it takes the user of the session from the
// `test-user` header.
const ANA: &str = "7";
const LUIS: &str = "8";

#[derive(Clone, Copy, Debug)]
struct NobodyHasIt;

impl Permission for NobodyHasIt {
    fn key(&self) -> CowStr {
        "test:nobody_has_it".into()
    }
}

struct MarkExtension;

#[async_trait]
impl Extension for MarkExtension {
    fn configure_router(&self, routes: Routes) -> Routes {
        routes
            .public_route("/page", web::get(page))
            .public_route("/fragment", web::get(|| async { "fragment" }))
            .public_route("/echo", web::post(echo))
            .public_route("/upload", web::post(upload))
            .public_route(
                "/conflict",
                web::get(|request: HttpRequest| async {
                    Err::<Markup, _>(ErrorPage::Conflict(request))
                }),
            )
            .route(
                "/private",
                Access::Permission(&NobodyHasIt),
                web::post(|| async { "private" }),
            )
    }

    fn configure_middleware(&self, layers: Layers) -> Layers {
        layers.layer(web::middleware::from_fn(session))
    }
}

async fn session(mut request: web::Request, next: web::middleware::Next) -> Response {
    let user = request
        .headers()
        .get("test-user")
        .and_then(|value| value.to_str().ok()?.parse::<i32>().ok());
    if let Some(id) = user {
        request
            .extensions_mut()
            .insert(CurrentUser::authenticated(id, "Someone"));
    }
    next.run(request).await
}

async fn page(request: HttpRequest) -> Result<Markup, ErrorPage> {
    Page::new(request)
        .with_child(
            Form::new()
                .with_id("post-form")
                .with_action("/echo")
                .with_child(form::Hidden::field("a", "1")),
        )
        .with_child(
            Form::new()
                .with_id("get-form")
                .with_method(form::Method::Get)
                .with_action("/page"),
        )
        .render()
        .await
}

// Answers with the `Content-Length` it receives and the body, as the handler sees them.
async fn echo(headers: web::http::HeaderMap, body: String) -> String {
    let length = headers
        .get("content-length")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("-");
    format!("{length}|{body}")
}

// Answers with the fields the handler sees, in order.
async fn upload(mut multipart: web::Multipart) -> String {
    let mut fields = Vec::new();
    while let Some(field) = multipart.next_field().await.unwrap() {
        let name = field.name().unwrap_or_default().to_owned();
        fields.push(format!("{name}={}", field.text().await.unwrap()));
    }
    fields.join("&")
}

async fn send(request: web::test::TestRequest) -> Response {
    let app = web::test::init_router(Application::prepare(&MarkExtension).await.test());
    web::test::send_request(&app, request.to_request()).await
}

fn as_user(request: web::test::TestRequest, user: Option<&str>) -> web::test::TestRequest {
    match user {
        Some(user) => request.header("test-user", user),
        None => request,
    }
}

// A form sent from a browser by `user`.
fn submit(user: Option<&str>, path: &str, body: &str) -> web::test::TestRequest {
    as_user(web::test::TestRequest::post().uri(path), user)
        .header("sec-fetch-site", "same-origin")
        .header("content-length", body.len().to_string())
        .form(body)
}

// An HTMX request from a browser by `user`, with the mark of the page in `expected_user`.
fn htmx(
    request: web::test::TestRequest,
    user: Option<&str>,
    expected_user: Option<&str>,
) -> web::test::TestRequest {
    let request = as_user(request, user)
        .header("sec-fetch-site", "same-origin")
        .header("hx-request", "true");
    match expected_user {
        Some(expected_user) => request.header("pagetop-expected-user", expected_user),
        None => request,
    }
}

async fn body_of(response: Response) -> String {
    web::test::read_body_text(response).await
}

#[pagetop::test]
async fn pages_carry_the_user_they_were_rendered_for() {
    let html = body_of(
        send(as_user(
            web::test::TestRequest::get().uri("/page"),
            Some(ANA),
        ))
        .await,
    )
    .await;
    // The mark is the first field of a POST form, and GET forms do not carry it.
    assert!(
        html.contains(concat!(
            r#"id="post-form" class="form">"#,
            r#"<input type="hidden" name="pagetop_expected_user" value="7">"#
        )),
        "{html}"
    );
    let get_form = &html[html.find(r#"id="get-form""#).unwrap()..];
    assert!(!get_form[..get_form.find("</form>").unwrap()].contains("pagetop_expected_user"));
    // HTMX sends it in a header declared on <body>.
    assert!(
        html.contains(r#"hx-headers="{&quot;PageTop-Expected-User&quot;:&quot;7&quot;}""#),
        "{html}"
    );

    let html = body_of(send(web::test::TestRequest::get().uri("/page")).await).await;
    assert!(
        html.contains(r#"name="pagetop_expected_user" value="""#),
        "{html}"
    );
    assert!(html.contains(r#"hx-headers="{&quot;PageTop-Expected-User&quot;:&quot;&quot;}""#));
}

// The browser would keep the first `hx-headers` of <body>, the application's, and drop the mark.
#[cfg(debug_assertions)]
#[pagetop::test]
#[should_panic(expected = "would hide the expected user")]
async fn the_body_props_cannot_declare_another_hx_headers() {
    let request = web::test::TestRequest::get().to_http_request();
    let mut page =
        Page::new(request).with_body_props(PropsOp::set("hx-headers", r#"{"X-App":"1"}"#));
    let _ = page.render().await;
}

#[pagetop::test]
async fn a_form_of_the_same_user_arrives_without_the_mark() {
    let resp = send(submit(Some(ANA), "/echo", "pagetop_expected_user=7&a=1")).await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(body_of(resp).await, "3|a=1");

    // Anywhere in the body.
    let resp = send(submit(
        Some(ANA),
        "/echo",
        "a=1&pagetop_expected_user=7&b=2",
    ))
    .await;
    assert_eq!(body_of(resp).await, "7|a=1&b=2");

    // An anonymous page sent without a session.
    let resp = send(submit(None, "/echo", "pagetop_expected_user=&a=1")).await;
    assert_eq!(body_of(resp).await, "3|a=1");
}

// How the help of the 409 page ends: reload the page, or sign in again when the session of the
// page has ended.
const USUAL_HELP: &str = "copy anything you have not saved and reload the page";
const SESSION_ENDED_HELP: &str = "copy anything you have not saved and sign in again";

#[pagetop::test]
async fn a_form_of_another_user_is_rejected() {
    // Ana's form, sent after Luis signed in on another tab.
    let resp = send(submit(Some(LUIS), "/echo", "pagetop_expected_user=7&a=1")).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let html = body_of(resp).await;
    assert!(html.contains("<html"), "the theme renders the 409 page");
    assert!(html.contains(USUAL_HELP), "{html}");
    assert!(!html.contains(SESSION_ENDED_HELP), "{html}");

    // A sign-in form opened before Ana signed in on another tab.
    let resp = send(submit(Some(ANA), "/echo", "pagetop_expected_user=&a=1")).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    assert!(body_of(resp).await.contains(USUAL_HELP));

    // Ana's form after her session expired: signing in again is enough to send it again from the
    // same page.
    let resp = send(submit(None, "/echo", "pagetop_expected_user=7&a=1")).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let html = body_of(resp).await;
    assert!(html.contains(SESSION_ENDED_HELP), "{html}");
    assert!(!html.contains(USUAL_HELP), "{html}");
    let resp = send(submit(Some(ANA), "/echo", "pagetop_expected_user=7&a=1")).await;
    assert_eq!(body_of(resp).await, "3|a=1");

    // A conflict of the application itself, for an anonymous visitor, keeps the usual help.
    let resp = send(web::test::TestRequest::get().uri("/conflict")).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let html = body_of(resp).await;
    assert!(html.contains(USUAL_HELP), "{html}");
    assert!(!html.contains(SESSION_ENDED_HELP), "{html}");

    // Anything but the id of the user does not match.
    for mark in ["07", "+7", "7%20", "x"] {
        let body = format!("pagetop_expected_user={mark}&a=1");
        let resp = send(submit(Some(ANA), "/echo", &body)).await;
        assert_eq!(resp.status(), StatusCode::CONFLICT, "{mark}");
    }
}

#[pagetop::test]
async fn the_mark_is_checked_before_the_access_of_the_route() {
    // Luis cannot use the route either: Ana's form is still outdated, not forbidden to him.
    let resp = send(submit(Some(LUIS), "/private", "pagetop_expected_user=7")).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);

    let resp = send(submit(Some(LUIS), "/private", "pagetop_expected_user=8")).await;
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}

#[pagetop::test]
async fn without_a_mark_only_browsers_with_a_session_are_rejected() {
    let resp = send(submit(Some(ANA), "/echo", "a=1")).await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);

    // Old browsers send `Origin` instead of `Sec-Fetch-Site`.
    let request = web::test::TestRequest::post()
        .uri("/echo")
        .header("test-user", ANA)
        .header("origin", "http://example.com")
        .header("host", "example.com")
        .form("a=1");
    assert_eq!(send(request).await.status(), StatusCode::CONFLICT);

    // Without a session.
    let resp = send(submit(None, "/echo", "a=1")).await;
    assert_eq!(body_of(resp).await, "3|a=1");

    // Outside the browser (`curl`, other servers, the tests).
    let request = web::test::TestRequest::post()
        .uri("/echo")
        .header("test-user", ANA)
        .header("content-length", "3")
        .form("a=1");
    assert_eq!(body_of(send(request).await).await, "3|a=1");

    // A body that is not a form.
    let request = as_user(web::test::TestRequest::post().uri("/echo"), Some(ANA))
        .header("sec-fetch-site", "same-origin")
        .header("content-type", "application/json")
        .body(r#"{"a":1}"#);
    assert_eq!(send(request).await.status(), StatusCode::CONFLICT);
}

#[pagetop::test]
async fn requests_from_trusted_origins_are_not_checked() {
    // Another application of the same site, trusted in `config/test.toml`, sends a form to this one
    // with Ana's session: it does not come from a page of this application.
    let request = as_user(web::test::TestRequest::post().uri("/echo"), Some(ANA))
        .header("sec-fetch-site", "same-site")
        .header("origin", "https://trusted.example")
        .header("content-length", "3")
        .form("a=1");
    assert_eq!(body_of(send(request).await).await, "3|a=1");

    // Old browsers send `Origin` instead of `Sec-Fetch-Site`.
    let request = as_user(web::test::TestRequest::post().uri("/echo"), Some(ANA))
        .header("origin", "https://trusted.example")
        .header("host", "example.com")
        .header("content-length", "3")
        .form("a=1");
    assert_eq!(body_of(send(request).await).await, "3|a=1");

    // If it is also a PageTop application, its forms carry the user of its own page, who is not a
    // user of this one: the mark is not compared, but it does not reach the handler either.
    for (user, mark) in [(Some(ANA), LUIS), (Some(ANA), ""), (None, LUIS)] {
        let body = format!("pagetop_expected_user={mark}&a=1");
        let request = as_user(web::test::TestRequest::post().uri("/echo"), user)
            .header("sec-fetch-site", "same-site")
            .header("origin", "https://trusted.example")
            .header("content-length", body.len().to_string())
            .form(&body);
        let resp = send(request).await;
        assert_eq!(body_of(resp).await, "3|a=1", "{user:?} {mark}");
    }
    let body = "pagetop_expected_user=8&a=1";
    let request = as_user(web::test::TestRequest::post().uri("/echo"), Some(ANA))
        .header("origin", "https://trusted.example")
        .header("host", "example.com")
        .header("content-length", body.len().to_string())
        .form(body);
    assert_eq!(body_of(send(request).await).await, "3|a=1");

    // A form of this application still needs it, also from old browsers on another port.
    let request = as_user(web::test::TestRequest::post().uri("/echo"), Some(ANA))
        .header("origin", "http://example.com:8080")
        .header("host", "example.com:8080")
        .form("a=1");
    assert_eq!(send(request).await.status(), StatusCode::CONFLICT);
}

#[pagetop::test]
async fn the_header_is_the_mark_when_it_comes() {
    // A script that copies the header of the page.
    let request = as_user(web::test::TestRequest::post().uri("/echo"), Some(ANA))
        .header("sec-fetch-site", "same-origin")
        .header("pagetop-expected-user", ANA)
        .header("content-type", "application/json")
        .header("content-length", "7")
        .body(r#"{"a":1}"#);
    assert_eq!(body_of(send(request).await).await, r#"7|{"a":1}"#);

    // HTMX sends a form with both: the header decides, and the field is removed.
    let body = "pagetop_expected_user=7&a=1";
    let request = htmx(
        web::test::TestRequest::post().uri("/echo"),
        Some(ANA),
        Some(ANA),
    )
    .header("content-length", body.len().to_string())
    .form(body);
    assert_eq!(body_of(send(request).await).await, "3|a=1");
}

#[pagetop::test]
async fn htmx_reloads_a_page_of_another_user() {
    // Even to read, so that a page never shows fragments of another user.
    let resp = send(htmx(
        web::test::TestRequest::get().uri("/fragment"),
        Some(LUIS),
        Some(ANA),
    ))
    .await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    assert_eq!(resp.headers()["hx-refresh"], "true");
    let cookie = resp.headers()["set-cookie"].to_str().unwrap();
    assert!(
        cookie.contains("_flash=w"),
        "the reloaded page tells why: {cookie}"
    );
    assert!(!cookie.contains("ended"), "{cookie}");

    // After Ana's session expired, the notice says so.
    let resp = send(htmx(
        web::test::TestRequest::get().uri("/fragment"),
        None,
        Some(ANA),
    ))
    .await;
    assert_eq!(resp.headers()["hx-refresh"], "true");
    let cookie = resp.headers()["set-cookie"].to_str().unwrap();
    assert!(cookie.contains("ended"), "{cookie}");

    // Ana pressing "Sign out" on her tab does not sign Luis out.
    let resp = send(htmx(
        web::test::TestRequest::post().uri("/echo"),
        Some(LUIS),
        Some(ANA),
    ))
    .await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    assert_eq!(resp.headers()["hx-refresh"], "true");

    // Without the header, from a browser with a session.
    let resp = send(htmx(
        web::test::TestRequest::get().uri("/fragment"),
        Some(LUIS),
        None,
    ))
    .await;
    assert_eq!(resp.headers()["hx-refresh"], "true");

    let resp = send(htmx(
        web::test::TestRequest::get().uri("/fragment"),
        Some(LUIS),
        Some(LUIS),
    ))
    .await;
    assert_eq!(body_of(resp).await, "fragment");

    // A normal GET is never checked: it changes nothing and renders for the current user.
    let request = as_user(web::test::TestRequest::get().uri("/fragment"), Some(LUIS))
        .header("sec-fetch-site", "same-origin")
        .header("pagetop-expected-user", ANA);
    assert_eq!(body_of(send(request).await).await, "fragment");
}

// Going back in the browser history, HTMX 2 asks for the whole page with `HX-Request` by default
// (`historyRestoreAsHxRequest`), but without the headers of the page and ignoring `HX-Refresh`. It
// is a navigation, rendered for the current user: a 409 would leave the previous page on screen.
#[pagetop::test]
async fn history_restores_are_not_checked() {
    let restore = |path: &str| {
        htmx(web::test::TestRequest::get().uri(path), Some(LUIS), None)
            .header("hx-history-restore-request", "true")
    };
    assert_eq!(body_of(send(restore("/fragment")).await).await, "fragment");

    // Only a true restore, and only to read.
    let resp = send(
        htmx(
            web::test::TestRequest::get().uri("/fragment"),
            Some(LUIS),
            None,
        )
        .header("hx-history-restore-request", "false"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
    let resp = send(
        submit(Some(LUIS), "/echo", "pagetop_expected_user=7&a=1")
            .header("hx-request", "true")
            .header("hx-history-restore-request", "true"),
    )
    .await;
    assert_eq!(resp.status(), StatusCode::CONFLICT);
}

fn multipart(user: Option<&str>, parts: &[(&str, &str)]) -> web::test::TestRequest {
    let mut body = String::new();
    for (name, value) in parts {
        body.push_str(&format!(
            "--XyZ\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        ));
    }
    body.push_str("--XyZ--\r\n");
    let length = body.len().to_string();
    as_user(web::test::TestRequest::post().uri("/upload"), user)
        .header("sec-fetch-site", "same-origin")
        .header("content-type", "multipart/form-data; boundary=XyZ")
        .header("content-length", length)
        .body(body)
}

#[pagetop::test]
async fn the_mark_is_the_first_part_of_a_multipart_form() {
    let parts = [
        ("pagetop_expected_user", ANA),
        ("title", "Lettuces"),
        ("done", "on"),
    ];
    let resp = send(multipart(Some(ANA), &parts)).await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(body_of(resp).await, "title=Lettuces&done=on");

    assert_eq!(
        send(multipart(Some(LUIS), &parts)).await.status(),
        StatusCode::CONFLICT
    );

    // Only the first part is looked at.
    let later = [("title", "Lettuces"), ("pagetop_expected_user", ANA)];
    assert_eq!(
        send(multipart(Some(ANA), &later)).await.status(),
        StatusCode::CONFLICT
    );
    let resp = send(multipart(None, &later)).await;
    assert_eq!(
        body_of(resp).await,
        "title=Lettuces&pagetop_expected_user=7"
    );
}

#[pagetop::test]
async fn a_body_too_large_is_still_rejected() {
    // `server.max_body_size` is 2 MiB by default.
    let body = format!("pagetop_expected_user=7&a={}", "x".repeat(2 * 1024 * 1024));
    let resp = send(submit(Some(ANA), "/echo", &body)).await;
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
}
