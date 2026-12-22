use pagetop::prelude::*;

// The warning of a field goes below the control, after its help text, with an icon; the control
// points to both with `aria-describedby`, and the container gets `form-field-warning` so that the
// theme frames the control. It is not marked as invalid: the value can be sent.

async fn render(component: &mut impl Component) -> String {
    component
        .render(&mut Context::default())
        .await
        .into_string()
}

fn warning() -> Lc {
    Lc::n("Inactive")
}

#[pagetop::test]
async fn a_select_shows_its_warning_after_its_help() {
    let html = render(
        &mut form::select::Field::new()
            .with_name("e")
            .with_help(Lc::n("Help"))
            .with_warning(warning()),
    )
    .await;
    assert!(
        html.contains(r#"class="form-field form-field-select form-field-warning""#),
        "{html}"
    );
    assert!(
        html.contains(r#"aria-describedby="edit-e-select-help edit-e-select-warning""#),
        "{html}"
    );
    let help = html.find(r#"<div id="edit-e-select-help""#).expect("help");
    let notice = html
        .find(r#"<div id="edit-e-select-warning" class="form-text form-warning"><svg"#)
        .expect("warning with its icon");
    assert!(help < notice, "{html}");
    assert!(html.contains("</svg> Inactive</div>"), "{html}");
    assert!(!html.contains("aria-invalid"), "{html}");
}

#[pagetop::test]
async fn a_warning_without_help_is_the_only_description() {
    let html = render(
        &mut form::select::Field::new()
            .with_name("e")
            .with_warning(warning()),
    )
    .await;
    assert!(
        html.contains(r#"aria-describedby="edit-e-select-warning""#),
        "{html}"
    );
}

#[pagetop::test]
async fn without_a_warning_nothing_changes() {
    let html = render(
        &mut form::select::Field::new()
            .with_name("e")
            .with_help(Lc::n("Help")),
    )
    .await;
    assert!(!html.contains("warning"), "{html}");
    assert!(
        html.contains(r#"aria-describedby="edit-e-select-help""#),
        "{html}"
    );
    let html = render(&mut form::select::Autocomplete::new().with_name("m")).await;
    assert!(
        !html.contains("warning") && !html.contains("aria-describedby"),
        "{html}"
    );
}

#[pagetop::test]
async fn an_autocomplete_shows_its_warning_after_its_help() {
    let html = render(
        &mut form::select::Autocomplete::new()
            .with_name("m")
            .with_help(Lc::n("Help"))
            .with_warning(warning()),
    )
    .await;
    assert!(
        html.contains("form-field form-field-autocomplete form-field-warning"),
        "{html}"
    );
    assert!(
        html.contains(r#"aria-describedby="edit-m-input-help edit-m-input-warning""#),
        "{html}"
    );
    let help = html.find(r#"<div id="edit-m-input-help""#).expect("help");
    let notice = html
        .find(r#"<div id="edit-m-input-warning" class="form-text form-warning">"#)
        .expect("warning");
    assert!(help < notice, "{html}");
}

#[pagetop::test]
async fn an_input_shows_its_warning_after_its_help() {
    let html = render(
        &mut form::input::Field::text()
            .with_name("d")
            .with_help(Lc::n("Help"))
            .with_warning(warning()),
    )
    .await;
    assert!(
        html.contains(r#"class="form-field form-field-text form-field-warning""#),
        "{html}"
    );
    assert!(
        html.contains(r#"aria-describedby="edit-d-input-help edit-d-input-warning""#),
        "{html}"
    );
    let help = html.find(r#"<div id="edit-d-input-help""#).expect("help");
    let notice = html
        .find(r#"<div id="edit-d-input-warning" class="form-text form-warning"><svg"#)
        .expect("warning with its icon");
    assert!(help < notice, "{html}");
    assert!(!html.contains("aria-invalid"), "{html}");

    let html = render(&mut form::input::Field::text().with_name("d")).await;
    assert!(
        !html.contains("warning") && !html.contains("aria-describedby"),
        "{html}"
    );
}

#[pagetop::test]
async fn the_warning_part_renders_nothing_without_text() {
    let none = Lc::none();
    let warning = form::parts::Warning::new(&none, Some("edit-x"));
    assert_eq!(warning.id(), None);
    assert_eq!(
        warning.render(&mut Context::default()).await.into_string(),
        ""
    );
    let text = Lc::n("Check it");
    let warning = form::parts::Warning::new(&text, None);
    assert_eq!(warning.id(), None);
    let html = warning.render(&mut Context::default()).await.into_string();
    assert!(
        html.starts_with(r#"<div class="form-text form-warning"><svg"#)
            && html.ends_with(" Check it</div>"),
        "{html}"
    );
}

// The text is escaped: it may carry the name of a record.
#[pagetop::test]
async fn the_warning_text_is_escaped() {
    let text = Lc::n("\"A <b>\" is inactive");
    let warning = form::parts::Warning::new(&text, Some("edit-x"));
    let html = warning.render(&mut Context::default()).await.into_string();
    assert!(
        html.ends_with(" &quot;A &lt;b&gt;&quot; is inactive</div>"),
        "{html}"
    );
}
