use pagetop::prelude::*;
use pagetop_admin::prelude::*;

// The form saves every value as text, so the defaults are kept the same way.
#[pagetop::test]
async fn defaults_are_kept_as_the_form_saves_values() {
    let default = |field: SettingField| field.default_value().cloned();
    let text = SettingField::text("notice", Lc::n("Notice")).with_default(&"Closed today");
    let number = SettingField::number("plots", Lc::n("Plots")).with_default(&42);
    let boolean = SettingField::boolean("open", Lc::n("Open")).with_default(&true);

    assert_eq!(default(text).as_deref(), Some("Closed today"));
    assert_eq!(default(number).as_deref(), Some("42"));
    assert_eq!(default(boolean).as_deref(), Some("true"));
}

#[pagetop::test]
async fn a_field_without_help_has_none() {
    let field = SettingField::text("notice", Lc::n("Notice"));
    assert!(field.help().is_none());
    let field = field.with_help(Lc::n("Shown on the home page."));
    assert!(!field.help().is_none());
}

#[pagetop::test]
async fn a_text_accepts_up_to_its_max_length_in_characters() {
    let field = SettingField::text("notice", Lc::n("Notice")).with_max_length(4);
    assert!(field.accepts("Ñand"));
    assert!(!field.accepts("Ñandú"));
    assert!(SettingField::text("notice", Lc::n("Notice")).accepts(&"x".repeat(1000)));
}

#[pagetop::test]
async fn a_required_field_does_not_accept_an_empty_value() {
    let field = SettingField::text("notice", Lc::n("Notice")).with_required(true);
    assert!(!field.accepts("  "));
    assert!(!SettingField::boolean("open", Lc::n("Open")).accepts(""));
}

#[pagetop::test]
async fn a_number_accepts_only_finite_values_within_its_range() {
    let field = SettingField::number("plots", Lc::n("Plots")).with_range(None, 10.0);
    assert!(field.accepts("-3"));
    assert!(field.accepts(" 10 "));
    assert!(!field.accepts("10.5"));
    assert!(!field.accepts("inf"));
    // The limits only apply to the kind of field they belong to.
    assert!(
        SettingField::text("notice", Lc::n("Notice"))
            .with_range(1.0, 2.0)
            .accepts("abc")
    );
}

#[pagetop::test]
#[should_panic(expected = "with_range() expects min <= max")]
async fn a_range_with_min_above_max_is_a_misuse() {
    let _ = SettingField::number("plots", Lc::n("Plots")).with_range(40.0, 1.0);
}
