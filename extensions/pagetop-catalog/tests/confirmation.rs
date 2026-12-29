// A catalog whose changes must be confirmed (`with_confirmation()`), against an in-memory SQLite
// database (`config/common.toml`).
//
// `rules` is the catalog with a confirmation, which asks for a reason; `families`, the one its
// records refer to, has none. The confirmation of the tests gives the changes to Ana (user 1) or,
// with `change.user`, to another person: `luis` (user 2) takes over the session in the response, as
// a signature does, and `eva` is not allowed. `change.meanwhile` is a statement to run while the
// change is being confirmed, as another person would do at that very moment.
//
// Every scenario shares the same database, so they run one after another in a single test.

use pagetop::prelude::*;
use pagetop_catalog::{
    Catalog, CatalogBag, DeclareCatalogs, DeclareDeactivationGuards, Field, FieldGroup, FieldValue,
    Guard, GuardBag, GuardResult,
};
use pagetop_seaorm::db::*;
use pagetop_seaorm::install_migrations;

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

// **< Test application >***************************************************************************

mod migration {
    pub mod m20260101_000001_create_families {
        use pagetop_catalog::schema::{CommonColumns, catalog_table};
        use pagetop_seaorm::migration::*;

        pub struct Migration;

        #[pagetop::async_trait]
        impl MigrationTrait for Migration {
            async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
                let columns = CommonColumns {
                    code_max_len: Some(8),
                    translations: false,
                };
                manager
                    .create_table(catalog_table(Families::Table, columns))
                    .await
            }
        }

        #[derive(DeriveIden)]
        enum Families {
            Table,
        }
    }

    pub mod m20260101_000002_create_rules {
        use pagetop_catalog::schema::{CommonColumns, catalog_table};
        use pagetop_seaorm::migration::*;

        pub struct Migration;

        #[pagetop::async_trait]
        impl MigrationTrait for Migration {
            async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
                let columns = CommonColumns {
                    code_max_len: Some(8),
                    translations: false,
                };
                manager
                    .create_table(
                        catalog_table(Rules::Table, columns)
                            .col(integer_null(Rules::MaxTemp))
                            .col(integer_null(Rules::FamilyId))
                            .col(integer_null(Rules::ParentId))
                            .col(string_len_null(Rules::Color, 7))
                            .foreign_key(
                                ForeignKey::create()
                                    .from(Rules::Table, Rules::ParentId)
                                    .to(Rules::Table, "id")
                                    .on_delete(ForeignKeyAction::Restrict),
                            )
                            .to_owned(),
                    )
                    .await
            }
        }

        #[derive(DeriveIden)]
        enum Rules {
            Table,
            MaxTemp,
            FamilyId,
            ParentId,
            Color,
        }
    }
}

// A group that only accepts colors and stores them in lower case.
struct Color;

#[async_trait]
impl FieldGroup for Color {
    fn fields(&self) -> Vec<Field> {
        vec![Field::text("color", Lc::n("Color"))]
    }

    fn control(&self, values: &[FieldValue], _previous: Option<&[FieldValue]>) -> Child {
        let value = values[0].as_text().unwrap_or_default().to_owned();
        Child::with(Html::with(
            move |_| html! { input name="color" value=(value); },
        ))
    }

    async fn check(
        &self,
        values: &mut [FieldValue],
        _previous: Option<&[FieldValue]>,
    ) -> Result<Vec<Lc>, DbErr> {
        match values[0].as_text() {
            Some(color) if !color.starts_with('#') => Ok(vec![Lc::n("That is not a color.")]),
            Some(color) => {
                values[0] = FieldValue::Text(Some(color.to_lowercase()));
                Ok(Vec::new())
            }
            None => Ok(Vec::new()),
        }
    }
}

// How many times a change got to be confirmed, and how many confirmed changes were dropped without
// their response (as when the session opened for another signer has to be closed).
static ASKED: AtomicUsize = AtomicUsize::new(0);
static ABANDONED: AtomicUsize = AtomicUsize::new(0);

struct Reason(String);

struct OtherSession {
    used: bool,
}

impl OtherSession {
    // Takes it whole: assigning `used` from the closure would only capture a copy of the field.
    fn open(mut self) {
        self.used = true;
    }
}

impl Drop for OtherSession {
    fn drop(&mut self) {
        if !self.used {
            ABANDONED.fetch_add(1, Ordering::Relaxed);
        }
    }
}

struct AskReason;

impl AskReason {
    // `data-control` says what the change is; `data-error`, why it was not confirmed.
    fn paint(
        change: &audit::PendingChange,
        values: &HashMap<String, String>,
        error: &'static str,
    ) -> Child {
        let control = format!("{} {}", change.action().as_str(), change.permission().key());
        let reason = values.get("change.reason").cloned().unwrap_or_default();
        Child::with(Html::with(move |_| {
            html! {
                div data-control=(control) data-error=(error) {
                    input name="change.reason" value=(reason);
                    button type="submit" { "Confirm" }
                }
            }
        }))
    }
}

#[async_trait]
impl audit::Confirmation for AskReason {
    fn control(&self, change: &audit::PendingChange, values: &HashMap<String, String>) -> Child {
        Self::paint(change, values, "")
    }

    async fn confirm(
        &self,
        _request: &HttpRequest,
        change: &audit::PendingChange,
        values: &HashMap<String, String>,
    ) -> Result<audit::Confirmed, Child> {
        ASKED.fetch_add(1, Ordering::Relaxed);
        if let Some(sql) = values.get("change.meanwhile") {
            execute(sql.clone()).await.unwrap();
        }
        let reason = values.get("change.reason").map_or("", |r| r.trim());
        if reason.is_empty() {
            return Err(Self::paint(change, values, "no-reason"));
        }
        let reason = Reason(reason.to_owned());
        match values.get("change.user").map(String::as_str) {
            Some("eva") => Err(Self::paint(change, values, "not-allowed")),
            Some("luis") => {
                let session = OtherSession { used: false };
                Ok(audit::Confirmed::new(2).with_data(reason).with_response(
                    move |_request, to| async move {
                        session.open();
                        let mut response = Redirect::see_other(to);
                        let luis = web::http::HeaderValue::from_static("luis");
                        response.headers_mut().insert("x-session", luis);
                        response
                    },
                ))
            }
            _ => Ok(audit::Confirmed::new(1).with_data(reason)),
        }
    }
}

fn declare_sections(bag: &mut AdminSectionBag) {
    bag.add(AdminSection::new("tests", Lc::n("Tests")));
}

fn declare_catalogs(bag: &mut CatalogBag) {
    bag.add(Catalog::new("families", "tests", Lc::n("Families")).with_code_max_len(8));
    bag.add(
        Catalog::new("rules", "tests", Lc::n("Rules"))
            .with_code_max_len(8)
            .with_unique(&["name"])
            .with_form_help(Lc::n("How to fill in a rule."))
            .with_field(Field::integer("max_temp", Lc::n("Maximum")).with_range(-100, 100))
            .with_field(Field::reference("family_id", Lc::n("Family"), "families"))
            .with_field(Field::reference("parent_id", Lc::n("Parent"), "rules"))
            .with_parent("parent_id")
            .with_group(Color)
            .with_confirmation(AskReason),
    );
}

// Changes recorded, as "<entity> <action> <code> <columns> by <user>: <reason>".
static CHANGES: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct MemoryAuditor;

#[async_trait]
impl audit::Auditor for MemoryAuditor {
    async fn audit(&self, _txn: &DatabaseTransaction, set: &audit::ChangeSet) -> Result<(), DbErr> {
        let reason = set
            .confirmation_data::<Reason>()
            .map_or("-", |reason| reason.0.as_str());
        // Nothing else travels with the changes under another type.
        assert!(set.confirmation_data::<String>().is_none());
        for change in set.changes() {
            let columns: Vec<&str> = change.fields().iter().map(|f| f.column()).collect();
            CHANGES.lock().unwrap().push(format!(
                "{} {} {} {} by {:?}: {reason}",
                change.entity(),
                change.action().as_str(),
                change.code().unwrap_or_default(),
                columns.join(","),
                set.user_id(),
            ));
        }
        Ok(())
    }
}

#[async_trait]
impl audit::HistorySource for MemoryAuditor {
    async fn history(&self, _entity: &str, _id: &str) -> Result<Vec<audit::HistoryEntry>, DbErr> {
        Ok(Vec::new())
    }
}

fn declare_auditors(bag: &mut audit::AuditorBag) {
    bag.add(&MemoryAuditor);
}

fn declare_history_sources(bag: &mut audit::HistorySourceBag) {
    bag.add(&MemoryAuditor);
}

// The rule that cannot be deactivated or deleted.
static LOCKED_ID: Mutex<i32> = Mutex::new(-1);

async fn locked_rule(id: i32) -> GuardResult {
    Ok((id == *LOCKED_ID.lock().unwrap()).then(|| Lc::n("The rule is locked.")))
}

fn declare_guards(bag: &mut GuardBag) {
    bag.add(Guard::new("rules", locked_rule));
}

fn check_permission(request: &HttpRequest, perm: PermissionRef, granted: &mut bool) {
    let viewer = request.headers().contains_key("x-viewer");
    *granted = !viewer || perm.key().contains(":view_");
}

struct TestApp;

#[async_trait]
impl Extension for TestApp {
    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![&pagetop_catalog::Catalogs]
    }

    fn actions(&self) -> Vec<ActionBox> {
        actions![
            action::admin::DeclareAdminSections::new(declare_sections),
            action::auth::CheckPermission::new(check_permission),
            DeclareCatalogs::new(declare_catalogs),
            audit::DeclareAuditors::new(declare_auditors),
            audit::DeclareHistorySources::new(declare_history_sources),
            DeclareDeactivationGuards::new(declare_guards),
        ]
    }

    async fn initialize(&self) -> Result<(), BoxError> {
        install_migrations!(
            m20260101_000001_create_families,
            m20260101_000002_create_rules,
        )?;
        Ok(())
    }
}

// **< Client >*************************************************************************************

type Status = web::http::StatusCode;

struct Reply {
    status: Status,
    headers: web::http::HeaderMap,
    body: String,
}

impl Reply {
    fn header(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    }

    // It leads to the list, with `message` for the next page.
    fn assert_back_to_list(&self, message: &str) {
        assert_eq!(self.status, Status::SEE_OTHER, "{}", self.body);
        assert!(
            self.header("location").ends_with(LIST),
            "{:?}",
            self.headers
        );
        let cookie = self.header("set-cookie");
        assert!(cookie.contains(&encode(message)), "{message}: {cookie}");
    }

    // The form is back, with the control of the confirmation in the state `error`.
    fn assert_control(&self, action: &str, error: &str) {
        assert_eq!(self.status, Status::OK, "{:?}", self.headers);
        let control =
            format!(r#"data-control="{action} catalog:manage_rules" data-error="{error}""#);
        assert!(self.body.contains(&control), "{control}: {}", self.body);
    }
}

const LIST: &str = "/admin/tests/rules";

struct Client {
    app: Router,
}

impl Client {
    async fn send(&self, request: web::test::TestRequest) -> Reply {
        let response = web::test::send_request(&self.app, request.to_request()).await;
        let status = response.status();
        let headers = response.headers().clone();
        let body = web::test::read_body_text(response).await;
        Reply {
            status,
            headers,
            body,
        }
    }

    async fn get(&self, uri: &str) -> Reply {
        self.send(web::test::TestRequest::get().uri(uri)).await
    }

    async fn post(&self, uri: &str, fields: &[(&str, &str)]) -> Reply {
        let request = web::test::TestRequest::post().uri(uri).form(form(fields));
        self.send(request).await
    }

    // Sends the CSV and the other fields of the form of the preview.
    async fn confirm_import(&self, csv: &str, fields: &[(&str, &str)]) -> Reply {
        let boundary = "----catalog-test-boundary";
        let mut body = String::new();
        for (name, value) in std::iter::once(&("csv", csv)).chain(fields) {
            body.push_str(&format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            ));
        }
        body.push_str(&format!("--{boundary}--\r\n"));
        self.send_multipart("import/confirm", boundary, body).await
    }

    async fn upload(&self, csv: &str) -> Reply {
        let boundary = "----catalog-test-boundary";
        let body = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; \
             filename=\"data.csv\"\r\nContent-Type: text/csv\r\n\r\n{csv}\r\n--{boundary}--\r\n"
        );
        self.send_multipart("import", boundary, body).await
    }

    async fn send_multipart(&self, page: &str, boundary: &str, body: impl Into<Vec<u8>>) -> Reply {
        let request = web::test::TestRequest::post()
            .uri(format!("{LIST}/{page}"))
            .header(
                "content-type",
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body);
        self.send(request).await
    }
}

fn form(fields: &[(&str, &str)]) -> String {
    let pairs: Vec<String> = fields
        .iter()
        .map(|(name, value)| format!("{name}={}", encode(value)))
        .collect();
    pairs.join("&")
}

fn encode(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn changes() -> Vec<String> {
    CHANGES.lock().unwrap().clone()
}

fn asked() -> usize {
    ASKED.load(Ordering::Relaxed)
}

fn abandoned() -> usize {
    ABANDONED.load(Ordering::Relaxed)
}

// The value of the hidden field `name` of a page.
fn hidden(page: &Reply, name: &str) -> String {
    page.body
        .split(&format!("name=\"{name}\" value=\""))
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_else(|| panic!("no {name} in {}", page.body))
        .to_owned()
}

// A single number of a query.
async fn scalar(sql: &str) -> i64 {
    let db = dbconn();
    db.query_one(sea_orm::Statement::from_string(
        db.get_database_backend(),
        sql,
    ))
    .await
    .expect("query")
    .expect("row")
    .try_get_by_index::<i64>(0)
    .expect("value")
}

async fn rule(code: &str) -> i64 {
    scalar(&format!("SELECT id FROM rules WHERE code = '{code}'")).await
}

async fn count(condition: &str) -> i64 {
    scalar(&format!("SELECT COUNT(*) FROM rules WHERE {condition}")).await
}

// **< Scenarios >**********************************************************************************

#[pagetop::test]
async fn a_catalog_with_a_confirmation() {
    let app = Application::prepare(&TestApp).await.test();
    let client = Client { app };

    the_control_takes_the_place_of_the_save_buttons(&client).await;
    a_creation_is_confirmed(&client).await;
    invalid_data_is_not_confirmed(&client).await;
    an_edit_is_confirmed(&client).await;
    another_person_confirms(&client).await;
    a_change_made_while_confirming_is_not_overwritten(&client).await;
    row_actions_are_confirmed_in_their_own_page(&client).await;
    a_direct_request_is_not_a_way_around(&client).await;
    an_import_is_confirmed_once(&client).await;
    the_import_confirmed_is_the_one_previewed(&client).await;
    other_catalogs_do_not_change(&client).await;
}

async fn the_control_takes_the_place_of_the_save_buttons(client: &Client) {
    let page = client.get(&format!("{LIST}/new")).await;
    page.assert_control("create", "");
    for button in [">Save<", "save_and_new"] {
        assert!(!page.body.contains(button), "{button} in {}", page.body);
    }
    // The way out stays.
    assert!(page.body.contains(">Cancel<"), "{}", page.body);

    let page = client.get("/admin/tests/families/new").await;
    assert!(!page.body.contains("data-control"), "{}", page.body);
    assert!(page.body.contains(">Save<"), "{}", page.body);
    assert!(page.body.contains("save_and_new"), "{}", page.body);
}

async fn a_creation_is_confirmed(client: &Client) {
    let new = format!("{LIST}/new");
    let fields = [("code", "COLD"), ("name", "Cold"), ("max_temp", "-25")];

    // The focus goes to the code, as in any other catalog.
    let page = client.get(&new).await;
    let code = page
        .body
        .split("<input")
        .find(|input| input.contains(r#" name="code""#))
        .and_then(|input| input.split('>').next())
        .unwrap_or_else(|| panic!("no code in {}", page.body));
    assert!(code.contains(" autofocus"), "{}", page.body);

    // Without a reason, the form comes back with what was written and the problem. The focus is
    // left to the control, which is what has to be filled in: the browser only attends the first
    // `autofocus` of the page.
    let reply = client.post(&new, &fields).await;
    reply.assert_control("create", "no-reason");
    assert!(reply.body.contains(r#"value="COLD""#), "{}", reply.body);
    assert!(reply.body.contains(r#"value="-25""#), "{}", reply.body);
    assert!(!reply.body.contains("autofocus"), "{}", reply.body);
    assert_eq!(count("1 = 1").await, 0);
    assert!(changes().is_empty());

    let mut confirmed = fields.to_vec();
    confirmed.push(("change.reason", "First"));
    confirmed.push(("color", "#AABBCC"));
    let reply = client.post(&new, &confirmed).await;
    reply.assert_back_to_list("The record has been created.");
    assert_eq!(
        changes(),
        ["rules create COLD code,name,weight,max_temp,color by Some(1): First"]
    );
    assert_eq!(count("code = 'COLD' AND updated_by = 1").await, 1);
}

// What can already be seen to be wrong comes back without confirming anything, so that nobody signs
// twice, and the control keeps what was written.
async fn invalid_data_is_not_confirmed(client: &Client) {
    let families = "/admin/tests/families";
    for (code, name) in [("OLD", "Old"), ("NEW", "New")] {
        client
            .post(
                &format!("{families}/new"),
                &[("code", code), ("name", name)],
            )
            .await;
    }
    let id = |code: &str| format!("SELECT id FROM families WHERE code = '{code}'");
    let (old, new) = (scalar(&id("OLD")).await, scalar(&id("NEW")).await);
    client
        .post(&format!("{families}/{old}/deactivate"), &[])
        .await;
    let (old, new) = (old.to_string(), new.to_string());
    let cold = rule("COLD").await;
    let edit = format!("{LIST}/{cold}/edit");
    let create = format!("{LIST}/new");
    let cold = cold.to_string();

    let before = (asked(), changes().len());
    // Page, fields and message.
    type Case<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a str);
    let cases: [Case; 8] = [
        (&create, &[("code", "X")], "Name is required."),
        (
            &create,
            &[("code", "COLD"), ("name", "Another")],
            "Another record already has the same Code.",
        ),
        (
            &create,
            &[("code", "X"), ("name", "Cold")],
            "Another record already has the same Name.",
        ),
        (
            &create,
            &[("code", "X"), ("name", "X"), ("family_id", &old)],
            "Family has a value that is not allowed.",
        ),
        (
            &create,
            &[("code", "X"), ("name", "X"), ("color", "red")],
            "That is not a color.",
        ),
        (
            &edit,
            &[("name", "Cold"), ("row_version", "1"), ("parent_id", &cold)],
            "Parent cannot be the record itself",
        ),
        (
            &edit,
            &[("name", "Cold"), ("row_version", "1"), ("max_temp", "101")],
            "Maximum is out of the allowed range.",
        ),
        // The group stores the color in lower case: written again as it was, nothing changes.
        (
            &edit,
            &[
                ("name", "Cold"),
                ("row_version", "1"),
                ("max_temp", "-25"),
                ("color", "#AABBCC"),
            ],
            "No value has changed: there is nothing to save.",
        ),
    ];
    for (uri, fields, message) in cases {
        let mut fields = fields.to_vec();
        fields.push(("change.reason", "Because"));
        let reply = client.post(uri, &fields).await;
        let action = if uri == edit { "update" } else { "create" };
        reply.assert_control(action, "");
        assert!(reply.body.contains(message), "{message}: {}", reply.body);
        assert!(reply.body.contains(r#"value="Because""#), "{}", reply.body);
    }
    assert_eq!((asked(), changes().len()), before);

    // An active reference is accepted.
    let reply = client
        .post(
            &create,
            &[
                ("code", "WARM"),
                ("name", "Warm"),
                ("family_id", &new),
                ("change.reason", "Second"),
            ],
        )
        .await;
    reply.assert_back_to_list("The record has been created.");
}

async fn an_edit_is_confirmed(client: &Client) {
    let edit = format!("{LIST}/{}/edit", rule("COLD").await);
    let page = client.get(&edit).await;
    page.assert_control("update", "");
    assert!(
        page.body.contains("How to fill in a rule."),
        "{}",
        page.body
    );
    assert!(page.body.contains(">History<"), "{}", page.body);
    assert!(page.body.contains(">Cancel<"), "{}", page.body);
    assert_eq!(hidden(&page, "row_version"), "1");

    let fields = [
        ("name", "Very cold"),
        ("max_temp", "-30"),
        ("color", "#aabbcc"),
        ("row_version", "1"),
    ];
    let reply = client.post(&edit, &fields).await;
    reply.assert_control("update", "no-reason");
    assert!(reply.body.contains("Very cold"), "{}", reply.body);
    assert_eq!(hidden(&reply, "row_version"), "1");
    assert_eq!(count("name = 'Cold'").await, 1);

    let mut confirmed = fields.to_vec();
    confirmed.push(("change.reason", "New rules"));
    let reply = client.post(&edit, &confirmed).await;
    reply.assert_back_to_list("The changes have been saved.");
    assert_eq!(
        changes().last().unwrap(),
        "rules update COLD name,max_temp by Some(1): New rules"
    );

    // From a page opened before the change, the current values are shown and nothing is confirmed.
    let before = (asked(), changes().len());
    confirmed[0].1 = "Stale";
    let reply = client.post(&edit, &confirmed).await;
    reply.assert_control("update", "");
    assert!(reply.body.contains("These are the current values"));
    assert!(reply.body.contains("Very cold") && !reply.body.contains("Stale"));
    assert_eq!(hidden(&reply, "row_version"), "2");
    assert!(
        reply.body.contains(r#"value="New rules""#),
        "{}",
        reply.body
    );
    assert_eq!((asked(), changes().len()), before);
}

// The change is of whoever confirms it, and the response is the one the confirmation gives.
async fn another_person_confirms(client: &Client) {
    let edit = format!("{LIST}/{}/edit", rule("COLD").await);
    let fields = |user| {
        [
            ("name", "Freezing"),
            ("max_temp", "-30"),
            ("color", "#aabbcc"),
            ("row_version", "2"),
            ("change.reason", "Shift change"),
            ("change.user", user),
        ]
    };
    let before = changes().len();
    let reply = client.post(&edit, &fields("eva")).await;
    reply.assert_control("update", "not-allowed");
    assert_eq!(reply.header("x-session"), "");
    assert_eq!(changes().len(), before);

    let reply = client.post(&edit, &fields("luis")).await;
    reply.assert_back_to_list("The changes have been saved.");
    assert_eq!(reply.header("x-session"), "luis");
    assert_eq!(
        changes().last().unwrap(),
        "rules update COLD name by Some(2): Shift change"
    );
    assert_eq!(count("code = 'COLD' AND updated_by = 2").await, 1);
    assert_eq!(abandoned(), 0);
}

// The transaction checks everything again: a change made after the checks is not overwritten, and
// the confirmation is dropped without its response.
async fn a_change_made_while_confirming_is_not_overwritten(client: &Client) {
    let id = rule("COLD").await;
    let edit = format!("{LIST}/{id}/edit");
    let rename = "UPDATE rules SET name = 'Meanwhile', row_version = row_version + 1 \
                  WHERE code = 'COLD'";
    let before = changes().len();
    let reply = client
        .post(
            &edit,
            &[
                ("name", "Lost"),
                ("row_version", "3"),
                ("change.reason", "Late"),
                ("change.user", "luis"),
                ("change.meanwhile", rename),
            ],
        )
        .await;
    reply.assert_control("update", "");
    assert!(reply.body.contains("Meanwhile") && !reply.body.contains("Lost"));
    assert_eq!(reply.header("x-session"), "");
    assert_eq!((changes().len(), abandoned()), (before, 1));

    for (n, action) in ["deactivate", "delete"].into_iter().enumerate() {
        let version = (4 + n).to_string();
        let reply = client
            .post(
                &format!("{LIST}/{id}/{action}"),
                &[
                    ("row_version", &version),
                    ("change.reason", "Late"),
                    ("change.user", "luis"),
                    ("change.meanwhile", rename),
                ],
            )
            .await;
        reply.assert_control(action, "");
        assert!(reply.body.contains("Review its current values"));
        assert_eq!(hidden(&reply, "row_version"), (5 + n).to_string());
        assert_eq!((changes().len(), abandoned()), (before, 2 + n));
    }
    assert_eq!(count("code = 'COLD' AND is_active").await, 1);
}

async fn row_actions_are_confirmed_in_their_own_page(client: &Client) {
    let warm = rule("WARM").await;
    let path = |action: &str| format!("{LIST}/{warm}/{action}");

    // Links in the list, with the name of the record for screen readers, and no dialog.
    let list = client.get(LIST).await;
    for action in ["deactivate", "delete"] {
        let link = format!("href=\"{}", path(action));
        assert!(list.body.contains(&link), "{link}: {}", list.body);
    }
    assert!(!list.body.contains("hx-post"), "{}", list.body);
    assert!(!list.body.contains("<dialog"), "{}", list.body);
    assert!(!list.body.contains("class=\"modal"), "{}", list.body);

    // The record in read only, with what will happen instead of how to fill it in.
    let page = client.get(&path("deactivate")).await;
    page.assert_control("deactivate", "");
    assert!(page.body.contains("Deactivate record: Rules"));
    assert!(page.body.contains("will no longer be offered"));
    assert!(!page.body.contains("How to fill in a rule."));
    assert!(page.body.contains("<fieldset disabled"), "{}", page.body);
    assert!(!page.body.contains("autofocus"), "{}", page.body);
    assert!(page.body.contains(">Cancel<"), "{}", page.body);
    assert_eq!(hidden(&page, "row_version"), "1");
    // An inactive reference is shown marked, without the warning of an edit: nothing is saved here.
    execute("UPDATE families SET is_active = 0 WHERE code = 'NEW'")
        .await
        .unwrap();
    let page = client.get(&path("deactivate")).await;
    assert!(page.body.contains("New (inactive)"), "{}", page.body);
    assert!(!page.body.contains("form-field-warning"), "{}", page.body);
    execute("UPDATE families SET is_active = 1 WHERE code = 'NEW'")
        .await
        .unwrap();

    let reply = client
        .post(&path("deactivate"), &[("row_version", "1")])
        .await;
    reply.assert_control("deactivate", "no-reason");
    assert_eq!(count("code = 'WARM' AND is_active").await, 1);

    let confirmed = |version| [("row_version", version), ("change.reason", "Unused")];
    let reply = client.post(&path("deactivate"), &confirmed("1")).await;
    reply.assert_back_to_list("The record has been deactivated.");
    assert_eq!(
        changes().last().unwrap(),
        "rules deactivate WARM is_active by Some(1): Unused"
    );

    // Already done by someone else: there is nothing to confirm, neither from a page opened before.
    let before = (asked(), changes().len());
    for reply in [
        client.get(&path("deactivate")).await,
        client.post(&path("deactivate"), &confirmed("1")).await,
    ] {
        reply.assert_back_to_list("The record is already inactive.");
    }
    assert_eq!((asked(), changes().len()), before);

    // It cannot be reactivated with an inactive reference.
    execute("UPDATE families SET is_active = 0 WHERE code = 'NEW'")
        .await
        .unwrap();
    for reply in [
        client.get(&path("reactivate")).await,
        client.post(&path("reactivate"), &confirmed("2")).await,
    ] {
        reply.assert_back_to_list("Family: the chosen record is inactive");
    }
    assert_eq!((asked(), changes().len()), before);
    execute("UPDATE families SET is_active = 1 WHERE code = 'NEW'")
        .await
        .unwrap();
    client
        .get(&path("reactivate"))
        .await
        .assert_control("reactivate", "");
    let reply = client.post(&path("reactivate"), &confirmed("2")).await;
    reply.assert_back_to_list("The record has been reactivated.");

    // A guard refuses before confirming anything.
    *LOCKED_ID.lock().unwrap() = i32::try_from(warm).unwrap();
    let before = (asked(), changes().len());
    for action in ["deactivate", "delete"] {
        for reply in [
            client.get(&path(action)).await,
            client.post(&path(action), &confirmed("3")).await,
        ] {
            reply.assert_back_to_list("The rule is locked.");
        }
    }
    assert_eq!((asked(), changes().len()), before);
    *LOCKED_ID.lock().unwrap() = -1;

    // A record that others use is only known when deleting it: nothing is deleted.
    execute(
        "UPDATE rules SET parent_id = (SELECT id FROM rules WHERE code = 'WARM'), \
             is_active = 0 WHERE code = 'COLD'",
    )
    .await
    .unwrap();
    let before = changes().len();
    let reply = client.post(&path("delete"), &confirmed("3")).await;
    reply.assert_back_to_list("The record is in use and cannot be deleted.");
    assert_eq!(changes().len(), before);
    execute("UPDATE rules SET parent_id = NULL, is_active = 1 WHERE code = 'COLD'")
        .await
        .unwrap();

    let page = client.get(&path("delete")).await;
    page.assert_control("delete", "");
    assert!(page.body.contains("This cannot be undone."));
    let reply = client.post(&path("delete"), &confirmed("3")).await;
    reply.assert_back_to_list("The record has been deleted.");
    assert!(changes().last().unwrap().starts_with("rules delete WARM "));
    assert!(changes().last().unwrap().ends_with("by Some(1): Unused"));
    for reply in [
        client.get(&path("delete")).await,
        client.post(&path("delete"), &confirmed("3")).await,
    ] {
        assert_eq!(reply.status, Status::NOT_FOUND);
    }
}

// Requests as the buttons of the list of any other catalog would send them, or without permission.
async fn a_direct_request_is_not_a_way_around(client: &Client) {
    let id = rule("COLD").await;
    let before = (asked(), changes().len());
    for action in ["deactivate", "delete"] {
        let uri = format!("{LIST}/{id}/{action}");
        let htmx = web::test::TestRequest::post()
            .uri(&uri)
            .header("hx-request", "true")
            .form("");
        // Without the version that was shown, the record has to be reviewed.
        client.send(htmx).await.assert_control(action, "");
        let body = web::test::TestRequest::post().uri(&uri);
        assert_ne!(client.send(body).await.status, Status::SEE_OTHER);

        let version = [("row_version", "6"), ("change.reason", "No permission")];
        for request in [
            web::test::TestRequest::get().uri(&uri),
            web::test::TestRequest::post()
                .uri(&uri)
                .form(form(&version)),
        ] {
            let reply = client.send(request.header("x-viewer", "1")).await;
            assert_eq!(reply.status, Status::FORBIDDEN);
        }
    }
    assert_eq!((asked(), changes().len()), before);
    assert_eq!(count("code = 'COLD' AND is_active").await, 1);

    // Whoever can only look sees the record, with nothing to confirm.
    let edit = web::test::TestRequest::get().uri(format!("{LIST}/{id}/edit"));
    let page = client.send(edit.header("x-viewer", "1")).await;
    assert_eq!(page.status, Status::OK);
    assert!(!page.body.contains("data-control"), "{}", page.body);
}

async fn an_import_is_confirmed_once(client: &Client) {
    let csv = "code,name,max_temp\nCOLD,Cold,-25\nICE,Ice,-40\n";
    let preview = client.upload(csv).await;
    preview.assert_control("import", "");
    assert!(!preview.body.contains(">Import CSV<"), "{}", preview.body);
    assert!(preview.body.contains(">Another file<"), "{}", preview.body);
    let plan = hidden(&preview, "import_plan");

    // Nothing to import, nothing to confirm.
    let unchanged = client.upload("code,name\nCOLD,Meanwhile\n").await;
    assert!(
        !unchanged.body.contains("data-control"),
        "{}",
        unchanged.body
    );

    // Without a reason, the preview comes back, ready to confirm it again.
    let before = changes().len();
    let reply = client.confirm_import(csv, &[("import_plan", &plan)]).await;
    reply.assert_control("import", "no-reason");
    assert!(reply.body.contains("ICE"), "{}", reply.body);
    assert_eq!(hidden(&reply, "import_plan"), plan);
    assert_eq!(changes().len(), before);

    let reply = client
        .confirm_import(
            csv,
            &[
                ("import_plan", &plan),
                ("change.reason", "Yearly review"),
                ("change.user", "luis"),
            ],
        )
        .await;
    reply.assert_back_to_list("Import finished: 1 created, 1 changed.");
    assert_eq!(reply.header("x-session"), "luis");
    assert_eq!(
        changes()[before..],
        [
            "rules import COLD name,max_temp by Some(2): Yearly review",
            "rules import ICE code,name,weight,max_temp by Some(2): Yearly review",
        ]
    );
}

async fn the_import_confirmed_is_the_one_previewed(client: &Client) {
    let csv = "code,name,max_temp\nCOLD,Cold,-20\n";
    let plan = hidden(&client.upload(csv).await, "import_plan");
    let before = (asked(), changes().len());
    let reason = ("change.reason", "Review");

    // Without a preview, or after the record it would modify has changed, even if the same columns
    // would be written.
    let reply = client.confirm_import(csv, &[reason]).await;
    reply.assert_control("import", "");
    assert!(
        reply
            .body
            .contains("The data have changed since the preview.")
    );
    execute("UPDATE rules SET weight = 7, row_version = row_version + 1 WHERE code = 'COLD'")
        .await
        .unwrap();
    let reply = client
        .confirm_import(csv, &[("import_plan", &plan), reason])
        .await;
    reply.assert_control("import", "");
    assert!(
        reply
            .body
            .contains("The data have changed since the preview.")
    );
    assert!(reply.body.contains(r#"value="Review""#), "{}", reply.body);
    let current = hidden(&reply, "import_plan");
    assert_ne!(current, plan);
    assert_eq!((asked(), changes().len()), before);

    // What is sent with the file to confirm it has its own limit, names included, and must be text.
    let long = "x".repeat(65 * 1024);
    let names: Vec<String> = (0..1100).map(|n| format!("{n:064}")).collect();
    let many: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "")).collect();
    for fields in [&[("change.reason", long.as_str())][..], &many] {
        let mut fields = fields.to_vec();
        fields.push(("import_plan", &current));
        let reply = client.confirm_import(csv, &fields).await;
        assert_eq!(reply.status, Status::BAD_REQUEST);
    }
    assert_eq!((asked(), changes().len()), before);
    let boundary = "----catalog-test-boundary";
    let part = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"change.reason\"");
    let mut body = format!("{part}\r\n\r\n").into_bytes();
    body.extend_from_slice(b"\xff\r\n");
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    let reply = client
        .send_multipart("import/confirm", boundary, body)
        .await;
    assert_eq!(reply.status, Status::BAD_REQUEST);

    // Nothing is asked for a file that cannot be imported, even if its valid rows are the same.
    let invalid = format!("{csv}BAD,,0\n");
    let reply = client
        .confirm_import(&invalid, &[("import_plan", &current), reason])
        .await;
    assert_eq!(reply.status, Status::OK);
    assert!(!reply.body.contains("data-control"), "{}", reply.body);
    assert_eq!((asked(), changes().len()), before);

    // The record changes while the import is being confirmed: it is previewed again as it would be
    // now, without uploading the file, and the confirmation is dropped.
    let abandoned_before = abandoned();
    let rename = "UPDATE rules SET name = 'Cold', row_version = row_version + 1 \
                  WHERE code = 'COLD'";
    let csv_and_name = "code,name,max_temp\nCOLD,Colder,-20\n";
    let plan = hidden(&client.upload(csv_and_name).await, "import_plan");
    let reply = client
        .confirm_import(
            csv_and_name,
            &[
                ("import_plan", &plan),
                reason,
                ("change.user", "luis"),
                ("change.meanwhile", rename),
            ],
        )
        .await;
    reply.assert_control("import", "");
    assert!(
        reply
            .body
            .contains("The data have changed since the preview.")
    );
    assert!(reply.body.contains(r#"value="Review""#), "{}", reply.body);
    assert_eq!(reply.header("x-session"), "");
    assert_eq!(abandoned(), abandoned_before + 1);
    assert_eq!(changes().len(), before.1);
    let shown = hidden(&reply, "import_plan");
    assert_ne!(shown, plan);
    assert_eq!(
        shown,
        hidden(&client.upload(csv_and_name).await, "import_plan")
    );

    let current = hidden(&client.upload(csv).await, "import_plan");
    let reply = client
        .confirm_import(csv, &[("import_plan", &current), reason])
        .await;
    reply.assert_back_to_list("Import finished: 0 created, 1 changed.");

    // Once imported, the same file changes nothing.
    let before = (asked(), changes().len());
    let reply = client
        .confirm_import(csv, &[("import_plan", &current), reason])
        .await;
    assert_eq!(reply.status, Status::OK);
    assert!(!reply.body.contains("data-control"), "{}", reply.body);
    assert_eq!((asked(), changes().len()), before);
}

async fn other_catalogs_do_not_change(client: &Client) {
    let families = "/admin/tests/families";
    let id = scalar("SELECT id FROM families WHERE code = 'NEW'").await;
    let list = client.get(families).await;
    assert!(list.body.contains("hx-post"), "{}", list.body);
    // There is no page to confirm anything.
    for action in ["deactivate", "reactivate", "delete"] {
        let reply = client.get(&format!("{families}/{id}/{action}")).await;
        assert_eq!(reply.status, Status::METHOD_NOT_ALLOWED, "{action}");
    }
    client
        .post(&format!("{families}/{id}/deactivate"), &[])
        .await;
    assert_eq!(
        changes().last().unwrap(),
        "families deactivate NEW is_active by None: -"
    );
}
