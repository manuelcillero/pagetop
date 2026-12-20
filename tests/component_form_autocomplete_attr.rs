// Form fields turn the browser's suggestions and autofill off unless the field asks for them.

use pagetop::prelude::*;

async fn render(component: &mut impl Component) -> String {
    component
        .render(&mut Context::default())
        .await
        .into_string()
}

#[pagetop::test]
async fn fields_turn_autocomplete_off_by_default() {
    let html = [
        render(&mut form::input::Field::text().with_name("name")).await,
        render(&mut form::input::Field::search().with_name("q")).await,
        render(&mut form::input::Field::email().with_name("email")).await,
        render(&mut form::input::Field::password().with_name("password")).await,
        render(&mut form::Textarea::new().with_name("notes")).await,
        render(
            &mut form::select::Field::new()
                .with_name("size")
                .with_list([("s", Lc::n("S")), ("m", Lc::n("M"))]),
        )
        .await,
        render(&mut form::Number::new().with_name("quantity")).await,
    ];
    for html in html {
        assert!(html.contains(r#"autocomplete="off""#), "{html}");
    }
}

#[pagetop::test]
async fn fields_render_the_autocomplete_they_ask_for() {
    let cases = [
        (
            render(
                &mut form::input::Field::email()
                    .with_name("email")
                    .with_autocomplete(form::Autocomplete::email()),
            )
            .await,
            "email",
        ),
        (
            render(
                &mut form::input::Field::search()
                    .with_name("q")
                    .with_autocomplete(form::Autocomplete::On),
            )
            .await,
            "on",
        ),
        (
            render(
                &mut form::Textarea::new()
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
                &mut form::select::Field::new()
                    .with_name("country")
                    .with_list([("es", Lc::n("Spain"))])
                    .with_autocomplete(form::Autocomplete::token(form::AutofillField::Country)),
            )
            .await,
            "country",
        ),
        (
            render(
                &mut form::Number::new()
                    .with_name("year")
                    .with_autocomplete(form::Autocomplete::token(form::AutofillField::CcExpYear)),
            )
            .await,
            "cc-exp-year",
        ),
    ];
    for (html, value) in cases {
        let expected = format!(r#"autocomplete="{value}""#);
        assert!(html.contains(&expected), "expected {expected} in {html}");
        assert!(!html.contains(r#"autocomplete="off""#), "{html}");
    }
}

#[pagetop::test]
async fn strict_fields_keep_autocomplete_off_when_asked_for_it() {
    let html = render(
        &mut form::input::Field::strict_text()
            .with_name("ident")
            .with_autocomplete(form::Autocomplete::username()),
    )
    .await;
    assert!(html.contains(r#"autocomplete="off""#), "{html}");
    assert!(!html.contains(r#"autocomplete="username""#), "{html}");
}
