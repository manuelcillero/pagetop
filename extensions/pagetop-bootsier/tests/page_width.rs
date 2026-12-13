// Verifies that both templates of the theme limit the width of the page, the only limit that an
// inner `Container` gets unless it asks for its own.

use pagetop::prelude::*;
use pagetop_bootsier::{Bootsier, config};

fn request() -> HttpRequest {
    web::test::TestRequest::get().to_http_request()
}

async fn assert_only_the_template_limits_the_width(page: Page) {
    let html = page
        .with_theme(&Bootsier)
        .with_child(Container::new().with_id("inner").with_child(Lc::n("x")))
        .render()
        .await
        .unwrap()
        .into_string();
    let max_width = util::join!("max-width: ", config::SETTINGS.max_width.to_string());
    assert_eq!(html.matches(&max_width).count(), 1, "{html}");
    assert!(html.contains(r#"<div id="inner">x</div>"#), "{html}");
}

#[pagetop::test]
async fn the_standard_template_limits_the_width_of_the_page() {
    assert_only_the_template_limits_the_width(Page::new(request())).await;
}

#[pagetop::test]
async fn the_admin_template_limits_the_width_of_the_page() {
    assert_only_the_template_limits_the_width(Page::admin(request())).await;
}
