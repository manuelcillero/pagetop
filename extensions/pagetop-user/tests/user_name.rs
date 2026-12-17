// Verifies how `UserName` renders: a link to the profile for the user themselves, and plain text
// when the profile cannot be seen. With permissions it needs the database: `session_data.rs` covers
// them.

use pagetop_user::prelude::*;

use pagetop::prelude::*;

#[pagetop::test]
async fn without_a_request_the_name_is_plain_text() {
    let mut cx = Context::default();
    let html = UserName::of(42, "Ana", account::Status::Active)
        .render(&mut cx)
        .await
        .into_string();

    assert_eq!(html, r#"<span class="user-name">Ana</span>"#);
}

#[pagetop::test]
async fn the_name_is_escaped() {
    let mut cx = Context::default();
    let html = UserName::of(42, "<b>Ana</b>", account::Status::Active)
        .render(&mut cx)
        .await
        .into_string();

    assert!(html.contains("&lt;b&gt;Ana&lt;/b&gt;"));
    assert!(!html.contains("<b>"));
}

#[pagetop::test]
async fn props_are_applied() {
    let mut cx = Context::default();
    let html = UserName::of(42, "Ana", account::Status::Active)
        .with_prop(PropsOp::add_classes("author"))
        .render(&mut cx)
        .await
        .into_string();

    assert!(html.contains(r#"class="user-name author""#));
}

#[pagetop::test]
async fn only_their_own_name_links_to_the_profile_without_the_permission() {
    let request = web::test::TestRequest::get()
        .uri("/")
        .with_extension(CurrentUser::authenticated(42, "Ana"))
        .to_http_request();
    let mut cx = Context::new(request);

    let own = UserName::of(42, "Ana", account::Status::Active)
        .render(&mut cx)
        .await
        .into_string();
    assert!(own.starts_with("<a "), "{own}");
    assert!(own.contains("/user/42"), "{own}");
    let other = UserName::of(7, "Bea", account::Status::Active)
        .render(&mut cx)
        .await
        .into_string();
    assert_eq!(other, r#"<span class="user-name">Bea</span>"#);

    // The profile of an account that is not active is only for whoever administers accounts, even
    // their own.
    let blocked = UserName::of(42, "Ana", account::Status::Blocked)
        .render(&mut cx)
        .await
        .into_string();
    assert_eq!(blocked, r#"<span class="user-name">Ana</span>"#);
}
