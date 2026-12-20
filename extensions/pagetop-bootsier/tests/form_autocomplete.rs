// Bootsier renders its own markup for text fields, text areas and selects: they must turn the
// browser's suggestions off unless the field asks for them, as the core ones do.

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
async fn bootsier_fields_turn_autocomplete_off_by_default() {
    let html = [
        render(&mut bs::form::input::Field::search().with_name("q")).await,
        render(
            &mut bs::form::input::Field::text()
                .with_name("name")
                .with_floating_label(true),
        )
        .await,
        render(&mut bs::form::Textarea::new().with_name("notes")).await,
        render(
            &mut bs::form::select::Field::new()
                .with_name("size")
                .with_list([("s", Lc::n("S"))]),
        )
        .await,
    ];
    for html in html {
        assert!(html.contains(r#"autocomplete="off""#), "{html}");
    }
}

#[pagetop::test]
async fn bootsier_fields_render_the_autocomplete_they_ask_for() {
    let cases = [
        (
            render(
                &mut bs::form::input::Field::text()
                    .with_name("username")
                    .with_autocomplete(form::Autocomplete::username()),
            )
            .await,
            "username",
        ),
        (
            render(
                &mut bs::form::Textarea::new()
                    .with_name("address")
                    .with_autocomplete(form::Autocomplete::token(
                        form::AutofillField::StreetAddress,
                    )),
            )
            .await,
            "street-address",
        ),
        (
            render(
                &mut bs::form::select::Field::new()
                    .with_name("country")
                    .with_list([("es", Lc::n("Spain"))])
                    .with_autocomplete(form::Autocomplete::token(form::AutofillField::Country)),
            )
            .await,
            "country",
        ),
    ];
    for (html, value) in cases {
        let expected = format!(r#"autocomplete="{value}""#);
        assert!(html.contains(&expected), "expected {expected} in {html}");
    }
}

#[pagetop::test]
async fn bootsier_strict_fields_keep_autocomplete_off_when_asked_for_it() {
    let html = render(
        &mut bs::form::input::Field::strict_password()
            .with_name("token")
            .with_autocomplete(form::Autocomplete::current_password()),
    )
    .await;
    assert!(html.contains(r#"autocomplete="off""#), "{html}");
    assert!(
        !html.contains(r#"autocomplete="current-password""#),
        "{html}"
    );
}
