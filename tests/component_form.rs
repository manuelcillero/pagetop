use pagetop::prelude::*;

// Returns the opening tag of the rendered form, where its own attributes are.
async fn form_tag(form: &mut Form) -> String {
    let html = form.render(&mut Context::default()).await.into_string();
    let end = html.find('>').expect("the form has an opening tag");
    html[..=end].to_string()
}

#[pagetop::test]
async fn form_novalidate_is_absent_by_default() {
    let tag = form_tag(&mut Form::new().with_action("/send")).await;

    assert!(!tag.contains("novalidate"), "{tag}");
}

#[pagetop::test]
async fn form_novalidate_is_rendered_when_set() {
    let tag = form_tag(&mut Form::new().with_action("/send").with_novalidate(true)).await;

    assert!(tag.starts_with("<form "), "{tag}");
    assert!(tag.contains(" novalidate"), "{tag}");
}

#[pagetop::test]
async fn form_novalidate_can_be_turned_off() {
    let tag = form_tag(
        &mut Form::new()
            .with_action("/send")
            .with_novalidate(true)
            .with_novalidate(false),
    )
    .await;

    assert!(!tag.contains("novalidate"), "{tag}");
}
