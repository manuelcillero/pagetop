use pagetop::prelude::*;

fn render(preload: Preload) -> String {
    Context::default()
        .with_assets(preload)
        .render_assets()
        .into_string()
}

#[pagetop::test]
async fn only_fonts_are_preloaded_with_crossorigin_by_default() {
    let font = render(Preload::font("/inter.woff2"));
    assert!(font.contains(
        r#"<link rel="preload" href="/inter.woff2" as="font" type="font/woff2" crossorigin>"#
    ));
    let image = render(Preload::image("/hero.png"));
    assert!(image.contains(r#"<link rel="preload" href="/hero.png" as="image">"#));
}

#[pagetop::test]
async fn crossorigin_can_be_added_and_removed() {
    let image = render(Preload::image("/hero.png").with_crossorigin(true));
    assert!(image.contains(r#"<link rel="preload" href="/hero.png" as="image" crossorigin>"#));
    let font = render(Preload::font("/inter.woff2").with_crossorigin(false));
    assert!(!font.contains("crossorigin"));
}
