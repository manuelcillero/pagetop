// Bootsier renders its own markup for text inputs, selects and textareas: the help text must stay
// linked to the control with `aria-describedby`, as in the core components.

use pagetop::prelude::*;
use pagetop_bootsier::Bootsier;
use pagetop_bootsier::theme::*;

async fn render(component: &mut impl Component) -> String {
    component
        .render(&mut Context::default().with_theme(&Bootsier))
        .await
        .into_string()
}

#[pagetop::test]
async fn bootsier_fields_point_to_their_help_text() {
    let help = || Lc::n("Help");
    let cases: [(String, &str); 3] = [
        (
            render(
                &mut bs::form::input::Field::text()
                    .with_name("a")
                    .with_help(help()),
            )
            .await,
            "edit-a-input-help",
        ),
        (
            render(
                &mut bs::form::select::Field::new()
                    .with_name("b")
                    .with_help(help()),
            )
            .await,
            "edit-b-select-help",
        ),
        (
            render(&mut bs::form::Textarea::new().with_name("c").with_help(help())).await,
            "edit-c-textarea-help",
        ),
    ];
    for (html, id) in cases {
        assert!(
            html.contains(&format!(r#"aria-describedby="{id}""#)),
            "{html}"
        );
        assert!(
            html.contains(&format!(r#"<div id="{id}" class="form-text">Help</div>"#)),
            "{html}"
        );
    }
}

// The select of Bootsier shows the warning of the core component after its help text, with the
// icon of Bootstrap Icons, and points to both in that order.
#[pagetop::test]
async fn bootsier_select_shows_its_warning() {
    let html = render(
        &mut bs::form::select::Field::new()
            .with_name("b")
            .with_help(Lc::n("Help"))
            .with_warning(Lc::n("Inactive")),
    )
    .await;
    assert!(html.contains("form-field-warning"), "{html}");
    assert!(
        html.contains(r#"aria-describedby="edit-b-select-help edit-b-select-warning""#),
        "{html}"
    );
    let help = html.find(r#"<div id="edit-b-select-help""#).expect("help");
    let notice = html
        .find(r#"<div id="edit-b-select-warning" class="form-text form-warning"><i "#)
        .expect("warning with its icon");
    assert!(help < notice, "{html}");
    assert!(
        html.contains("bi-exclamation-triangle") && html.contains("</i> Inactive</div>"),
        "{html}"
    );
}

// Also with a floating label, which goes after the select: the warning still follows the help.
#[pagetop::test]
async fn bootsier_floating_select_shows_its_warning() {
    let html = render(
        &mut bs::form::select::Field::new()
            .with_name("f")
            .with_label(Lc::n("Family"))
            .with_help(Lc::n("Help"))
            .with_warning(Lc::n("Inactive"))
            .with_floating_label(true),
    )
    .await;
    assert!(
        html.contains("form-field-warning") && html.contains("form-floating"),
        "{html}"
    );
    assert!(
        html.contains(r#"aria-describedby="edit-f-select-help edit-f-select-warning""#),
        "{html}"
    );
    let label = html.find("<label").expect("label");
    let help = html.find(r#"<div id="edit-f-select-help""#).expect("help");
    let notice = html
        .find(r#"<div id="edit-f-select-warning" class="form-text form-warning">"#)
        .expect("warning");
    assert!(label < help && help < notice, "{html}");
}

// The text input of Bootsier shows the warning of the core component too, also with a floating
// label, after its help text.
#[pagetop::test]
async fn bootsier_input_shows_its_warning() {
    for floating in [false, true] {
        let html = render(
            &mut bs::form::input::Field::text()
                .with_name("c")
                .with_label(Lc::n("Expiry"))
                .with_help(Lc::n("Help"))
                .with_warning(Lc::n("Already past"))
                .with_floating_label(floating),
        )
        .await;
        assert!(html.contains("form-field-warning"), "{html}");
        assert!(
            html.contains(r#"aria-describedby="edit-c-input-help edit-c-input-warning""#),
            "{html}"
        );
        let help = html.find(r#"<div id="edit-c-input-help""#).expect("help");
        let notice = html
            .find(r#"<div id="edit-c-input-warning" class="form-text form-warning"><i "#)
            .expect("warning with its icon");
        assert!(help < notice, "{html}");
        assert!(html.contains("</i> Already past</div>"), "{html}");
    }
}
