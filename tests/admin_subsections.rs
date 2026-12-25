use pagetop::prelude::*;

// Sections inside other sections of the administration panel. The registry is built once per
// process, at startup: every declaration of this test is in a single extension and the cases are
// different tests on top of it.
//
// - "places", a subsection of the built-in "config", which also has a page of its own.
// - "hidden", a subsection of "config" whose only page nobody can access.
// - "stock", a subsection of "shop", which nobody declares: it is created empty.
// - "deep", a subsection of "places", which is a subsection too: it stays as a section.

struct PlacesPermission;

impl Permission for PlacesPermission {
    fn key(&self) -> CowStr {
        "places:use".into()
    }
}

// Not granted by `grant_places()`.
struct HiddenPermission;

impl Permission for HiddenPermission {
    fn key(&self) -> CowStr {
        "places:hidden".into()
    }
}

// Grants `places:use` to every request, as an authentication extension would.
fn grant_places(_: &HttpRequest, perm: PermissionRef, granted: &mut bool) {
    if perm.key() == "places:use" {
        *granted = true;
    }
}

fn declare_sections(bag: &mut AdminSectionBag) {
    bag.add(
        AdminSection::new("places", Lc::n("Places"))
            .with_parent("config")
            .with_weight(10)
            .with_icon(Icon::with(icon::Core::Home)),
    );
    bag.add(
        AdminSection::new("hidden", Lc::n("Hidden"))
            .with_parent("config")
            .with_weight(5),
    );
    bag.add(
        AdminSection::new("stock", Lc::n("Stock"))
            .with_parent("shop")
            .with_weight(45),
    );
    bag.add(AdminSection::new("deep", Lc::n("Deep")).with_parent("places"));
}

fn declare_pages(bag: &mut AdminPageBag) {
    let pages = [
        ("config/export", "config", "Export"),
        ("places/cities", "places", "Cities"),
        ("places/streets", "places", "Streets"),
        ("stock/items", "stock", "Items"),
        ("deep/down", "deep", "Down"),
    ];
    for (weight, (path, section, title)) in pages.into_iter().enumerate() {
        bag.add(
            AdminPage::new(path, section, Lc::n(title), &PlacesPermission)
                .with_weight(weight as Weight),
        );
    }
    bag.add(AdminPage::new(
        "hidden/secret",
        "hidden",
        Lc::n("Secret"),
        &HiddenPermission,
    ));
}

struct Ext;

#[async_trait]
impl Extension for Ext {
    fn actions(&self) -> Vec<ActionBox> {
        actions![
            action::auth::CheckPermission::new(grant_places),
            action::admin::DeclareAdminSections::new(declare_sections),
            action::admin::DeclareAdminPages::new(declare_pages),
        ]
    }

    fn configure_router(&self, routes: Routes) -> Routes {
        routes
            .admin_route("config/export", web::get(admin_page))
            .admin_route("places/cities", web::get(admin_page))
            .admin_route("places/streets", web::get(admin_page))
            .admin_route("stock/items", web::get(admin_page))
            .admin_route("deep/down", web::get(admin_page))
            .admin_route("hidden/secret", web::get(admin_page))
    }
}

// The page of the panel with the menu of the panel in the header.
async fn admin_page(request: HttpRequest) -> Result<Markup, ErrorPage> {
    Page::admin(request)
        .with_child_in(
            &CoreRegions::Header,
            Navbar::simple().with_item(navbar::Item::nav(Nav::admin())),
        )
        .render()
        .await
}

async fn get(uri: &str) -> (u16, String) {
    let app = Application::prepare(&Ext).await.test();
    let request = web::test::TestRequest::get().uri(uri).to_request();
    let response = web::test::send_request(&app, request).await;
    let status = response.status().as_u16();
    (status, web::test::read_body_text(response).await)
}

// Position of `text` in `html`, which must have it.
fn at(html: &str, text: &str) -> usize {
    html.find(text)
        .unwrap_or_else(|| panic!("{text} not found in: {html}"))
}

// Whether `texts` are all in `html`, in that order.
fn in_order(html: &str, texts: &[&str]) -> bool {
    let positions: Vec<_> = texts.iter().map(|text| at(html, text)).collect();
    positions.windows(2).all(|pair| pair[0] < pair[1])
}

fn card_title(path: &str) -> String {
    format!(r#"<h2 class="admin-dashboard-section-title"><a href="/admin/{path}">"#)
}

#[pagetop::test]
async fn a_subsection_knows_its_section_and_a_missing_one_is_created_empty() {
    let _ = Application::prepare(&Ext).await;
    let registry = AdminRegistry::global();
    let subsections: Vec<_> = registry.subsections("config").map(|s| s.key()).collect();
    assert_eq!(subsections, ["hidden", "places"]);

    // Created with its key as title, where its subsection would have gone.
    let shop = registry.section("shop").expect("created");
    assert_eq!(
        shop.title().markup(&Context::default()).into_string(),
        "shop"
    );
    assert_eq!(shop.weight(), 45);
    assert_eq!(shop.parent(), None);
    assert!(registry.pages_for_section("shop").is_empty());
    assert_eq!(registry.section("stock").unwrap().parent(), Some("shop"));

    // Only one level.
    assert_eq!(registry.section("deep").unwrap().parent(), None);
}

#[pagetop::test]
async fn the_dashboard_shows_the_subsections_inside_their_section() {
    let (status, html) = get("/admin").await;
    assert_eq!(status, 200, "{html}");
    // The own page of the section, then the subsection with its linked title and its pages.
    assert!(
        in_order(
            &html,
            &[
                &card_title("config"),
                r#"href="/admin/config/export""#,
                r#"<h3 class="admin-dashboard-subsection-title"><a href="/admin/places">"#,
                "<span>Places</span>",
                r#"href="/admin/places/cities""#,
                r#"href="/admin/places/streets""#,
            ]
        ),
        "{html}"
    );
    // Without a card of its own, nor the subsection without accessible pages.
    assert!(!html.contains(&card_title("places")), "{html}");
    assert!(!html.contains("Hidden"), "{html}");
    // The section created empty has its card, with only its subsection.
    assert!(
        in_order(
            &html,
            &[
                &card_title("shop"),
                r#"<a href="/admin/stock">"#,
                r#"href="/admin/stock/items""#
            ]
        ),
        "{html}"
    );
    // The subsection of a subsection has its own card.
    assert!(html.contains(&card_title("deep")), "{html}");
}

#[pagetop::test]
async fn the_page_of_a_section_shows_its_subsections_after_its_pages() {
    let (status, html) = get("/admin/config").await;
    assert_eq!(status, 200, "{html}");
    assert!(
        in_order(
            &html,
            &[
                r#"href="/admin/config/export""#,
                r#"<h2 class="admin-dashboard-subsection-title"><a href="/admin/places">"#,
                r#"href="/admin/places/cities""#,
            ]
        ),
        "{html}"
    );
    assert!(!html.contains("Hidden"), "{html}");

    // The section created empty also has its page, mounted for its subsection.
    let (status, html) = get("/admin/shop").await;
    assert_eq!(status, 200, "{html}");
    assert!(html.contains(r#"href="/admin/stock/items""#), "{html}");

    // A subsection keeps its own page, below its section in the breadcrumbs.
    let (status, html) = get("/admin/places").await;
    assert_eq!(status, 200, "{html}");
    assert!(
        in_order(
            &html,
            &[
                r#"<a href="/admin/config">Configuration</a>"#,
                r#"aria-current="page">Places</li>"#,
                r#"href="/admin/places/cities""#,
            ]
        ),
        "{html}"
    );
    assert!(!html.contains("admin-dashboard-subsection-title"), "{html}");
}

#[pagetop::test]
async fn the_breadcrumbs_of_a_page_go_through_both_sections() {
    let (status, html) = get("/admin/places/cities").await;
    assert_eq!(status, 200, "{html}");
    let breadcrumbs = &html[at(&html, r#"<ol class="breadcrumb">"#)..];
    let breadcrumbs = &breadcrumbs[..at(breadcrumbs, "</ol>")];
    assert!(
        in_order(
            breadcrumbs,
            &[
                r#"<a href="/admin">Administration</a>"#,
                r#"<a href="/admin/config">Configuration</a>"#,
                r#"<a href="/admin/places">Places</a>"#,
                r#"aria-current="page">Cities</li>"#,
            ]
        ),
        "{breadcrumbs}"
    );
}

#[pagetop::test]
async fn the_menu_of_a_section_has_its_subsections_under_a_header() {
    let (status, html) = get("/admin/config/export").await;
    assert_eq!(status, 200, "{html}");
    let header = &html[at(&html, r#"id="header""#)..at(&html, "admin-content")];
    assert!(
        in_order(
            header,
            &[
                r#"href="/admin/config/export""#,
                r#"<hr class="dropdown-divider">"#,
                r#"<h6 class="dropdown-header">Places</h6>"#,
                r#"href="/admin/places/cities""#,
                r#"href="/admin/places/streets""#,
            ]
        ),
        "{header}"
    );
    // No menu of its own for a subsection, nor for one without accessible pages.
    assert_eq!(header.matches("Places").count(), 1, "{header}");
    assert!(!header.contains("Hidden"), "{header}");
    // The section created empty only has its subsection, without a divider before it.
    let shop = &header[at(header, ">shop<")..];
    let shop = &shop[..at(shop, r#"href="/admin/stock/items""#)];
    assert!(
        shop.contains(r#"<h6 class="dropdown-header">Stock</h6>"#) && !shop.contains("divider"),
        "{shop}"
    );
}
