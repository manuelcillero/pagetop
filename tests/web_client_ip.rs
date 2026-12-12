use pagetop::prelude::*;

use std::net::{IpAddr, SocketAddr};

// Without `server.client_ip_header`, `HttpRequest::client_ip()` gives the address of the
// connection.

fn ip(value: &str) -> Option<IpAddr> {
    Some(value.parse().unwrap())
}

#[pagetop::test]
async fn without_a_header_the_connection_address_is_used() {
    let request = web::test::TestRequest::get()
        .with_extension(web::ConnectInfo(SocketAddr::from((
            [198, 51, 100, 2],
            4711,
        ))))
        .to_http_request();
    assert_eq!(request.client_ip(), ip("198.51.100.2"));
    assert_eq!(
        web::test::TestRequest::get().to_http_request().client_ip(),
        None
    );
}

#[pagetop::test]
async fn ipv4_addresses_seen_through_ipv6_are_returned_as_ipv4() {
    // A dual-stack socket ("::") sees IPv4 clients as IPv4-mapped IPv6 addresses.
    let mapped: SocketAddr = "[::ffff:198.51.100.2]:4711".parse().unwrap();
    let request = web::test::TestRequest::get()
        .with_extension(web::ConnectInfo(mapped))
        .to_http_request();
    assert_eq!(request.client_ip(), ip("198.51.100.2"));
    let request = web::test::TestRequest::get()
        .with_extension(web::ConnectInfo(SocketAddr::from((
            [0x2001, 0xdb8, 0, 0, 0, 0, 0, 1],
            80,
        ))))
        .to_http_request();
    assert_eq!(request.client_ip(), ip("2001:db8::1"));
}
