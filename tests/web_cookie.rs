use pagetop::prelude::*;

// The test settings name the app "Testing" and turn `secure_cookies` on.
#[pagetop::test]
async fn cookie_names_take_the_app_prefix_and_host_with_secure_cookies() {
    assert_eq!(web::cookie_name("session"), "__Host-testing_session");
    assert_eq!(web::cookie_name("last_seen"), "__Host-testing_last_seen");
}

#[cfg(debug_assertions)]
#[pagetop::test]
#[should_panic(expected = "invalid suffix")]
async fn cookie_name_suffixes_are_checked() {
    let _ = web::cookie_name("Session");
}

#[cfg(debug_assertions)]
#[pagetop::test]
#[should_panic(expected = "needs the path")]
async fn host_cookies_need_the_root_path() {
    let _ = web::cookie_header("__Host-testing_x", "1", "/items", None);
}
