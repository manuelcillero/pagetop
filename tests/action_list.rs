use pagetop::prelude::*;

use web::http::StatusCode;

use std::sync::Mutex;

const PATH: &str = "/pagetop/table-density";

// Densities received by the action, with the user of the request.
static CHOSEN: Mutex<Vec<(Option<i32>, table::Density)>> = Mutex::new(Vec::new());

// Whether the action received `density` for `user`. The lock is released before the caller
// asserts, so that a failing test does not poison it for the rest of the tests running in parallel.
fn received(user: Option<i32>, density: table::Density) -> bool {
    CHOSEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .contains(&(user, density))
}

fn remember(request: &HttpRequest, density: table::Density) {
    let user = request.extension::<CurrentUser>().and_then(CurrentUser::id);
    CHOSEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((user, density));
}

// `EXTENSIONS` is a global `OnceLock`: all tests in this file share the same root extension.
struct DensityExtension;

#[async_trait]
impl Extension for DensityExtension {
    fn actions(&self) -> Vec<ActionBox> {
        actions![action::list::TableDensityChanged::new(remember)]
    }

    fn configure_middleware(&self, layers: Layers) -> Layers {
        layers.layer(web::middleware::from_fn(session))
    }
}

// Takes the user of the session from the `test-user` header, as an authentication extension would.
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

async fn send(request: web::test::TestRequest) -> Response {
    let app = web::test::init_router(Application::prepare(&DensityExtension).await.test());
    web::test::send_request(&app, request.to_request()).await
}

fn post(body: &str) -> web::test::TestRequest {
    web::test::TestRequest::post().uri(PATH).form(body)
}

#[pagetop::test]
async fn a_chosen_density_is_dispatched_to_the_action() {
    let response = send(
        post("density=compact")
            .header("test-user", "7")
            .header("PageTop-Expected-User", "7"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(received(Some(7), table::Density::Compact));

    let response = send(post("density=comfortable")).await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(received(None, table::Density::Comfortable), "anonymous");
}

#[pagetop::test]
async fn an_unknown_density_is_rejected() {
    for body in ["density=huge", "density=", "other=compact"] {
        let response = send(post(body).header("test-user", "9")).await;
        assert!(
            response.status().is_client_error(),
            "{body}: {}",
            response.status()
        );
    }
    let none = CHOSEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .all(|(user, _)| *user != Some(9));
    assert!(none);
}

#[pagetop::test]
async fn a_density_chosen_on_the_page_of_another_user_is_rejected() {
    let response = send(
        post("density=normal")
            .header("test-user", "8")
            .header("PageTop-Expected-User", "7"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert!(!received(Some(8), table::Density::Normal));
}

#[pagetop::test]
async fn the_route_only_accepts_post_and_static_files_are_still_served() {
    let response = send(web::test::TestRequest::get().uri(PATH)).await;
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);

    let response = send(web::test::TestRequest::get().uri("/pagetop/js/list-view.min.js")).await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[pagetop::test]
async fn with_a_listener_the_selector_says_where_to_send_the_changes() {
    Application::prepare(&DensityExtension).await;
    let mut list = ListView::new().with_table(
        Table::new()
            .with_column(Lc::n("Name"))
            .with_row(table::Row::new().with_cell(Lc::n("A"))),
    );
    let html = list.render(&mut Context::default()).await.into_string();

    assert!(html.contains(&format!(r#"data-save="{PATH}""#)), "{html}");
}
