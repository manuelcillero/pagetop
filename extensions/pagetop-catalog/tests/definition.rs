use pagetop::prelude::*;
use pagetop_catalog::{Catalog, Field, FieldRecord, FieldRecords};
use pagetop_seaorm::db::*;

use std::collections::HashMap;

// Wrong uses of the definition API fail in development (`debug_assert!`).

#[pagetop::test]
#[should_panic(expected = "must be lowercase ASCII letters, digits and underscores")]
async fn a_catalog_name_must_be_an_identifier() {
    let _ = Catalog::new("Colors", "shop", Lc::n("Colors"));
}

#[pagetop::test]
#[should_panic(expected = "use with_code(false)")]
async fn a_code_cannot_have_zero_length() {
    let _ = Catalog::new("colors", "shop", Lc::n("Colors")).with_code_max_len(0);
}

// Setting a length does not bring the code back.
#[pagetop::test]
async fn only_with_code_decides_whether_there_is_a_code() {
    let catalog = Catalog::new("colors", "shop", Lc::n("Colors"));
    assert!(catalog.has_code());
    let catalog = catalog.with_code(false).with_code_max_len(8);
    assert!(!catalog.has_code());
    assert_eq!(catalog.key_columns(), ["name"]);
    let catalog = catalog.with_code(true);
    assert_eq!((catalog.has_code(), catalog.code_max_len()), (true, 8));
    assert_eq!(catalog.key_columns(), ["code"]);
}

#[pagetop::test]
#[should_panic(expected = "with_filter() only applies")]
async fn only_some_fields_can_filter() {
    let _ = Field::text("hex", Lc::n("Hex")).with_filter(true);
}

#[pagetop::test]
#[should_panic(expected = "with_sort() only applies")]
async fn a_field_shown_by_its_label_cannot_sort() {
    let _ =
        Field::choice("finish", Lc::n("Finish"), vec![("matte", Lc::n("Matte"))]).with_sort(true);
}

#[pagetop::test]
#[should_panic(expected = "with_sort() only applies")]
async fn a_field_with_records_cannot_sort() {
    let _ = Field::integer("keeper_id", Lc::n("Keeper"))
        .with_records(Nobody)
        .with_sort(true);
}

#[pagetop::test]
#[should_panic(expected = "a field with_records() cannot be sorted")]
async fn a_field_that_sorts_cannot_have_records() {
    let _ = Field::integer("keeper_id", Lc::n("Keeper"))
        .with_sort(true)
        .with_records(Nobody);
}

#[pagetop::test]
#[should_panic(expected = "with_range() only applies to integer fields")]
async fn a_range_needs_an_integer() {
    let _ = Field::decimal("inches", Lc::n("Inches")).with_range(1, 10);
}

#[pagetop::test]
#[should_panic(expected = "with_decimal_range() only applies to decimal fields")]
async fn a_decimal_range_needs_a_decimal() {
    let _ = Field::integer("shade", Lc::n("Shade")).with_decimal_range(1.0, 10.0);
}

#[pagetop::test]
#[should_panic(expected = "with_suggestions() only applies to text fields")]
async fn only_a_text_offers_suggestions() {
    let _ = Field::textarea("notes", Lc::n("Notes")).with_suggestions(true);
}

struct Nobody;

#[async_trait]
impl FieldRecords for Nobody {
    async fn by_id(&self, _: &[i32]) -> Result<Vec<FieldRecord>, DbErr> {
        Ok(Vec::new())
    }

    async fn by_key(&self, _: &[String]) -> Result<HashMap<String, i32>, DbErr> {
        Ok(HashMap::new())
    }
}

#[pagetop::test]
#[should_panic(expected = "with_records() only applies to integer fields")]
async fn the_id_of_a_record_is_an_integer() {
    let _ = Field::reference("keeper_id", Lc::n("Keeper"), "keepers").with_records(Nobody);
}

// Each option is painted as a checkbox with its value in the name, which is normalized: marking one
// of these would mark the other too.
#[pagetop::test]
#[should_panic(expected = "must differ in more than case and spaces")]
async fn the_options_of_a_multiple_choice_do_not_share_their_checkbox() {
    let options = vec![("C", Lc::n("C antigen")), ("c", Lc::n("c antigen"))];
    let _ = Field::choices("antigens", Lc::n("Antigens"), options);
}
