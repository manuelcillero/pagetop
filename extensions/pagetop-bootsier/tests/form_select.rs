// Bootsier renders its own markup for selects: it must choose the options by the value of the
// field, as the core one does.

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
async fn bootsier_select_chooses_the_value_of_the_field() {
    let html = render(
        &mut bs::form::select::Field::new()
            .with_name("size")
            .with_list([("s", Lc::n("S")), ("m", Lc::n("M"))])
            .with_group(bs::form::select::Group::new(Lc::n("Large")).with_list([("l", Lc::n("L"))]))
            .with_multiple(true)
            .with_values(["m", "l"]),
    )
    .await;
    assert!(html.contains(r#"<option value="s">S</option>"#), "{html}");
    assert!(
        html.contains(r#"<option value="m" selected>M</option>"#),
        "{html}"
    );
    assert!(
        html.contains(r#"<option value="l" selected>L</option>"#),
        "{html}"
    );
}
