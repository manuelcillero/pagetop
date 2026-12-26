// Verifies that the texts the theme paints come translated: its own, from its catalog, and those of
// the core components it paints in its own way, from the component (`nav::Item`, `Dropdown`,
// `Navbar`, `Dialog`).

use pagetop::prelude::*;
use pagetop_bootsier::Bootsier;
use pagetop_bootsier::theme::*;

fn request() -> HttpRequest {
    web::test::TestRequest::get().to_http_request()
}

#[pagetop::test]
async fn a_dropdown_without_title_gets_the_translated_default() {
    let mut nav = Nav::new().with_item(bs::nav::Item::dropdown(
        Dropdown::new().with_item(dropdown::Item::link(Lc::n("x"), "/x")),
    ));
    let mut cx = Context::new(request())
        .with_theme(&Bootsier)
        .with_langid(&Locale::resolve("es-ES"));
    let html = nav.render(&mut cx).await.into_string();
    assert!(html.contains("Menú desplegable"), "{html}");
}

#[pagetop::test]
async fn the_split_dropdown_toggle_is_translated() {
    let mut dropdown = Dropdown::new()
        .with_title(Lc::n("Menu"))
        .with_button_split(true)
        .with_item(dropdown::Item::link(Lc::n("x"), "/x"));
    let mut cx = Context::new(request())
        .with_theme(&Bootsier)
        .with_langid(&Locale::resolve("es-ES"));
    let html = dropdown.render(&mut cx).await.into_string();
    // Bootstrap's own split button, with the text of the core component.
    assert!(html.contains("dropdown-toggle-split"), "{html}");
    assert!(
        html.contains(r#"<span class="visually-hidden">Mostrar/ocultar menú</span>"#),
        "{html}"
    );
}

#[pagetop::test]
async fn the_navbar_toggle_button_is_translated() {
    let mut navbar = Navbar::simple_toggle().with_item(navbar::Item::nav(
        Nav::new().with_item(nav::Item::link(Lc::n("x"), "/x")),
    ));
    let mut cx = Context::new(request())
        .with_theme(&Bootsier)
        .with_langid(&Locale::resolve("es-ES"));
    let html = navbar.render(&mut cx).await.into_string();
    // Bootstrap's own toggle button, with the text of the core component.
    assert!(html.contains(r#"class="navbar-toggler""#), "{html}");
    assert!(
        html.contains(r#"aria-label="Mostrar/ocultar navegación""#),
        "{html}"
    );
}

#[pagetop::test]
async fn the_dialog_close_button_is_translated() {
    let mut dialog = Dialog::new().with_child(Html::with(|_| html! { p { "Body" } }));
    let mut cx = Context::new(request())
        .with_theme(&Bootsier)
        .with_langid(&Locale::resolve("es-ES"));
    let html = dialog.render(&mut cx).await.into_string();
    // Bootstrap's own close button, with the text of the core component.
    assert!(html.contains(r#"class="btn-close""#), "{html}");
    assert!(html.contains(r#"aria-label="Cerrar diálogo""#), "{html}");
}

#[pagetop::test]
async fn the_confirmation_buttons_are_translated() {
    let html = Page::new(request())
        .with_theme(&Bootsier)
        .with_langid(&Locale::resolve("es-ES"))
        .render()
        .await
        .unwrap()
        .into_string();
    assert!(html.contains(r#"data-confirm-ok="Aceptar""#), "{html}");
    assert!(html.contains(r#"data-confirm-cancel="Cancelar""#), "{html}");
}
