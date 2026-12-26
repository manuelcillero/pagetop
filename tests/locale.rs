use pagetop::prelude::*;

// Translations of this test crate, so that `t!("key")` has a set of its own.
include_locales!(LOCALES_TEST from "tests/locale");

async fn setup() {
    Application::new().await;
}

#[pagetop::test]
async fn literal_text() {
    setup().await;

    let lc = Lc::n("© 2025 PageTop");
    assert_eq!(lc.get(), Some("© 2025 PageTop".to_string()));
}

#[pagetop::test]
async fn translation_without_args() {
    setup().await;

    let lc = t!("test_hello_world");
    let translation = lc.lookup(&Locale::resolve("es-ES"));
    assert_eq!(translation, Some("¡Hola mundo!".to_string()));
}

// `t!("key")` translates with the set of the crate that calls it, and only with it: the keys of
// PageTop are out of its reach.
#[pagetop::test]
async fn macro_translates_with_the_set_of_its_crate() {
    setup().await;

    let es = Locale::resolve("es-ES");
    assert_eq!(
        t!("test_hello_world").lookup(&es),
        Some("¡Hola mundo!".to_string())
    );
    assert_eq!(t!("dialog_close").lookup(&es), None);

    // Same as the constructor, with a key computed at run time and the trailing comma that
    // `rustfmt` adds when it splits a long call.
    let key = util::join!("test_hello", "_world");
    assert_eq!(
        t!(key.clone(),).lookup(&es),
        Lc::t(key, &LOCALES_TEST).lookup(&es)
    );
}

#[pagetop::test]
async fn translation_with_args() {
    setup().await;

    let lc = t!("test_hello_user").with_arg("userName", "Manuel");
    let translation = lc.lookup(&Locale::resolve("es-ES"));
    assert_eq!(translation, Some("¡Hola, Manuel!".to_string()));
}

// Text arguments may come from user data: `markup()` must not let them inject markup.
#[pagetop::test]
async fn using_escapes_text_args() {
    setup().await;

    let lc = t!("test_hello_user").with_arg("userName", r#"<a href="x">Ana & "Luis"</a>"#);
    assert_eq!(
        lc.markup(&Locale::resolve("es-ES")).into_string(),
        "¡Hola, &lt;a href=&quot;x&quot;&gt;Ana &amp; &quot;Luis&quot;&lt;/a&gt;!"
    );
}

// `lookup()` returns plain text, escaped later where it is used (e.g. in an attribute).
#[pagetop::test]
async fn lookup_does_not_escape_text_args() {
    setup().await;

    let lc = t!("test_hello_user").with_arg("userName", "Ana & <Luis>");
    assert_eq!(
        lc.lookup(&Locale::resolve("es-ES")),
        Some("¡Hola, Ana & <Luis>!".to_string())
    );
}

#[pagetop::test]
async fn using_keeps_markup_args() {
    setup().await;

    let name = "Ana & Luis";
    let lc = t!("test_hello_user").with_markup("userName", html! { strong { (name) } });
    assert_eq!(
        lc.markup(&Locale::resolve("es-ES")).into_string(),
        "¡Hola, <strong>Ana &amp; Luis</strong>!"
    );
}

#[pagetop::test]
async fn translation_with_plural_and_select() {
    setup().await;

    let lc = t!("test_shared_photos").with_args(vec![
        ("userName", "Roberto"),
        ("photoCount", "3"),
        ("userGender", "male"),
    ]);
    let translation = lc.lookup(&Locale::resolve("es-ES")).unwrap();
    assert!(translation.contains("añadido 3 nuevas fotos de él"));
}

// `with_arg()` only interpolates text: `photoCount` as a string ("3") can never select the `[one]`
// plural branch, whatever its value. Only `with_number()` produces a real numeric argument that
// Fluent's plural rules can match against.
#[pagetop::test]
async fn translation_with_number_selects_the_singular_plural_branch() {
    setup().await;

    let lc = t!("test_shared_photos")
        .with_arg("userName", "Roberto")
        .with_number("photoCount", 1)
        .with_arg("userGender", "male");
    let translation = lc.lookup(&Locale::resolve("es-ES")).unwrap();
    assert!(translation.contains("ha añadido una nueva foto de él"));
}

#[pagetop::test]
async fn check_fallback_language() {
    setup().await;

    let lc = t!("test_hello_world");
    let translation = lc.lookup(&Locale::resolve("xx-YY")); // Falls back to "en-US".
    assert_eq!(translation, Some("Hello world!".to_string()));
}

#[pagetop::test]
async fn check_unknown_key() {
    setup().await;

    let lc = t!("non-existent-key");
    let translation = lc.lookup(&Locale::resolve("en-US"));
    assert_eq!(translation, None);
}

// `markup()` renders literal text (`Lc::n()`) as HTML-escaped `Markup`, because it may come from
// runtime data (e.g. a menu title or a role label) rather than developer-authored content.
#[pagetop::test]
async fn literal_text_is_escaped_when_rendered_as_markup() {
    setup().await;

    let lc = Lc::n("<script>alert(1)</script>");
    let markup = lc.markup(&Locale::default());
    assert_eq!(
        markup.into_string(),
        "&lt;script&gt;alert(1)&lt;/script&gt;"
    );
}

// Translation keys (`t!()`) are developer-authored `.ftl` content that may embed HTML on purpose
// (e.g. `<strong>`), so `markup()` must keep rendering them unescaped.
#[pagetop::test]
async fn translated_text_is_not_escaped_when_rendered_as_markup() {
    setup().await;

    let lc = t!("test_hello_world");
    let markup = lc.markup(&Locale::resolve("en-US"));
    assert_eq!(markup.into_string(), "Hello world!");
}

#[pagetop::test]
async fn collation_key_is_case_and_accent_insensitive() {
    setup().await;

    let lower = Lc::n("café").collation_key(&Locale::default());
    let upper = Lc::n("CAFÉ").collation_key(&Locale::default());
    assert_eq!(lower, upper);
}

// Vowels with a tilde or a ring sort with their base letter, not after "z".
#[pagetop::test]
async fn collation_key_folds_vowels_with_tilde_or_ring() {
    setup().await;

    let language = Locale::default();
    let mut words = ["Saudi", "São", "Mozart", "Mõisa", "Albania", "Åland"];
    words.sort_by_cached_key(|w| language.collation_key(w));
    assert_eq!(
        words,
        ["Åland", "Albania", "Mõisa", "Mozart", "São", "Saudi"]
    );
}

// Each letter that is reduced gives the key of its base letter, in lowercase and in uppercase.
#[pagetop::test]
async fn collation_key_reduces_each_letter_to_its_base() {
    setup().await;

    let language = Locale::default();
    for (letters, base) in [
        ("áàäâãå", "a"),
        ("éèëê", "e"),
        ("íìïî", "i"),
        ("óòöôõ", "o"),
        ("úùüû", "u"),
        ("ç", "c"),
    ] {
        let key = language.collation_key(base);
        for letter in letters.chars().chain(letters.to_uppercase().chars()) {
            assert_eq!(
                language.collation_key(letter.to_string()),
                key,
                "letter '{letter}'"
            );
        }
    }
}

// `ñ` sorts as its own letter (Spanish/RAE order), between "n..." and "o...", not merged with `n`
// like the other accented letters.
#[pagetop::test]
async fn collation_key_orders_n_tilde_like_spanish() {
    setup().await;

    let mut words = vec![Lc::n("Ñu"), Lc::n("Nube"), Lc::n("Oso"), Lc::n("Café")];
    words.sort_by_key(|w| w.collation_key(&Locale::default()));

    let sorted: Vec<_> = words.iter().map(|w| w.get().unwrap()).collect();
    assert_eq!(sorted, vec!["Café", "Nube", "Ñu", "Oso"]);
}

// Minimal pair sharing the same prefix ("an-"/"añ-"): the comparison is decided by the second
// letter alone (`n` < `ñ`), regardless of how the words continue afterwards ("anual" has more
// letters after the `n` than "año" has after the `ñ`, and still sorts first).
#[pagetop::test]
async fn collation_key_orders_n_tilde_before_further_letters() {
    setup().await;

    let mut words = [Lc::n("Año"), Lc::n("Anzuelo"), Lc::n("Anual")];
    words.sort_by_key(|w| w.collation_key(&Locale::default()));

    let sorted: Vec<_> = words.iter().map(|w| w.get().unwrap()).collect();
    assert_eq!(sorted, vec!["Anual", "Anzuelo", "Año"]);
}

// `collation_key()` sorts the *resolved* translation, not the raw key, so the same `Lc` yields a
// different key depending on the language passed in.
#[pagetop::test]
async fn collation_key_sorts_the_resolved_translation() {
    setup().await;

    let lc = t!("test_hello_world");
    let key_en = lc.collation_key(&Locale::resolve("en-US"));
    let key_es = lc.collation_key(&Locale::resolve("es-ES"));
    assert_ne!(key_en, key_es);
}

// A nested localized text is translated in the language of the text that contains it.
#[pagetop::test]
async fn nested_lc_uses_the_same_language() {
    setup().await;

    let lc = t!("test_hello_user").with_lc("userName", t!("test_hello_world"));
    assert_eq!(
        lc.lookup(&Locale::resolve("es-ES")),
        Some("¡Hola, ¡Hola mundo!!".to_string())
    );
    assert_eq!(
        lc.lookup(&Locale::resolve("en-US")),
        Some("Hello, Hello world!!".to_string())
    );
}

// A nested fixed text is escaped by `markup()` like any other text argument.
#[pagetop::test]
async fn using_escapes_nested_fixed_text() {
    setup().await;

    let lc = t!("test_hello_user").with_lc("userName", Lc::n("<b>Ana</b>"));
    assert_eq!(
        lc.markup(&Locale::resolve("es-ES")).into_string(),
        "¡Hola, &lt;b&gt;Ana&lt;/b&gt;!"
    );
}

// Without escaping (`lookup()`), a nested fixed text is kept as it is.
#[pagetop::test]
async fn lookup_keeps_nested_fixed_text() {
    setup().await;

    let lc = t!("test_hello_user").with_lc("userName", Lc::n("<b>Ana</b>"));
    assert_eq!(
        lc.lookup(&Locale::resolve("es-ES")),
        Some("¡Hola, <b>Ana</b>!".to_string())
    );
}

// A nested translation is trusted text, but `markup()` still escapes its own text arguments.
#[pagetop::test]
async fn using_escapes_the_arguments_of_a_nested_translation() {
    setup().await;

    let inner = t!("test_hello_user").with_arg("userName", "<i>Ana</i>");
    let lc = t!("test_hello_user").with_lc("userName", inner);
    assert_eq!(
        lc.markup(&Locale::resolve("es-ES")).into_string(),
        "¡Hola, ¡Hola, &lt;i&gt;Ana&lt;/i&gt;!!"
    );
}

// A nested empty text (`Lc::none()`) leaves the argument empty.
#[pagetop::test]
async fn nested_none_is_an_empty_argument() {
    setup().await;

    let lc = t!("test_hello_user").with_lc("userName", Lc::none());
    assert_eq!(
        lc.lookup(&Locale::resolve("es-ES")),
        Some("¡Hola, !".to_string())
    );
}
