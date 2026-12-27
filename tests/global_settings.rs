use pagetop::prelude::*;

use global::{AppSettings, LogRolling, LogSettings, ServerSettings};

#[pagetop::test]
async fn enum_values_are_case_insensitive() {
    let log = config::load_from_str::<LogSettings>("[log]\nrolling = \"daily\"\n").unwrap();
    assert_eq!(log.rolling, LogRolling::Daily);
}

#[pagetop::test]
async fn invalid_enum_values_are_rejected() {
    let error = config::load_from_str::<LogSettings>("[log]\nrolling = \"Daly\"\n")
        .expect_err("invalid value accepted")
        .to_string();
    assert!(error.contains("Daly"));
    assert!(error.contains("Daily"));
}

#[pagetop::test]
async fn client_ip_header_must_be_a_valid_header_name() {
    let load = |value: &str| {
        let toml = format!("[server]\nclient_ip_header = \"{value}\"\n");
        config::load_from_str::<ServerSettings>(&toml)
    };
    assert_eq!(load(" X-Real-IP ").unwrap().client_ip_header, "X-Real-IP");
    assert_eq!(load("").unwrap().client_ip_header, "");
    let error = load("X Real IP").expect_err("invalid name accepted");
    assert!(error.to_string().contains("X Real IP"), "{error}");
    // Its values are not plain addresses, so it would never give one.
    assert!(load("Forwarded").is_err());
}

#[pagetop::test]
async fn cookie_prefix_must_be_lowercase_words_joined_by_underscores() {
    let load = |value: &str| {
        let toml = format!("[server]\ncookie_prefix = \"{value}\"\n");
        config::load_from_str::<ServerSettings>(&toml)
    };
    assert_eq!(load(" inventory ").unwrap().cookie_prefix, "inventory");
    assert_eq!(load("site_2").unwrap().cookie_prefix, "site_2");
    // Empty, it is derived from the app name.
    assert_eq!(load("").unwrap().cookie_prefix, "");
    let longest = "a".repeat(32);
    assert_eq!(load(&longest).unwrap().cookie_prefix, longest);
    for invalid in [
        "Inventory",
        "_inventory",
        "inventory_",
        "site__2",
        "site-2",
        "my site",
        "gestión",
        "__Host-inventory",
        &"a".repeat(33),
    ] {
        let error = load(invalid).expect_err(invalid);
        assert!(
            error.to_string().contains("invalid cookie prefix"),
            "{error}"
        );
    }
}

#[pagetop::test]
async fn admin_path_must_be_an_absolute_path_without_a_trailing_slash() {
    let load = |value: &str| {
        let toml = format!("[app]\nadmin_path = \"{value}\"\n");
        config::load_from_str::<AppSettings>(&toml)
    };
    assert_eq!(load(" /manage ").unwrap().admin_path, "/manage");
    assert_eq!(load("/site/admin-2").unwrap().admin_path, "/site/admin-2");
    for invalid in [
        "",
        "/",
        "admin",
        "/admin/",
        "/site//admin",
        "/.",
        "/site/../admin",
        "/{admin}",
        "/ad min",
    ] {
        let error = load(invalid).expect_err(invalid);
        assert!(error.to_string().contains("invalid admin path"), "{error}");
    }
}

#[pagetop::test]
async fn trusted_origins_are_normalized_and_validated() {
    let load = |value: &str| {
        let toml = format!("[server]\ntrusted_origins = [\"{value}\"]\n");
        config::load_from_str::<ServerSettings>(&toml)
    };
    let origins = |value| load(value).unwrap().trusted_origins;
    // Browsers send the Origin header in lowercase and without a trailing slash.
    assert_eq!(
        origins(" HTTPS://App.Example.com/ "),
        ["https://app.example.com"]
    );
    assert_eq!(origins("http://localhost:3000"), ["http://localhost:3000"]);
    // Nor with the default port of the scheme, which they leave out.
    assert_eq!(
        origins("https://app.example.com:443"),
        ["https://app.example.com"]
    );
    assert_eq!(origins("http://[::1]:80"), ["http://[::1]"]);
    assert_eq!(
        origins("http://app.example.com:443"),
        ["http://app.example.com:443"]
    );
    // None of these could ever match an Origin header.
    for invalid in [
        "app.example.com",
        "ftp://app.example.com",
        "https://app.example.com/path",
        "https://app.example.com?x=1",
        "https://user@app.example.com",
        "https://app.example.com#top",
        "",
    ] {
        let error = load(invalid).expect_err(invalid);
        assert!(error.to_string().contains("invalid origin"), "{error}");
    }
}

#[pagetop::test]
async fn listen_url_takes_the_scheme_the_server_serves() {
    let mut server = ServerSettings::default();
    assert_eq!(server.listen_url(), "http://localhost:8080");
    // With HTTPS served by the application itself, an `http://` link would not open.
    server.tls.mode = global::TlsMode::SelfSigned;
    assert_eq!(server.listen_url(), "https://localhost:8080");
}

#[pagetop::test]
async fn listen_url_gives_an_address_the_browser_opens() {
    let url = |address: &str| {
        ServerSettings {
            bind_address: address.to_owned(),
            ..Default::default()
        }
        .listen_url()
    };
    // Listening on every interface, as in a container: not a valid or reliable link.
    assert_eq!(url("0.0.0.0"), "http://localhost:8080");
    assert_eq!(url("::"), "http://localhost:8080");
    assert_eq!(url("[::]"), "http://localhost:8080");
    // An IPv6 address goes in brackets; any other address or name, as it is.
    assert_eq!(url("::1"), "http://[::1]:8080");
    assert_eq!(url("192.168.1.20"), "http://192.168.1.20:8080");
    assert_eq!(url("app.intranet"), "http://app.intranet:8080");
}
