// Bootsier renders its own markup for text inputs, text areas and lists: the focus that a form asks
// for must reach the control as in the core components.

use pagetop::prelude::*;
use pagetop_bootsier::Bootsier;
use pagetop_bootsier::theme::*;

async fn render(form: Form) -> String {
    let mut form = form
        .with_autofocus(true)
        .with_child(form::input::Field::text().with_name("next"));
    form.render(&mut Context::default().with_theme(&Bootsier))
        .await
        .into_string()
}

// Returns the tag of every control rendered with the `autofocus` attribute.
fn focused(html: &str) -> Vec<&str> {
    html.split(['<', '>'])
        .filter(|tag| tag.split_whitespace().any(|attr| attr == "autofocus"))
        .collect()
}

#[pagetop::test]
async fn bootsier_gives_the_focus_of_the_form_to_its_first_text_field() {
    for floating in [false, true] {
        let html = render(
            Form::new().with_child(
                bs::form::input::Field::text()
                    .with_name("first")
                    .with_label(Lc::n("First"))
                    .with_floating_label(floating),
            ),
        )
        .await;

        let focused = focused(&html);
        assert!(
            focused.len() == 1 && focused[0].contains(r#"name="first""#),
            "{html}"
        );
    }

    let html = render(Form::new().with_child(bs::form::Textarea::new().with_name("first"))).await;
    let focused = focused(&html);
    assert!(
        focused.len() == 1 && focused[0].starts_with("textarea "),
        "{html}"
    );
}

#[pagetop::test]
async fn bootsier_passes_the_focus_of_a_first_list_to_the_next_field() {
    let html =
        render(Form::new().with_child(bs::form::select::Field::new().with_name("first"))).await;

    let focused = focused(&html);
    assert!(
        focused.len() == 1 && focused[0].contains(r#"name="next""#),
        "{html}"
    );
}
