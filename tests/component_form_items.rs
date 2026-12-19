use pagetop::prelude::*;

// Every list of value and label items takes a `(value, label)` tuple in `with_item()` and several
// items at once in `with_list()`, which appends them to the ones already added, and renders exactly
// as when each item is built with `new()`.

async fn render(mut component: impl Component) -> String {
    component
        .render(&mut Context::default())
        .await
        .into_string()
}

#[pagetop::test]
async fn select_field_takes_tuples_and_lists() {
    let base = || form::select::Field::new().with_name("size");
    let by_new = base()
        .with_item(form::select::Item::new("s", Lc::n("S")))
        .with_item(form::select::Item::new("m", Lc::n("M")))
        .with_item(form::select::Item::new("l", Lc::n("L")));
    let by_tuple = base()
        .with_item(("s", Lc::n("S")))
        .with_item(("m", Lc::n("M")))
        .with_item(("l", Lc::n("L")));
    let by_list = base()
        .with_item(("s", Lc::n("S")))
        .with_list([("m", Lc::n("M")), ("l", Lc::n("L"))]);
    let expected = render(by_new).await;
    assert!(
        expected.contains(r#"<option value="m">M</option>"#),
        "{expected}"
    );
    assert_eq!(render(by_tuple).await, expected);
    assert_eq!(render(by_list).await, expected);
}

#[pagetop::test]
async fn select_list_appends_after_the_entries_already_added() {
    let field = form::select::Field::new()
        .with_name("size")
        .with_item(form::select::Item::new("m", Lc::n("M")).with_disabled(true))
        .with_group(form::select::Group::new(Lc::n("Large")).with_list([("l", Lc::n("L"))]))
        .with_list(vec![
            form::select::Item::new("s", Lc::n("S")),
            form::select::Item::new("xs", Lc::n("XS")),
        ]);
    let html = render(field).await;
    let order: Vec<usize> = [
        r#"value="m""#,
        "<optgroup",
        r#"value="l""#,
        r#"value="s""#,
        r#"value="xs""#,
    ]
    .iter()
    .map(|needle| {
        html.find(needle)
            .unwrap_or_else(|| panic!("{needle}: {html}"))
    })
    .collect();
    assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{html}");
    assert!(
        html.contains(r#"<option value="m" disabled>M</option>"#),
        "{html}"
    );
}

#[pagetop::test]
async fn select_group_takes_tuples_and_lists() {
    let field = |group: form::select::Group| form::select::Field::new().with_group(group);
    let by_new = form::select::Group::new(Lc::n("Europe"))
        .with_item(form::select::Item::new("es", Lc::n("Spanish")))
        .with_item(form::select::Item::new("fr", Lc::n("French")));
    let by_tuple = form::select::Group::new(Lc::n("Europe"))
        .with_item(("es", Lc::n("Spanish")))
        .with_item(("fr", Lc::n("French")));
    let by_list = form::select::Group::new(Lc::n("Europe"))
        .with_item(("es", Lc::n("Spanish")))
        .with_list([("fr", Lc::n("French"))]);
    let expected = render(field(by_new)).await;
    assert_eq!(render(field(by_tuple)).await, expected);
    assert_eq!(render(field(by_list)).await, expected);
}

#[pagetop::test]
async fn autocomplete_takes_tuples_and_lists() {
    let base = || form::select::Autocomplete::new().with_name("fruit");
    let by_new = base()
        .with_item(form::select::Item::new("apple", Lc::n("Apple")))
        .with_item(form::select::Item::new("banana", Lc::n("Banana")));
    let by_tuple = base()
        .with_item(("apple", Lc::n("Apple")))
        .with_item(("banana", Lc::n("Banana")));
    let by_list = base()
        .with_item(("apple", Lc::n("Apple")))
        .with_list([("banana", Lc::n("Banana"))]);
    let expected = render(by_new).await;
    assert!(
        expected.contains(r#"<option value="Banana" data-value="banana">"#),
        "{expected}"
    );
    assert_eq!(render(by_tuple).await, expected);
    assert_eq!(render(by_list).await, expected);
}

#[pagetop::test]
async fn check_field_takes_tuples_and_lists() {
    let base = || form::check::Field::new().with_name("interests");
    let by_new = base()
        .with_item(form::check::Item::new("rust", Lc::n("Rust")))
        .with_item(form::check::Item::new("web", Lc::n("Web")));
    let by_tuple = base()
        .with_item(("rust", Lc::n("Rust")))
        .with_item(("web", Lc::n("Web")));
    let by_list = base()
        .with_item(("rust", Lc::n("Rust")))
        .with_list([("web", Lc::n("Web"))]);
    let expected = render(by_new).await;
    assert!(expected.contains(r#"value="web""#), "{expected}");
    assert_eq!(render(by_tuple).await, expected);
    assert_eq!(render(by_list).await, expected);
}

#[pagetop::test]
async fn radio_field_takes_tuples_and_lists() {
    let base = || form::radio::Field::new().with_name("frequency");
    let by_new = base()
        .with_item(form::radio::Item::new("daily", Lc::n("Daily")))
        .with_item(form::radio::Item::new("weekly", Lc::n("Weekly")));
    let by_tuple = base()
        .with_item(("daily", Lc::n("Daily")))
        .with_item(("weekly", Lc::n("Weekly")));
    let by_list = base()
        .with_item(("daily", Lc::n("Daily")))
        .with_list([("weekly", Lc::n("Weekly"))]);
    let expected = render(by_new).await;
    assert!(expected.contains(r#"value="weekly""#), "{expected}");
    assert_eq!(render(by_tuple).await, expected);
    assert_eq!(render(by_list).await, expected);
}

#[pagetop::test]
async fn alter_list_appends_like_with_list() {
    let mut field = form::radio::Field::new().with_name("frequency");
    field.alter_list([("daily", Lc::n("Daily"))]);
    field.alter_list([("weekly", Lc::n("Weekly"))]);
    let expected = form::radio::Field::new()
        .with_name("frequency")
        .with_list([("daily", Lc::n("Daily")), ("weekly", Lc::n("Weekly"))]);
    assert_eq!(render(field).await, render(expected).await);
}
