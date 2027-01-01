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

// The `<input>` tag of a rendered field, without the container around it.
fn input_tag(html: &str) -> &str {
    let start = html.find("<input").expect("input tag");
    &html[start..start + html[start..].find('>').expect("end of the input tag")]
}

#[pagetop::test]
async fn text_case_is_absent_by_default() {
    let mut field = form::input::Field::text().with_label(Lc::n("Code"));
    let html = field.render(&mut Context::default()).await.into_string();

    assert!(!html.contains("text-transform"), "{html}");
    assert!(!html.contains("autocapitalize="), "{html}");
}

// The style goes in the control itself: Chrome does not pass `text-transform` from the container
// to a form control, and in the container it would also reach the label.
#[pagetop::test]
async fn text_case_is_rendered_in_the_control() {
    for (case, style, keyboard) in [
        (form::input::TextCase::Upper, "uppercase", "characters"),
        (form::input::TextCase::Lower, "lowercase", "none"),
    ] {
        let mut field = form::input::Field::text()
            .with_name("code")
            .with_label(Lc::n("Code"))
            .with_text_case(case);
        let html = field.render(&mut Context::default()).await.into_string();
        let input = input_tag(&html);

        assert!(
            input.contains(&format!(r#"style="text-transform: {style};""#)),
            "{html}"
        );
        assert!(
            input.contains(&format!(r#"autocapitalize="{keyboard}""#)),
            "{html}"
        );
        assert_eq!(html.matches("text-transform").count(), 1, "{html}");
    }
}

#[pagetop::test]
async fn text_case_can_be_cleared_with_none() {
    let mut field = form::input::Field::text()
        .with_text_case(form::input::TextCase::Upper)
        .with_text_case(None);
    let html = field.render(&mut Context::default()).await.into_string();

    assert!(!html.contains("style="), "{html}");
    assert!(!html.contains("autocapitalize="), "{html}");
}

// A strict password keeps the style that masks its characters and takes no text case: it could not
// be seen, and the virtual keyboard would change what is typed without showing it.
#[pagetop::test]
async fn a_strict_password_keeps_its_mask_with_a_text_case() {
    let mut field =
        form::input::Field::strict_password().with_text_case(form::input::TextCase::Upper);
    let html = field.render(&mut Context::default()).await.into_string();

    assert!(
        input_tag(&html).contains(r#"style="-webkit-text-security: disc; text-security: disc;""#),
        "{html}"
    );
    assert!(!html.contains("text-transform"), "{html}");
    assert!(!html.contains("autocapitalize="), "{html}");
}
