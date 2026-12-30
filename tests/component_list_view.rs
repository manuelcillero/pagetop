use pagetop::prelude::*;

// **< ListView >***********************************************************************************

fn pager() -> Pager {
    Pager::new()
        .with_base_path("/items")
        .with_current_page(1)
        .with_items_per_page(10)
        .with_total_items(50)
}

fn table() -> Table {
    Table::new()
        .with_column(Lc::n("Name"))
        .with_empty(Lc::n("No items"))
}

#[pagetop::test]
async fn renders_its_id_and_class() {
    let mut list = ListView::new().with_id("item-list").with_table(table());
    let html = list.render(&mut Context::default()).await.into_string();

    assert!(html.starts_with("<div"), "{html}");
    assert!(html.contains(r#"id="item-list""#), "{html}");
    assert!(html.contains(r#"class="list-view""#), "{html}");
}

#[pagetop::test]
async fn renders_the_parts_in_a_fixed_order() {
    // Added in reverse order on purpose: the output order must not depend on it.
    let mut list = ListView::new()
        .with_pager(pager())
        .with_table(table())
        .with_action(Button::anchor(Lc::n("New item"), "/items/new"));
    let mut cx = Context::default();
    cx.push_message(MessageLevel::Error, Lc::n("Something failed"));
    let html = list.render(&mut cx).await.into_string();

    let actions = html.find("list-view-actions").expect("actions");
    let message = html.find("Something failed").expect("message");
    let table = html.find("<table").expect("table");
    let pager = html.find("<nav").expect("pager");
    assert!(actions < message && message < table && table < pager);
}

#[pagetop::test]
async fn without_actions_or_rows_there_is_no_actions_row() {
    let mut list = ListView::new().with_table(table());
    let html = list.render(&mut Context::default()).await.into_string();

    assert!(!html.contains("list-view-actions"));
    assert!(html.contains("No items"));
}

#[pagetop::test]
async fn it_carries_a_summary_of_the_results_and_its_script() {
    let mut cx = Context::default();
    let mut list = ListView::new().with_table(table()).with_pager(pager());
    let html = list.render(&mut cx).await.into_string();
    let assets = cx.render_assets().into_string();

    // The total of the pager, not only the rows on this page.
    assert!(html.contains(r#"data-summary="50 results""#), "{html}");
    assert!(assets.contains("/pagetop/js/list-view.min.js"), "{assets}");
}

#[pagetop::test]
async fn without_a_pager_the_summary_counts_the_rows() {
    let mut list = ListView::new().with_table(
        table()
            .with_row(table::Row::new().with_cell(Lc::n("A")))
            .with_row(table::Row::new().with_cell(Lc::n("B"))),
    );
    let html = list.render(&mut Context::default()).await.into_string();
    assert!(html.contains(r#"data-summary="2 results""#), "{html}");

    let mut one =
        ListView::new().with_table(table().with_row(table::Row::new().with_cell(Lc::n("A"))));
    let html = one.render(&mut Context::default()).await.into_string();
    assert!(html.contains(r#"data-summary="1 result""#), "{html}");

    let mut none = ListView::new().with_table(table());
    let html = none.render(&mut Context::default()).await.into_string();
    assert!(html.contains(r#"data-summary="No results""#), "{html}");
}

// **< ListView - state kept by the filter >********************************************************

#[pagetop::test]
async fn filter_params_are_hidden_fields_of_the_filter_form() {
    let mut list = ListView::new()
        .with_table(table())
        .with_filter_id("item-filter")
        .with_filter_param("sort", "name")
        .with_filter_param("dir", "desc")
        .with_filter_param("empty", "");
    let html = list.render(&mut Context::default()).await.into_string();

    // Tied to the filter with `form`, so the browser submits them with it, from outside the form.
    assert!(
        html.contains(r#"<input type="hidden" form="item-filter" name="sort" value="name">"#),
        "{html}"
    );
    assert!(
        html.contains(r#"<input type="hidden" form="item-filter" name="dir" value="desc">"#),
        "{html}"
    );
    assert!(!html.contains(r#"name="empty""#), "{html}");
}

#[pagetop::test]
async fn without_filter_params_there_are_no_hidden_fields() {
    let mut list = ListView::new()
        .with_table(table())
        .with_filter_id("item-filter");
    let html = list.render(&mut Context::default()).await.into_string();

    assert!(!html.contains(r#"type="hidden""#), "{html}");
}

#[pagetop::test]
#[should_panic(expected = "ListView has filter params but no filter id")]
async fn filter_params_without_a_filter_id_are_a_misuse() {
    let mut list = ListView::new()
        .with_table(table())
        .with_filter_param("sort", "name");
    list.render(&mut Context::default()).await;
}

// **< Density selector >***************************************************************************

// The test settings name the app "Testing" and turn `secure_cookies` on.
const DENSITY_COOKIE: &str = "__Host-testing_table_density";

fn rows() -> Table {
    table()
        .with_row(table::Row::new().with_cell(Lc::n("A")))
        .with_row(table::Row::new().with_cell(Lc::n("B")))
}

// A context for `user` (anonymous with `None`) whose request carries the density cookie `value`.
fn context(user: Option<CurrentUser>, value: Option<&str>) -> Context {
    let mut request = web::test::TestRequest::get();
    if let Some(value) = value {
        request = request.header("cookie", format!("other=1; {DENSITY_COOKIE}={value}"));
    }
    if let Some(user) = user {
        request = request.with_extension(user);
    }
    Context::new(request.to_http_request())
}

async fn render(mut list: ListView, mut cx: Context) -> String {
    list.render(&mut cx).await.into_string()
}

fn pressed(html: &str) -> &str {
    let at = html
        .find(r#"aria-pressed="true""#)
        .expect("one option is pressed");
    let start = html[..at].rfind("data-density=\"").expect("its density") + 14;
    &html[start..start + html[start..].find('"').unwrap()]
}

#[pagetop::test]
async fn the_density_selector_is_rendered_hidden_above_a_table_with_rows() {
    let list = ListView::new()
        .with_table(rows())
        .with_pager(pager())
        .with_action(Button::anchor(Lc::n("New item"), "/items/new"));
    let html = render(list, context(None, None)).await;

    // In the actions row, after the buttons.
    let actions = html.find("list-view-actions").expect("actions");
    let button = html.find("New item").expect("button");
    let selector = html.find(r#"class="list-view-density""#).expect("selector");
    let table = html.find("<table").expect("table");
    assert!(
        actions < button && button < selector && selector < table,
        "{html}"
    );
    assert!(
        html.contains(r#"role="group" aria-label="Table view""#),
        "{html}"
    );
    assert!(
        html.contains(&format!(r#"data-cookie="{DENSITY_COOKIE}" data-owner="""#)),
        "{html}"
    );
    assert!(
        html.contains(" hidden>"),
        "shown only by the script: {html}"
    );
    assert!(
        !html.contains("data-save"),
        "nobody listens to the changes: {html}"
    );
    for (density, class, label) in [
        ("normal", None, "normal"),
        ("comfortable", Some("table-sm"), "comfortable"),
        ("compact", Some("table-xs"), "compact"),
    ] {
        let option = match class {
            Some(class) => format!(r#"data-density="{density}" data-class="{class}""#),
            None => format!(r#"data-density="{density}" aria-pressed"#),
        };
        assert!(html.contains(&option), "{option}: {html}");
        assert!(
            html.contains(&format!(">{label}</button>")),
            "{label}: {html}"
        );
    }
    assert_eq!(pressed(&html), "normal");
}

#[pagetop::test]
async fn without_actions_the_density_selector_has_the_actions_row_to_itself() {
    let html = render(ListView::new().with_table(rows()), context(None, None)).await;

    let actions = html.find("list-view-actions").expect("actions");
    let selector = html.find(r#"class="list-view-density""#).expect("selector");
    let table = html.find("<table").expect("table");
    assert!(actions < selector && selector < table, "{html}");
}

#[pagetop::test]
async fn without_rows_or_turned_off_there_is_no_density_selector() {
    let html = render(ListView::new().with_table(table()), context(None, None)).await;
    assert!(!html.contains("list-view-density"), "{html}");

    let list = ListView::new()
        .with_table(rows())
        .with_density_selector(false);
    let html = render(list, context(None, None)).await;
    assert!(!html.contains("list-view-density"), "{html}");
}

#[pagetop::test]
async fn the_density_given_to_the_table_is_the_starting_one() {
    let list = ListView::new().with_table(rows().with_density(table::Density::Compact));
    let html = render(list, context(None, None)).await;

    assert!(html.contains(r#"class="table table-xs""#), "{html}");
    assert_eq!(pressed(&html), "compact");
}

#[pagetop::test]
async fn the_density_of_the_cookie_applies_to_its_own_user() {
    let bob = || Some(CurrentUser::authenticated(7, "Bob"));

    let html = render(
        ListView::new().with_table(rows()),
        context(bob(), Some("7:compact")),
    )
    .await;
    assert!(html.contains(r#"class="table table-xs""#), "{html}");
    assert!(html.contains(r#"data-owner="7""#), "{html}");
    assert_eq!(pressed(&html), "compact");

    let html = render(
        ListView::new().with_table(rows()),
        context(None, Some(":comfortable")),
    )
    .await;
    assert!(
        html.contains(r#"class="table table-sm""#),
        "anonymous: {html}"
    );
}

#[pagetop::test]
async fn a_density_cookie_of_another_user_or_unknown_is_ignored() {
    let bob = || Some(CurrentUser::authenticated(7, "Bob"));
    for value in ["8:compact", ":compact", "compact", "7:huge", "7:"] {
        let html = render(
            ListView::new().with_table(rows()),
            context(bob(), Some(value)),
        )
        .await;
        assert!(html.contains(r#"class="table""#), "{value}: {html}");
        assert_eq!(pressed(&html), "normal", "{value}");
    }

    let html = render(
        ListView::new().with_table(rows()),
        context(None, Some("7:compact")),
    )
    .await;
    assert!(html.contains(r#"class="table""#), "anonymous: {html}");
}

#[pagetop::test]
async fn without_a_cookie_the_density_of_the_account_applies() {
    let bob = || Some(CurrentUser::authenticated(7, "Bob").with_table_density("comfortable"));

    let html = render(ListView::new().with_table(rows()), context(bob(), None)).await;
    assert!(html.contains(r#"class="table table-sm""#), "{html}");

    // The choice in this browser session is the latest one.
    let html = render(
        ListView::new().with_table(rows()),
        context(bob(), Some("7:compact")),
    )
    .await;
    assert!(html.contains(r#"class="table table-xs""#), "{html}");

    // Another user's cookie gives way to the account.
    let html = render(
        ListView::new().with_table(rows()),
        context(bob(), Some("8:normal")),
    )
    .await;
    assert!(html.contains(r#"class="table table-sm""#), "{html}");
}

#[pagetop::test]
async fn without_the_selector_the_table_keeps_its_own_density() {
    let bob = || Some(CurrentUser::authenticated(7, "Bob").with_table_density("compact"));
    let list = ListView::new()
        .with_table(rows().with_density(table::Density::Comfortable))
        .with_density_selector(false);
    let html = render(list, context(bob(), Some("7:compact"))).await;

    assert!(html.contains(r#"class="table table-sm""#), "{html}");
}
