use pagetop::prelude::*;

// The value of a list field chooses its items: the select options, the radio button and the check
// boxes with that value, compared without the surrounding spaces and with the case as it is.

async fn render(mut component: impl Component) -> String {
    component
        .render(&mut Context::default())
        .await
        .into_string()
}

fn sizes() -> form::select::Field {
    form::select::Field::new()
        .with_name("size")
        .with_item(("", Lc::n("-")))
        .with_list([("s", Lc::n("S")), ("m", Lc::n("M"))])
        .with_group(form::select::Group::new(Lc::n("Large")).with_list([("l", Lc::n("L"))]))
}

fn selected(html: &str) -> Vec<&str> {
    html.split("<option ")
        .skip(1)
        .filter(|option| option.split('>').next().unwrap().contains(" selected"))
        .map(|option| option.split('"').nth(1).unwrap())
        .collect()
}

// **< select::Field >******************************************************************************

#[pagetop::test]
async fn the_value_chooses_an_option_also_in_a_group() {
    assert_eq!(selected(&render(sizes().with_value("m")).await), ["m"]);
    assert_eq!(selected(&render(sizes().with_value(" l ")).await), ["l"]);
    assert_eq!(selected(&render(sizes().with_value("")).await), [""]);
}

#[pagetop::test]
async fn without_a_matching_value_no_option_is_chosen() {
    assert!(selected(&render(sizes()).await).is_empty());
    assert!(selected(&render(sizes().with_value("M")).await).is_empty());
    assert!(selected(&render(sizes().with_value("xl")).await).is_empty());
}

#[pagetop::test]
async fn a_multiple_select_chooses_every_value() {
    let field = sizes().with_multiple(true).with_values(["s", "l"]);
    assert_eq!(selected(&render(field).await), ["s", "l"]);
}

#[pagetop::test]
async fn each_value_replaces_the_previous_ones() {
    let field = sizes()
        .with_multiple(true)
        .with_values(["s", "l"])
        .with_value("m");
    assert_eq!(selected(&render(field).await), ["m"]);
    let field = sizes().with_value("m").with_values(["s"]);
    assert_eq!(selected(&render(field).await), ["s"]);
}

// Themes that paint their own select ask the field which items are chosen.
#[pagetop::test]
async fn is_selected_tells_whether_an_item_has_a_value_of_the_field() {
    let field = sizes().with_value("m");
    assert!(field.is_selected(&form::select::Item::new(" m", Lc::n("M"))));
    assert!(!field.is_selected(&form::select::Item::new("s", Lc::n("S"))));
    assert!(!sizes().is_selected(&form::select::Item::new("", Lc::n("-"))));
}

// **< radio::Field >*******************************************************************************

fn plans() -> form::radio::Field {
    form::radio::Field::new().with_name("plan").with_list([
        ("monthly", Lc::n("Monthly")),
        ("annual", Lc::n("Annual")),
        ("annual", Lc::n("Annual again")),
    ])
}

#[pagetop::test]
async fn the_value_checks_the_first_radio_button_with_it() {
    let html = render(plans().with_value(" annual ")).await;
    assert_eq!(html.matches(" checked").count(), 1, "{html}");
    assert!(
        html.contains(
            r#"id="edit-plan-radio-2" class="form-check-input" name="plan" value="annual" checked"#
        ),
        "{html}"
    );
}

#[pagetop::test]
async fn without_a_matching_value_no_radio_button_is_checked() {
    for field in [
        plans(),
        plans().with_value("Monthly"),
        plans().with_value(""),
    ] {
        let html = render(field).await;
        assert!(!html.contains(" checked"), "{html}");
    }
}

#[pagetop::test]
async fn checked_index_is_the_first_radio_button_with_the_value() {
    assert_eq!(plans().with_value(" annual ").checked_index(), Some(1));
    assert_eq!(plans().with_value("monthly").checked_index(), Some(0));
    assert_eq!(plans().with_value("Monthly").checked_index(), None);
    assert_eq!(plans().checked_index(), None);
}

// **< check::Field >*******************************************************************************

#[pagetop::test]
async fn the_values_check_their_boxes() {
    let field = form::check::Field::new()
        .with_name("interests")
        .with_list([
            ("rust", Lc::n("Rust")),
            ("web", Lc::n("Web")),
            ("ai", Lc::n("AI")),
        ])
        .with_values(["ai", " rust", "Web", "games"]);
    let html = render(field).await;
    assert_eq!(html.matches(" checked").count(), 2, "{html}");
    assert!(html.contains(r#"value="rust" checked"#), "{html}");
    assert!(html.contains(r#"value="ai" checked"#), "{html}");
}

#[pagetop::test]
async fn is_checked_tells_whether_a_box_has_a_value_of_the_group() {
    let field = form::check::Field::new()
        .with_name("interests")
        .with_values(["rust"]);
    assert!(field.is_checked(&form::check::Item::new(" rust", Lc::n("Rust"))));
    assert!(!field.is_checked(&form::check::Item::new("Rust", Lc::n("Rust"))));
    assert!(!field.is_checked(&form::check::Item::new("web", Lc::n("Web"))));
}
