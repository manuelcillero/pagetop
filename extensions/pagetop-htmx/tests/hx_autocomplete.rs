use pagetop::prelude::*;
use pagetop_htmx::prelude::*;

fn city() -> form::select::Autocomplete {
    form::select::Autocomplete::new()
        .with_name("city")
        .with_label(Lc::n("City"))
}

async fn render(mut field: form::select::Autocomplete) -> String {
    field.render(&mut Context::default()).await.into_string()
}

fn header<'a>(response: &'a web::Response, name: &str) -> Option<&'a str> {
    response.headers().get(name)?.to_str().ok()
}

// **< search() >***********************************************************************************

// The field asks for its options when its script says so, with its own text, and the answer
// replaces its list; the field stops filtering what arrives.
#[pagetop::test]
async fn the_field_asks_the_route_for_its_options() {
    let html = render(hx_autocomplete::search(city(), "/cities?for=form")).await;

    assert!(html.contains(r#"hx-get="/cities?for=form""#), "{html}");
    assert!(
        html.contains(r#"hx-trigger="autocomplete:search""#),
        "{html}"
    );
    assert!(
        html.contains(r#"hx-include="find input:not([type=hidden])""#),
        "{html}"
    );
    assert!(
        html.contains(r#"hx-vals="{&quot;hx_autocomplete&quot;:&quot;city&quot;}""#),
        "{html}"
    );
    assert!(html.contains(r#"hx-target="find datalist""#), "{html}");
    assert!(html.contains(r#"hx-swap="outerHTML""#), "{html}");
    assert!(html.contains("data-external-search"), "{html}");
    // Inside a list filter, a search must not apply it, change the address nor dim the list.
    assert!(html.contains(r#"hx-sync="this:replace""#), "{html}");
    assert!(html.contains(r#"hx-push-url="false""#), "{html}");
    assert!(html.contains(r#"hx-indicator="this""#), "{html}");
    // The button of `with_create()` is inside the field and must not search.
    assert!(
        html.contains(
            r#"hx-disinherit="hx-include hx-target hx-swap hx-sync hx-push-url hx-indicator""#
        ),
        "{html}"
    );
}

// What the search sends can be widened afterwards, as the country of the cities to look for.
#[pagetop::test]
async fn what_is_sent_can_be_widened() {
    let field = hx_autocomplete::search(city(), "/cities")
        .with_prop(PropsOp::set(hx::INCLUDE, "closest fieldset"));
    let html = render(field).await;

    assert!(html.contains(r#"hx-include="closest fieldset""#), "{html}");
}

// Without a name there is no text to send, so it would search for nothing.
#[pagetop::test]
#[should_panic(expected = "autocomplete search on a field without a name")]
async fn a_field_without_a_name_cannot_search() {
    hx_autocomplete::search(form::select::Autocomplete::new(), "/cities");
}

// **< Search >*************************************************************************************

async fn found(web::Query(search): web::Query<hx_autocomplete::Search>) -> String {
    format!(
        "{:?} {:?} {:?}",
        search.name(),
        search.text(),
        search.param("country"),
    )
}

struct Cities;

#[async_trait]
impl Extension for Cities {
    fn configure_router(&self, routes: Routes) -> Routes {
        routes.public_route("/cities", web::get(found))
    }
}

async fn ask(uri: &str) -> String {
    let app = web::test::init_router(Application::prepare(&Cities).await.test());
    let request = web::test::TestRequest::get().uri(uri).to_request();
    web::test::read_body_text(web::test::send_request(&app, request).await).await
}

// The request carries the name of the field, its text and the other included fields.
#[pagetop::test]
async fn the_request_tells_the_field_and_its_text() {
    assert_eq!(
        ask("/cities?hx_autocomplete=city&city_text=%C3%81vi&country=es").await,
        r#"Some("city") "Ávi" Some("es")"#
    );
    // Without the name (not a search of a field), there is no text.
    assert_eq!(ask("/cities?city_text=Al").await, r#"None "" None"#);
}

// **< options() >**********************************************************************************

#[pagetop::test]
async fn the_answer_is_the_list_that_replaces_the_one_of_the_field() {
    let items = [
        form::select::Item::new("1", Lc::n("Almería")),
        form::select::Item::new("2", Lc::n("Alicante")),
    ];
    let response = hx_autocomplete::options(&items, &Context::default()).into_response();
    let body = web::test::read_body_text(response).await;

    assert_eq!(
        body,
        concat!(
            r#"<datalist><option value="Almería" data-value="1"></option>"#,
            r#"<option value="Alicante" data-value="2"></option></datalist>"#,
        )
    );
}

// **< created() >**********************************************************************************

// The answer of a saved creation puts the new value in the field (identified by the id of its text
// field) and closes the dialog, changing nothing else of the page. A header only takes ASCII, so
// the text goes escaped.
#[pagetop::test]
async fn a_saved_creation_sets_the_field_and_closes_the_dialog() {
    let response = hx_autocomplete::created("city", "42", "Ávila").into_response();

    assert_eq!(
        header(&response, "hx-trigger"),
        Some(concat!(
            r#"{"autocomplete:select":{"input":"edit-city-input","#,
            r#""text":"\u00c1vila","value":"42"},"dialog:close":null}"#,
        ))
    );
    assert_eq!(header(&response, "hx-reswap"), Some("none"));
    assert_eq!(web::test::read_body_text(response).await, "");
}
