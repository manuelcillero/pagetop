use pagetop::prelude::*;

// Axum strips the prefix of a nested `Router` from the URI of the request. `HttpRequest` keeps the
// full one, so the pages, their menus and the return after logging in see the path the browser
// asked for.

async fn echo(request: HttpRequest) -> String {
    format!(
        "{} | {} | {}",
        request.path(),
        request.uri(),
        request.query_string()
    )
}

async fn menu(request: HttpRequest) -> String {
    let mut cx = Context::new(request);
    nav::Item::link(Lc::n("Menu"), "/garden/menu")
        .render(&mut cx)
        .await
        .into_string()
}

// Answers with the URI it was asked for: the one an authentication extension returns to after
// logging in.
fn offer_login(request: &HttpRequest) -> Option<Response> {
    Some(Redirect::see_other(request.uri().to_owned()))
}

struct Garden;

#[async_trait]
impl Extension for Garden {
    fn actions(&self) -> Vec<ActionBox> {
        actions![action::auth::AnonymousDenied::new(offer_login)]
    }

    fn configure_router(&self, routes: Routes) -> Routes {
        routes
            .nest(
                "/garden",
                Access::Public,
                Router::new()
                    .route("/plots", web::get(echo))
                    .route("/menu", web::get(menu))
                    .nest("/beds", Router::new().route("/{id}", web::get(echo))),
            )
            .nest(
                "/shed",
                Access::Authenticated,
                Router::new().route("/tools", web::get(echo)),
            )
    }
}

async fn get(uri: &str) -> Response {
    let app = web::test::init_router(Application::prepare(&Garden).await.test());
    let request = web::test::TestRequest::get().uri(uri).to_request();
    web::test::send_request(&app, request).await
}

#[pagetop::test]
async fn a_nested_page_sees_its_full_path() {
    let body = web::test::read_body_text(get("/garden/plots?sort=name").await).await;
    assert_eq!(body, "/garden/plots | /garden/plots?sort=name | sort=name");

    // A `Router` nested in another one keeps both prefixes.
    let body = web::test::read_body_text(get("/garden/beds/3").await).await;
    assert_eq!(body, "/garden/beds/3 | /garden/beds/3 | ");
}

#[pagetop::test]
async fn a_nested_page_marks_the_link_to_itself_as_current() {
    let response = get("/garden/menu").await;
    let html = web::test::read_body_text(response).await;
    assert!(html.contains(r#"aria-current="page""#), "{html}");
}

#[pagetop::test]
async fn the_return_after_logging_in_keeps_the_prefix() {
    let response = get("/shed/tools?tab=2").await;
    assert_eq!(response.status(), web::http::StatusCode::SEE_OTHER);
    assert_eq!(
        response.headers().get("location").unwrap(),
        "/shed/tools?tab=2"
    );
}
