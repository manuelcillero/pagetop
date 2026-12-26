// The initial values of the name columns of a catalog with translations. A text of this test crate
// stands in for the name of a record.

use pagetop::prelude::*;
use pagetop_catalog::schema::name_values;
use pagetop_seaorm::migration::{Query, SqliteQueryBuilder};

include_locales!(LOCALES_TEST from "tests/locale");

#[pagetop::test]
async fn the_name_goes_in_the_default_language_and_the_rest_as_translations() {
    let values = name_values(&t!("red")).expect("a name");
    let sql = Query::insert()
        .into_table("colors")
        .columns(["name", "name_lang", "name_i18n"])
        .values_panic(values)
        .to_string(SqliteQueryBuilder);
    assert_eq!(
        sql,
        concat!(
            r#"INSERT INTO "colors" ("name", "name_lang", "name_i18n") VALUES "#,
            r#"('Red', 'en-US', "#,
            r#"'{"en-GB":"Red","es-ES":"Rojo"}')"#,
        )
    );
}

#[pagetop::test]
async fn without_any_text_there_are_no_values() {
    assert!(name_values(&Lc::none()).is_none());
}
