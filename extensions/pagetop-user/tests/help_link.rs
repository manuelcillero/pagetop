// Verifies which addresses a `HelpLink` accepts: `http` or `https`, in upper or lower case, with
// something after the scheme and without spaces.

use pagetop_user::provider::HelpLink;

use pagetop::prelude::*;

#[pagetop::test]
async fn help_links_only_accept_http_urls() {
    assert!(HelpLink::new("https://help.example/pwd", Lc::none()).is_some());
    assert!(HelpLink::new("HTTP://help.example", Lc::none()).is_some());
    assert!(HelpLink::new("javascript:alert(1)", Lc::none()).is_none());
    assert!(HelpLink::new("https://", Lc::none()).is_none());
    assert!(HelpLink::new("http://", Lc::none()).is_none());
    assert!(HelpLink::new("http://a", Lc::none()).is_some());
    assert!(HelpLink::new("https://a b", Lc::none()).is_none());
    assert!(HelpLink::new("//help.example", Lc::none()).is_none());
}
