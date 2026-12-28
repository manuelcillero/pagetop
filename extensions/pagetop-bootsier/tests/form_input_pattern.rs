// Bootsier renders its own markup for text inputs: the pattern must reach the control as in the
// core component, also with a floating label.

use pagetop::prelude::*;
use pagetop_bootsier::Bootsier;
use pagetop_bootsier::theme::*;

async fn render(field: &mut bs::form::input::Field) -> String {
    field
        .render(&mut Context::default().with_theme(&Bootsier))
        .await
        .into_string()
}

#[pagetop::test]
async fn bootsier_input_renders_its_pattern() {
    for floating in [false, true] {
        let html = render(
            &mut bs::form::input::Field::text()
                .with_name("code")
                .with_label(Lc::n("Code"))
                .with_pattern(r" *[0-9A-F\-]{4} *")
                .with_floating_label(floating),
        )
        .await;

        assert!(html.contains(r#"pattern=" *[0-9A-F\-]{4} *""#), "{html}");
    }
}

#[pagetop::test]
async fn bootsier_input_omits_an_empty_pattern() {
    let html = render(
        &mut bs::form::input::Field::text()
            .with_name("code")
            .with_pattern("[0-9]{4}")
            .with_pattern(""),
    )
    .await;

    assert!(!html.contains("pattern="), "{html}");
}
