use pagetop::prelude::*;

// Returns the `name` of every control rendered with the `autofocus` attribute, in document order.
fn focused(html: &str) -> Vec<String> {
    html.split('<')
        .filter_map(|tag| tag.split_once('>').map(|(inside, _)| inside))
        .filter(|tag| tag.split_whitespace().any(|attr| attr == "autofocus"))
        .map(|tag| {
            let start = tag.find("name=\"").expect("the focused control has a name") + 6;
            let end = start
                + tag[start..]
                    .find('"')
                    .expect("the name attribute is closed");
            tag[start..end].to_string()
        })
        .collect()
}

async fn render(form: Form) -> String {
    let mut form = form;
    form.render(&mut Context::default()).await.into_string()
}

fn text(name: &str) -> form::input::Field {
    form::input::Field::text().with_name(name)
}

#[pagetop::test]
async fn no_field_takes_the_focus_unless_the_form_asks_for_it() {
    let html = render(
        Form::new()
            .with_child(text("first"))
            .with_child(text("second")),
    )
    .await;

    assert!(focused(&html).is_empty(), "{html}");
}

#[pagetop::test]
async fn the_first_text_field_takes_the_focus_of_the_form() {
    let html = render(
        Form::new()
            .with_autofocus(true)
            .with_child(text("first"))
            .with_child(text("second"))
            .with_child(form::Textarea::new().with_name("third")),
    )
    .await;

    assert_eq!(focused(&html), ["first"], "{html}");
}

#[pagetop::test]
async fn the_focus_reaches_the_first_field_wherever_it_is_in_the_form() {
    let html = render(
        Form::new()
            .with_autofocus(true)
            .with_child(form::Hidden::new().with_name("token").with_value("x"))
            .with_child(
                form::Fieldset::new().with_child(
                    Grid::new()
                        .with_child(text("nested"))
                        .with_child(text("beside")),
                ),
            )
            .with_child(text("after")),
    )
    .await;

    assert_eq!(focused(&html), ["nested"], "{html}");
}

// A form that asks for the focus, with the given field first and a text field after it.
fn first(field: impl Component) -> Form {
    Form::new()
        .with_autofocus(true)
        .with_child(field)
        .with_child(text("next"))
}

#[pagetop::test]
async fn every_kind_of_field_written_with_the_keyboard_takes_the_focus() {
    let forms = [
        (
            "email",
            first(form::input::Field::email().with_name("email")),
        ),
        (
            "search",
            first(form::input::Field::search().with_name("search")),
        ),
        ("notes", first(form::Textarea::new().with_name("notes"))),
        ("day", first(form::date::Field::date().with_name("day"))),
        ("amount", first(form::Number::new().with_name("amount"))),
        (
            "city_text",
            first(form::select::Autocomplete::new().with_name("city")),
        ),
        (
            "size_text",
            first(
                form::select::Autocomplete::new()
                    .with_name("size")
                    .with_open_on_focus(true),
            ),
        ),
    ];
    for (name, form) in forms {
        let html = render(form).await;

        assert_eq!(focused(&html), [name], "{html}");
    }
}

// The other fields know nothing of the focus of the form: it goes to the next text field.
#[pagetop::test]
async fn fields_that_are_not_written_pass_the_focus_to_the_next() {
    let forms = [
        first(form::select::Field::new().with_name("choice")),
        first(form::Checkbox::check().with_name("agree")),
        first(form::check::Field::new().with_name("options")),
        first(form::radio::Field::new().with_name("option")),
        first(form::Range::new().with_name("level")),
        first(form::File::new().with_name("upload")),
    ];
    for form in forms {
        let html = render(form).await;

        assert_eq!(focused(&html), ["next"], "{html}");
    }
}

#[pagetop::test]
async fn disabled_and_readonly_fields_pass_the_focus_to_the_next() {
    // Every kind of field that takes the focus, first disabled and then read-only.
    let html = render(
        Form::new()
            .with_autofocus(true)
            .with_child(text("input_disabled").with_disabled(true))
            .with_child(text("input_readonly").with_readonly(true))
            .with_child(
                form::Textarea::new()
                    .with_name("textarea_disabled")
                    .with_disabled(true),
            )
            .with_child(
                form::Textarea::new()
                    .with_name("textarea_readonly")
                    .with_readonly(true),
            )
            .with_child(
                form::date::Field::date()
                    .with_name("date_disabled")
                    .with_disabled(true),
            )
            .with_child(
                form::date::Field::date()
                    .with_name("date_readonly")
                    .with_readonly(true),
            )
            .with_child(
                form::Number::new()
                    .with_name("number_disabled")
                    .with_disabled(true),
            )
            .with_child(
                form::Number::new()
                    .with_name("number_readonly")
                    .with_readonly(true),
            )
            .with_child(
                form::select::Autocomplete::new()
                    .with_name("autocomplete_disabled")
                    .with_disabled(true),
            )
            .with_child(
                form::select::Autocomplete::new()
                    .with_name("autocomplete_readonly")
                    .with_readonly(true),
            )
            .with_child(
                form::select::Field::new()
                    .with_name("off")
                    .with_disabled(true),
            )
            .with_child(text("usable")),
    )
    .await;

    assert_eq!(focused(&html), ["usable"], "{html}");
}

#[pagetop::test]
async fn a_field_with_its_own_autofocus_keeps_it() {
    let html = render(
        Form::new()
            .with_child(text("first"))
            .with_child(text("own").with_autofocus(true)),
    )
    .await;
    assert_eq!(focused(&html), ["own"], "{html}");

    // Both keep it when the form also asks for it; the browser attends the first one.
    let html = render(
        Form::new()
            .with_autofocus(true)
            .with_child(text("first"))
            .with_child(text("own").with_autofocus(true)),
    )
    .await;
    assert_eq!(focused(&html), ["first", "own"], "{html}");
}

// A field of its own, written with the keyboard, as another crate would write it.
#[derive(AutoDefault, Clone, Getters)]
struct CodeField {
    disabled: bool,
    autofocus: bool,
}

#[async_trait]
impl Component for CodeField {
    fn new() -> Self {
        Self::default()
    }

    fn setup(&mut self, cx: &mut Context) {
        if !self.disabled && cx.take_form_autofocus() {
            self.autofocus = true;
        }
    }

    async fn prepare(&self, _cx: &mut Context) -> Result<Markup, ComponentError> {
        Ok(html! {
            input type="text" name="code" disabled[*self.disabled()] autofocus[*self.autofocus()];
        })
    }
}

#[pagetop::test]
async fn a_field_of_its_own_takes_the_focus_of_the_form_as_the_core_ones() {
    let html = render(
        Form::new()
            .with_autofocus(true)
            .with_child(form::select::Field::new().with_name("choice"))
            .with_child(CodeField::new())
            .with_child(text("next")),
    )
    .await;
    assert_eq!(focused(&html), ["code"], "{html}");

    let disabled = CodeField {
        disabled: true,
        ..CodeField::default()
    };
    let html = render(
        Form::new()
            .with_autofocus(true)
            .with_child(disabled)
            .with_child(text("next")),
    )
    .await;
    assert_eq!(focused(&html), ["next"], "{html}");

    // Outside a form there is no focus to take.
    let mut field = CodeField::new();
    let html = field.render(&mut Context::default()).await.into_string();
    assert!(focused(&html).is_empty(), "{html}");
}

// A form of its own offers the focus to its fields and withdraws it afterwards, as `Form` does.
#[pagetop::test]
async fn a_form_of_its_own_offers_the_focus_as_the_core_one() {
    let mut cx = Context::default();

    cx.set_form_autofocus(true);
    let mut html = form::select::Field::new()
        .with_name("choice")
        .render(&mut cx)
        .await
        .into_string();
    html.push_str(&text("first").render(&mut cx).await.into_string());
    html.push_str(&text("second").render(&mut cx).await.into_string());
    cx.set_form_autofocus(false);
    assert_eq!(focused(&html), ["first"], "{html}");

    // Once withdrawn, a field rendered afterwards does not take it.
    cx.set_form_autofocus(true);
    cx.set_form_autofocus(false);
    let html = text("after").render(&mut cx).await.into_string();
    assert!(focused(&html).is_empty(), "{html}");
}

#[pagetop::test]
async fn the_focus_of_a_form_does_not_reach_fields_outside_it() {
    let mut cx = Context::default();

    // A form without usable fields leaves its focus unused.
    let mut form = Form::new()
        .with_autofocus(true)
        .with_child(text("disabled").with_disabled(true))
        .with_child(Button::submit(Lc::n("Send")));
    let html = form.render(&mut cx).await.into_string();
    assert!(focused(&html).is_empty(), "{html}");

    let html = text("outside").render(&mut cx).await.into_string();
    assert!(focused(&html).is_empty(), "{html}");

    let mut form = Form::new().with_child(text("next_form"));
    let html = form.render(&mut cx).await.into_string();
    assert!(focused(&html).is_empty(), "{html}");
}

// Each form settles its own focus: every form on the same page that asks for it gives it to its
// first text field.
#[pagetop::test]
async fn every_form_that_asks_for_the_focus_gives_it_to_its_own_first_field() {
    let mut cx = Context::default();

    let mut search = Form::new()
        .with_autofocus(true)
        .with_child(text("query"))
        .with_child(text("filter"));
    let html = search.render(&mut cx).await.into_string();
    assert_eq!(focused(&html), ["query"], "{html}");

    let mut choice = Form::new()
        .with_autofocus(true)
        .with_child(form::select::Field::new().with_name("choice"))
        .with_child(text("after_choice"));
    let html = choice.render(&mut cx).await.into_string();
    assert_eq!(focused(&html), ["after_choice"], "{html}");

    let mut new = Form::new()
        .with_autofocus(true)
        .with_child(text("title"))
        .with_child(text("body"));
    let html = new.render(&mut cx).await.into_string();
    assert_eq!(focused(&html), ["title"], "{html}");
}
