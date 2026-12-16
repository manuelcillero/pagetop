// The initial values of the name columns of a catalog with translations. The name of a language,
// which PageTop translates, stands in for the one of a record.

use pagetop::prelude::*;
use pagetop_catalog::schema::name_values;
use pagetop_seaorm::migration::{Alias, Query, SqliteQueryBuilder};

#[pagetop::test]
async fn the_name_goes_in_the_default_language_and_the_rest_as_translations() {
    let values = name_values(&Lc::l("spanish_spain")).expect("a name");
    let sql = Query::insert()
        .into_table(Alias::new("colors"))
        .columns(["name", "name_lang", "name_i18n"].map(Alias::new))
        .values_panic(values)
        .to_string(SqliteQueryBuilder);
    assert_eq!(
        sql,
        concat!(
            r#"INSERT INTO "colors" ("name", "name_lang", "name_i18n") VALUES "#,
            r#"('Spanish (Spain)', 'en-US', "#,
            r#"'{"en-GB":"Spanish (Spain)","es-ES":"Español (España)"}')"#,
        )
    );
}

#[pagetop::test]
async fn without_any_text_there_are_no_values() {
    assert!(name_values(&Lc::none()).is_none());
}
