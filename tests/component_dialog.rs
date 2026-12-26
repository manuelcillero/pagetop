use pagetop::prelude::*;

// The close button of a dialog has no visible text: screen readers announce
// `Dialog::close_label()`, translated into the language of the page.
#[pagetop::test]
async fn the_close_button_is_announced_in_the_language_of_the_page() {
    let mut dialog = Dialog::new().with_child(Html::with(|_| html! { p { "Body" } }));
    let mut cx = Context::default().with_langid(&Locale::resolve("es-ES"));
    let html = dialog.render(&mut cx).await.into_string();

    assert!(html.contains(r#"class="dialog-close""#), "{html}");
    assert!(html.contains(r#"aria-label="Cerrar diálogo""#), "{html}");
    assert_eq!(
        Dialog::close_label().lookup(&cx).as_deref(),
        Some("Cerrar diálogo")
    );
}
