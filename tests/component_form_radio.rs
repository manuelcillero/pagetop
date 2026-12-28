use pagetop::prelude::*;

// Returns the opening tags of the radio buttons.
fn inputs(html: &str) -> Vec<&str> {
    html.split("<input")
        .skip(1)
        .map(|tag| &tag[..tag.find('>').unwrap()])
        .collect()
}

async fn render(field: form::radio::Field) -> String {
    let mut field = field
        .with_name("frequency")
        .with_label(Lc::n("Frequency"))
        .with_item(form::radio::Item::new("daily", Lc::n("Daily")))
        .with_item(form::radio::Item::new("weekly", Lc::n("Weekly")));
    field.render(&mut Context::default()).await.into_string()
}

// ARIA marks the group as required, not each radio button, and not every screen reader announces
// the `required` of a radio button: with the asterisk of the label hidden from them, the group
// says that it is required.
#[pagetop::test]
async fn a_required_radio_group_is_announced_as_required() {
    let html = render(form::radio::Field::new().with_required(true)).await;

    assert!(html.contains(r#"role="radiogroup""#), "{html}");
    assert!(html.contains(r#"aria-required="true""#), "{html}");
    let inputs = inputs(&html);
    assert_eq!(inputs.len(), 2, "{html}");
    assert!(inputs.iter().all(|tag| tag.contains(" required")), "{html}");
}

#[pagetop::test]
async fn an_optional_radio_group_is_not_announced_as_required() {
    let html = render(form::radio::Field::new()).await;

    assert!(html.contains(r#"role="radiogroup""#), "{html}");
    assert!(!html.contains("aria-required"), "{html}");
    assert!(
        inputs(&html).iter().all(|tag| !tag.contains("required")),
        "{html}"
    );
}
