use pagetop::prelude::*;
use pagetop_catalog::localized;

use serde_json::json;

// The name of a record in a language, read from the value of its `name_i18n` column.

#[pagetop::test]
async fn the_full_language_comes_first() {
    let translations = json!({ "en": "Another", "en-US": "Other" });
    let name = localized("Otro", Some(&translations), &Locale::resolve("en-US"));
    assert_eq!(name, "Other");
}

#[pagetop::test]
async fn the_language_alone_is_tried_next() {
    let translations = json!({ "en": "Other" });
    let name = localized("Otro", Some(&translations), &Locale::resolve("en-US"));
    assert_eq!(name, "Other");
}

#[pagetop::test]
async fn without_a_translation_the_name_is_kept() {
    let es = Locale::resolve("es-ES");
    assert_eq!(localized("Otro", None, &es), "Otro");
    for translations in [
        json!({}),
        json!({ "en-US": "Other" }),
        json!({ "es-ES": 5 }),
        json!({ "es-ES": "" }),
        json!({ "es-ES": "  " }),
        json!(5),
    ] {
        assert_eq!(
            localized("Otro", Some(&translations), &es),
            "Otro",
            "{translations}"
        );
    }
}
