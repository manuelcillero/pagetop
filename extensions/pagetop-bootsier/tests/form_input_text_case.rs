// Bootsier renders its own markup for text inputs: the text case must reach the control as in the
// core component, also with a floating label, and never its container.

use pagetop::prelude::*;
use pagetop_bootsier::Bootsier;
use pagetop_bootsier::theme::*;

async fn render(field: &mut bs::form::input::Field) -> String {
    field
        .render(&mut Context::default().with_theme(&Bootsier))
        .await
        .into_string()
}

// The `<input>` tag of a rendered field, without the container around it.
fn input_tag(html: &str) -> &str {
    let start = html.find("<input").expect("input tag");
    &html[start..start + html[start..].find('>').expect("end of the input tag")]
}

#[pagetop::test]
async fn bootsier_input_renders_its_text_case_in_the_control() {
    for floating in [false, true] {
        let html = render(
            &mut bs::form::input::Field::text()
                .with_name("code")
                .with_label(Lc::n("Code"))
                .with_text_case(bs::form::input::TextCase::Upper)
                .with_floating_label(floating),
        )
        .await;
        let input = input_tag(&html);

        assert!(
            input.contains(r#"style="text-transform: uppercase;""#),
            "{html}"
        );
        assert!(input.contains(r#"autocapitalize="characters""#), "{html}");
        assert_eq!(html.matches("text-transform").count(), 1, "{html}");
    }
}

#[pagetop::test]
async fn bootsier_strict_password_keeps_its_mask() {
    let html = render(
        &mut bs::form::input::Field::strict_password()
            .with_name("secret")
            .with_text_case(bs::form::input::TextCase::Upper),
    )
    .await;

    assert!(
        input_tag(&html).contains(r#"style="-webkit-text-security: disc; text-security: disc;""#),
        "{html}"
    );
    assert!(!html.contains("text-transform"), "{html}");
    assert!(!html.contains("autocapitalize="), "{html}");
}
