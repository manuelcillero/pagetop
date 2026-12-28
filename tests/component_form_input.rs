use pagetop::prelude::*;

#[pagetop::test]
async fn label_is_absent_by_default() {
    let mut field = form::input::Field::text();
    let html = field.render(&mut Context::default()).await.into_string();

    assert!(!html.contains(r#"class="form-label""#));
}

#[pagetop::test]
async fn label_is_rendered_when_set() {
    let mut field = form::input::Field::text().with_label(Lc::n("Full name"));
    let html = field.render(&mut Context::default()).await.into_string();

    assert!(html.contains(r#"class="form-label""#));
    assert!(html.contains("Full name"));
}

#[pagetop::test]
async fn label_can_be_cleared_with_lc_none() {
    let mut field = form::input::Field::text()
        .with_label(Lc::n("Full name"))
        .with_label(Lc::none());
    let html = field.render(&mut Context::default()).await.into_string();

    assert!(!html.contains(r#"class="form-label""#));
    assert!(!html.contains("Full name"));
}

#[pagetop::test]
async fn help_text_is_absent_by_default() {
    let mut field = form::input::Field::text();
    let html = field.render(&mut Context::default()).await.into_string();

    assert!(!html.contains(r#"class="form-text""#));
}

#[pagetop::test]
async fn help_text_is_rendered_when_set() {
    let mut field = form::input::Field::text().with_help(Lc::n("We never share your data."));
    let html = field.render(&mut Context::default()).await.into_string();

    assert!(html.contains(r#"class="form-text""#));
    assert!(html.contains("We never share your data."));
}

#[pagetop::test]
async fn placeholder_attribute_is_absent_by_default() {
    let mut field = form::input::Field::text();
    let html = field.render(&mut Context::default()).await.into_string();

    assert!(!html.contains("placeholder="));
}

#[pagetop::test]
async fn placeholder_attribute_is_present_when_set() {
    let mut field = form::input::Field::text().with_placeholder(Lc::n("Enter your name"));
    let html = field.render(&mut Context::default()).await.into_string();

    assert!(html.contains(r#"placeholder="Enter your name""#));
}

#[pagetop::test]
async fn placeholder_attribute_can_be_cleared_with_lc_none() {
    let mut field = form::input::Field::text()
        .with_placeholder(Lc::n("Enter your name"))
        .with_placeholder(Lc::none());
    let html = field.render(&mut Context::default()).await.into_string();

    assert!(!html.contains("placeholder="));
}

#[pagetop::test]
async fn pattern_attribute_is_absent_by_default() {
    let mut field = form::input::Field::text();
    let html = field.render(&mut Context::default()).await.into_string();

    assert!(!html.contains("pattern="));
}

// The expression reaches the browser as written: the spaces at its ends are part of it, and
// trimming them would leave a leading "*", an invalid expression that the browser ignores.
#[pagetop::test]
async fn pattern_attribute_is_rendered_as_written() {
    let mut field = form::input::Field::text().with_pattern(r" *[\-:.]*[0-9]{5} *");
    let html = field.render(&mut Context::default()).await.into_string();

    assert!(html.contains(r#"pattern=" *[\-:.]*[0-9]{5} *""#), "{html}");
}

#[pagetop::test]
async fn pattern_attribute_is_escaped() {
    let mut field = form::input::Field::text().with_pattern(r#"[^"&]+"#);
    let html = field.render(&mut Context::default()).await.into_string();

    assert!(html.contains(r#"pattern="[^&quot;&amp;]+""#), "{html}");
}

// An empty `pattern` attribute would only accept an empty field, so it is never rendered.
#[pagetop::test]
async fn pattern_attribute_can_be_cleared_with_an_empty_string() {
    let mut field = form::input::Field::text()
        .with_pattern("[0-9]{5}")
        .with_pattern("");
    let html = field.render(&mut Context::default()).await.into_string();

    assert!(!html.contains("pattern="), "{html}");
}

#[pagetop::test]
async fn pattern_attribute_is_rendered_in_every_kind() {
    for field in [
        form::input::Field::text(),
        form::input::Field::password(),
        form::input::Field::strict_text(),
        form::input::Field::strict_password(),
        form::input::Field::search(),
        form::input::Field::email(),
        form::input::Field::telephone(),
        form::input::Field::url(),
    ] {
        let mut field = field.with_pattern("[a-z]+");
        let html = field.render(&mut Context::default()).await.into_string();

        assert!(html.contains(r#"pattern="[a-z]+""#), "{html}");
    }
}
