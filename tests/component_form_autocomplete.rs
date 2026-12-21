use pagetop::prelude::*;

fn cities() -> form::select::Autocomplete {
    form::select::Autocomplete::new()
        .with_name("city")
        .with_item(form::select::Item::new("1", Lc::n("Almería")))
        .with_item(form::select::Item::new("2", Lc::n("Alicante")))
        .with_item(form::select::Item::new("3", Lc::n("Badajoz")))
}

async fn render(mut field: form::select::Autocomplete) -> String {
    field.render(&mut Context::default()).await.into_string()
}

// **< Sent fields >********************************************************************************

// The name carries the value of the chosen option, in a hidden field; the written text goes with
// the name followed by `_text`. The hidden field is only sent once the script enables it: without
// JavaScript, the initial value would go with any text.
#[pagetop::test]
async fn sends_the_value_in_a_hidden_field_and_the_text_apart() {
    let html = render(cities()).await;

    assert!(
        html.contains(r#"<input type="hidden" name="city" autocomplete="off" disabled>"#),
        "{html}"
    );
    assert!(html.contains(r#"name="city_text""#), "{html}");
    assert!(html.contains(r#"id="edit-city-input""#), "{html}");
    // The browser's own list of written values would cover the one of the field.
    assert!(html.contains(r#"autocomplete="off""#), "{html}");
}

#[pagetop::test]
async fn without_a_name_it_sends_nothing() {
    let html = render(form::select::Autocomplete::new()).await;

    assert!(!html.contains("name="), "{html}");
}

// **< Chosen option >******************************************************************************

// The field shows the text of the option with the given value.
#[pagetop::test]
async fn the_value_shows_the_text_of_its_option() {
    let html = render(cities().with_value("2")).await;

    assert!(
        html.contains(r#"<input type="hidden" name="city" value="2" autocomplete="off" disabled>"#),
        "{html}"
    );
    assert!(html.contains(r#"value="Alicante" list="#), "{html}");
}

// A value with no option and no text would look empty and still send the previous option.
#[pagetop::test]
async fn a_value_without_a_text_is_not_sent() {
    let html = render(cities().with_value("9")).await;

    assert!(
        html.contains(r#"<input type="hidden" name="city" autocomplete="off" disabled>"#),
        "{html}"
    );
    assert!(!html.contains(r#"value="9""#), "{html}");
}

// A text that is not in the list (to show the form again with an error), or the one of an option
// that was not added (the chosen one of a field that searches on the server).
#[pagetop::test]
async fn the_text_can_be_given_apart_from_the_options() {
    let html = render(cities().with_text("Villanueva")).await;
    assert!(html.contains(r#"value="Villanueva" list="#), "{html}");
    assert!(
        html.contains(r#"<input type="hidden" name="city" autocomplete="off" disabled>"#),
        "{html}"
    );

    let field = form::select::Autocomplete::new()
        .with_name("city")
        .with_value("28")
        .with_text("Madrid");
    let html = render(field).await;
    assert!(html.contains(r#"value="Madrid" list="#), "{html}");
    assert!(
        html.contains(r#"name="city" value="28" autocomplete="off" disabled>"#),
        "{html}"
    );
}

// **< Options >************************************************************************************

// Without JavaScript the browser suggests the options of the `<datalist>`, writing their text; the
// script reads their value from `data-value`.
#[pagetop::test]
async fn the_options_go_in_a_datalist_with_their_text_and_value() {
    let field =
        cities().with_item(form::select::Item::new("4", Lc::n("Ávila")).with_disabled(true));
    let html = render(field).await;

    assert!(html.contains(r#"list="edit-city-options""#), "{html}");
    assert!(
        html.contains(r#"<datalist id="edit-city-options">"#),
        "{html}"
    );
    assert!(
        html.contains(r#"<option value="Almería" data-value="1"></option>"#),
        "{html}"
    );
    assert!(
        html.contains(r#"<option value="Ávila" data-value="4" disabled></option>"#),
        "{html}"
    );
}

#[pagetop::test]
async fn the_text_of_an_option_is_escaped_in_its_attribute() {
    let field = form::select::Autocomplete::new()
        .with_name("title")
        .with_item(form::select::Item::new("1", Lc::n(r#"The "Quote" <b>"#)));
    let html = render(field).await;

    assert!(
        html.contains(r#"value="The &quot;Quote&quot; &lt;b&gt;""#),
        "{html}"
    );
    assert!(!html.contains("<b>"), "{html}");
}

// The options that a search sends back replace the `<datalist>` of the field.
#[pagetop::test]
async fn render_options_paints_the_list_that_replaces_the_one_of_the_field() {
    let items = [
        form::select::Item::new("1", Lc::n("Almería")),
        form::select::Item::new("2", Lc::n("Alicante")),
    ];
    let html =
        form::select::Autocomplete::render_options(&items, &Context::default()).into_string();

    assert_eq!(
        html,
        concat!(
            r#"<datalist><option value="Almería" data-value="1"></option>"#,
            r#"<option value="Alicante" data-value="2"></option></datalist>"#,
        )
    );
}

// **< Behaviour for the script >*******************************************************************

#[pagetop::test]
async fn tells_the_script_how_to_suggest_by_default() {
    let html = render(cities()).await;

    assert!(html.contains(r#"data-min-chars="1""#), "{html}");
    assert!(html.contains(r#"data-max-options="10""#), "{html}");
    assert!(html.contains(r#"data-match="prefix""#), "{html}");
    assert!(!html.contains("data-free-text"), "{html}");
    assert!(!html.contains("data-external-search"), "{html}");
    assert!(!html.contains("data-open-on-focus"), "{html}");
    assert!(!html.contains("data-auto-highlight"), "{html}");
    // Only a field that searches outside waits for an answer.
    assert!(!html.contains("data-search-timeout"), "{html}");
    assert!(!html.contains("data-unavailable"), "{html}");
    // The texts of the list, in the language of the request.
    assert!(html.contains(r#"data-no-match="No matches""#), "{html}");
    assert!(html.contains("data-more="), "{html}");
    // Only a create button leaves a text in the field that is not valid.
    assert!(!html.contains("data-invalid"), "{html}");
    assert!(
        html.contains(r#"class="form-field form-field-autocomplete""#),
        "{html}"
    );
    assert!(html.contains(r#"role="listbox""#), "{html}");
    assert!(html.contains(r#"role="status""#), "{html}");
}

#[pagetop::test]
async fn tells_the_script_the_chosen_behaviour() {
    let field = cities()
        .with_min_chars(3)
        .with_max_options(5)
        .with_match(form::select::Match::WordPrefix)
        .with_free_text(true)
        .with_external_search(true)
        .with_open_on_focus(true)
        .with_auto_highlight(true);
    let html = render(field).await;

    assert!(html.contains(r#"data-min-chars="3""#), "{html}");
    assert!(html.contains("data-open-on-focus"), "{html}");
    assert!(html.contains("data-auto-highlight"), "{html}");
    assert!(html.contains(r#"data-max-options="5""#), "{html}");
    assert!(html.contains(r#"data-match="word-prefix""#), "{html}");
    assert!(html.contains("data-free-text"), "{html}");
    assert!(html.contains("data-external-search"), "{html}");
    assert!(html.contains(r#"data-search-timeout="5000""#), "{html}");
    assert!(
        html.contains(r#"data-unavailable="The options could not be searched: try again""#),
        "{html}"
    );
}

// The script reads the time limit in milliseconds; less than a second is taken as one, and more
// than `setTimeout()` takes (it would expire at once) as its maximum.
#[pagetop::test]
async fn the_search_timeout_stays_within_what_the_script_takes() {
    let field = cities()
        .with_external_search(true)
        .with_search_timeout(Duration::seconds(2));
    assert_eq!(field.search_timeout(), Duration::seconds(2));
    let html = render(field).await;
    assert!(html.contains(r#"data-search-timeout="2000""#), "{html}");

    let field = cities()
        .with_external_search(true)
        .with_search_timeout(Duration::milliseconds(300));
    let html = render(field).await;
    assert!(html.contains(r#"data-search-timeout="1000""#), "{html}");

    let field = cities()
        .with_external_search(true)
        .with_search_timeout(Duration::days(30));
    let html = render(field).await;
    assert!(
        html.contains(r#"data-search-timeout="2147483647""#),
        "{html}"
    );
}

// The script reads where to look for the text from these values.
#[pagetop::test]
async fn each_match_has_the_value_the_script_reads() {
    assert_eq!(form::select::Match::default(), form::select::Match::Prefix);
    assert_eq!(form::select::Match::Prefix.to_string(), "prefix");
    assert_eq!(form::select::Match::WordPrefix.to_string(), "word-prefix");
    assert_eq!(form::select::Match::Contains.to_string(), "contains");
}

#[pagetop::test]
async fn at_least_one_option_is_shown() {
    let html = render(cities().with_max_options(0)).await;

    assert!(html.contains(r#"data-max-options="1""#), "{html}");
}

#[pagetop::test]
async fn the_page_gets_the_script_of_the_field() {
    let mut cx = Context::default();
    cities().render(&mut cx).await;
    let assets = cx.render_assets().into_string();

    assert!(
        assets.contains("/pagetop/js/autocomplete.min.js"),
        "{assets}"
    );
}

// **< Create button >******************************************************************************

// The last option of the list, with the text of the button, presses it, so the button is not
// shown.
#[pagetop::test]
async fn the_create_button_is_there_but_hidden() {
    let field = cities().with_create(
        Button::plain(Lc::n("New city"))
            .with_prop(PropsOp::set("data-dialog-toggle", "modal"))
            .with_prop(PropsOp::set("data-dialog-target", "#new-city")),
    );
    let html = render(field).await;

    assert!(
        html.contains(r#"<div class="autocomplete-create" hidden><button"#),
        "{html}"
    );
    assert!(html.contains("New city"), "{html}");
    // What is written waits for the new option without being valid.
    assert!(
        html.contains(r#"data-invalid="Choose an option from the list""#),
        "{html}"
    );
}

// As free text, what is written is valid while the new option is being created.
#[pagetop::test]
async fn as_free_text_the_create_button_leaves_the_text_valid() {
    let field = cities()
        .with_free_text(true)
        .with_create(Button::plain(Lc::n("New city")));
    let html = render(field).await;

    assert!(html.contains("autocomplete-create"), "{html}");
    assert!(!html.contains("data-invalid"), "{html}");
}

#[pagetop::test]
async fn without_a_create_button_there_is_nothing_to_press() {
    let html = render(cities()).await;

    assert!(!html.contains("autocomplete-create"), "{html}");
}

// **< Disabled and read-only >*********************************************************************

// Disabled, nothing is sent (the hidden field too) and nothing can be written: no list and no
// button. The script is still loaded, for the enabled field that may replace it later.
#[pagetop::test]
async fn disabled_it_sends_nothing_but_loads_the_script() {
    let mut cx = Context::default();
    let mut field = cities()
        .with_value("1")
        .with_create(Button::plain(Lc::n("New city")))
        .with_disabled(true);
    let html = field.render(&mut cx).await.into_string();
    let assets = cx.render_assets().into_string();

    assert!(
        html.contains(r#"<input type="hidden" name="city" value="1" autocomplete="off" disabled>"#),
        "{html}"
    );
    assert!(html.contains("disabled>"), "{html}");
    assert!(!html.contains("autocomplete-popup"), "{html}");
    assert!(!html.contains("New city"), "{html}");
    assert!(assets.contains("autocomplete.min.js"), "{assets}");
}

// Its text cannot change, so the hidden field is sent without the script.
#[pagetop::test]
async fn read_only_it_keeps_its_value_without_a_list() {
    let html = render(cities().with_value("1").with_readonly(true)).await;

    assert!(
        html.contains(r#"<input type="hidden" name="city" value="1" autocomplete="off">"#),
        "{html}"
    );
    assert!(html.contains("readonly"), "{html}");
    assert!(!html.contains("autocomplete-popup"), "{html}");
}

// **< Identifiers >********************************************************************************

#[pagetop::test]
async fn input_id_follows_the_name_or_the_own_id() {
    assert_eq!(cities().input_id().as_deref(), Some("edit-city-input"));
    assert_eq!(
        cities().with_id("place").input_id().as_deref(),
        Some("place-input")
    );
    assert_eq!(form::select::Autocomplete::new().input_id(), None);

    let html = render(cities().with_id("place")).await;
    assert!(html.contains(r#"id="place-input""#), "{html}");
    assert!(html.contains(r#"id="place-list""#), "{html}");
}

#[pagetop::test]
async fn label_and_help_point_to_the_text_field() {
    let field = cities()
        .with_label(Lc::n("City"))
        .with_help(Lc::n("Where you live"))
        .with_required(true);
    let html = render(field).await;

    assert!(html.contains(r#"for="edit-city-input""#), "{html}");
    assert!(
        html.contains(r#"aria-describedby="edit-city-input-help""#),
        "{html}"
    );
    assert!(html.contains("required"), "{html}");
}
