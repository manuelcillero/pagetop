// A catalog whose changes are signed, as the documentation of `signing` explains: the signing field
// takes the place of the save buttons of the forms of `pagetop-catalog`, and the signature reaches
// the auditor with the change. `config/common.toml` gives these tests an in-memory SQLite database
// with a single connection and signing codes; every scenario shares it, so they run one after
// another in a single test.
//
// Tomas and Vera can manage the catalog; Nora cannot. All of them have the password of the
// administrator.

use pagetop::prelude::*;
use pagetop_catalog::{Catalog, CatalogBag, DeclareCatalogs};
use pagetop_seaorm::db::*;
use pagetop_seaorm::install_migrations;
use pagetop_user::prelude::*;
use pagetop_user::signing::{self, SigningError, SigningInput};

use std::collections::HashMap;
use std::sync::Mutex;

mod migration {
    pub mod m20260101_000001_create_rules {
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
                    .create_table(catalog_table(Rules::Table, columns))
                    .await
            }
        }

        #[derive(DeriveIden)]
        enum Rules {
            Table,
        }
    }
}

// **< The signature >******************************************************************************

struct Signature {
    signed_by: i32,
}

struct SignedChange;

fn signing_field(
    change: &audit::PendingChange,
    input: &SigningInput,
    error: Option<SigningError>,
) -> Child {
    Child::with(
        SigningField::new()
            .with_meaning(Lc::n("author of the change"))
            .with_submit(match change.action() {
                audit::AuditAction::Delete => Lc::n("Sign and delete"),
                _ => Lc::none(),
            })
            .with_input(input)
            .with_error(error),
    )
}

#[async_trait]
impl audit::Confirmation for SignedChange {
    fn control(&self, change: &audit::PendingChange, values: &HashMap<String, String>) -> Child {
        signing_field(change, &SigningInput::from_values(values), None)
    }

    async fn confirm(
        &self,
        request: &HttpRequest,
        change: &audit::PendingChange,
        values: &HashMap<String, String>,
    ) -> Result<audit::Confirmed, Child> {
        let input = SigningInput::from_values(values);
        let signer = match signing::confirm(request, &input).await {
            Ok(signer) => signer,
            Err(err) => return Err(signing_field(change, &input, Some(err))),
        };
        if !signer.has_permission(change.permission()) {
            return Err(signing_field(change, &input, Some(signer.not_allowed())));
        }
        // Someone else changes the record at this very moment.
        if let Some(sql) = values.get("test.meanwhile") {
            execute(sql.clone()).await.unwrap();
        }
        let signed_by = signer.user_id();
        Ok(audit::Confirmed::new(signed_by)
            .with_data(Signature { signed_by })
            .with_response(|request, to| async move { signer.respond(&request, to).await }))
    }
}

// Changes of the catalog received, as "<action> <code> by <user>, signed by <user>".
static CHANGES: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct MemoryAuditor;

#[async_trait]
impl audit::Auditor for MemoryAuditor {
    async fn audit(&self, _txn: &DatabaseTransaction, set: &audit::ChangeSet) -> Result<(), DbErr> {
        for change in set.changes().iter().filter(|c| c.entity() == "rules") {
            let signed_by = set.confirmation_data::<Signature>().map(|s| s.signed_by);
            CHANGES.lock().unwrap().push(format!(
                "{} {} by {}, signed by {}",
                change.action().as_str(),
                change.code().unwrap_or_default(),
                set.user_id().unwrap_or_default(),
                signed_by.unwrap_or_default(),
            ));
        }
        Ok(())
    }
}

fn declare_auditors(bag: &mut audit::AuditorBag) {
    bag.add(&MemoryAuditor);
}

fn declare_sections(bag: &mut AdminSectionBag) {
    bag.add(AdminSection::new("tests", Lc::n("Tests")));
}

fn declare_catalogs(bag: &mut CatalogBag) {
    bag.add(
        Catalog::new("rules", "tests", Lc::n("Rules"))
            .with_code_max_len(8)
            .with_confirmation(SignedChange),
    );
}

struct TestApp;

#[async_trait]
impl Extension for TestApp {
    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![&pagetop_user::User, &pagetop_catalog::Catalogs]
    }

    fn actions(&self) -> Vec<ActionBox> {
        actions![
            action::admin::DeclareAdminSections::new(declare_sections),
            DeclareCatalogs::new(declare_catalogs),
            audit::DeclareAuditors::new(declare_auditors),
        ]
    }

    async fn initialize(&self) -> Result<(), BoxError> {
        install_migrations!(m20260101_000001_create_rules)?;
        Ok(())
    }
}

// **< Client >*************************************************************************************

type Status = web::http::StatusCode;

const LIST: &str = "/admin/tests/rules";

struct Reply {
    status: Status,
    // `name=value` of each cookie set.
    cookies: Vec<String>,
    body: String,
}

impl Reply {
    fn cookie(&self, name: &str) -> Option<&str> {
        self.cookies
            .iter()
            .find(|cookie| cookie.contains(name))
            .map(String::as_str)
    }

    fn assert_saved(&self) {
        assert_eq!(self.status, Status::SEE_OTHER, "{}", self.body);
    }
}

struct Client {
    app: Router,
}

impl Client {
    async fn send(&self, request: web::test::TestRequest, session: &str) -> Reply {
        let request = request.header("cookie", session);
        let response = web::test::send_request(&self.app, request.to_request()).await;
        let status = response.status();
        let cookies = response
            .headers()
            .get_all("set-cookie")
            .iter()
            .filter_map(|cookie| cookie.to_str().ok()?.split(';').next())
            .map(str::to_owned)
            .collect();
        let body = web::test::read_body_text(response).await;
        Reply {
            status,
            cookies,
            body,
        }
    }

    async fn get(&self, uri: &str, session: &str) -> Reply {
        self.send(web::test::TestRequest::get().uri(uri), session)
            .await
    }

    async fn post(&self, uri: &str, fields: &[(&str, &str)], session: &str) -> Reply {
        let encode = |value: &str| {
            value
                .replace('+', "%2B")
                .replace('=', "%3D")
                .replace(' ', "+")
        };
        let fields: Vec<String> = fields
            .iter()
            .map(|(name, value)| format!("{name}={}", encode(value)))
            .collect();
        let request = web::test::TestRequest::post()
            .uri(uri)
            .form(fields.join("&"));
        self.send(request, session).await
    }

    // Signs in and returns the session cookie.
    async fn login(&self, username: &str) -> String {
        let fields = [("username", username), ("password", PASSWORD)];
        let reply = self.post("/user/login", &fields, "").await;
        reply.assert_saved();
        reply
            .cookie("_session=")
            .expect("the session cookie")
            .to_owned()
    }
}

const PASSWORD: &str = "admin-password";

async fn number(sql: &str) -> i64 {
    let statement = sea_orm::Statement::from_string(DbBackend::Sqlite, sql);
    let row = dbconn().query_one(statement).await.unwrap().unwrap();
    row.try_get_by_index(0).unwrap()
}

async fn user_id(username: &str) -> i64 {
    number(&format!(
        "SELECT id FROM users WHERE username_key = '{username}'"
    ))
    .await
}

// Sessions of `username`, once the one opened to sign and not used has been closed (it closes in
// the background).
async fn sessions_of(username: &str, expected: i64) {
    let user = user_id(username).await;
    let sql = format!("SELECT COUNT(*) FROM sessions WHERE user_id = {user}");
    for _ in 0..200 {
        if number(&sql).await == expected {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("{username} should have {expected} sessions");
}

fn last_change() -> String {
    CHANGES.lock().unwrap().last().cloned().unwrap_or_default()
}

// **< Scenarios >**********************************************************************************

#[pagetop::test]
async fn the_changes_of_a_catalog_are_signed() {
    let client = Client {
        app: Application::prepare(&TestApp).await.test(),
    };
    for username in ["tomas", "vera", "nora"] {
        execute(format!(
            "INSERT INTO users (username, email, username_key, username_skeleton, email_key, \
             password_hash, status) SELECT '{username}', '{username}@example.com', '{username}', \
             '{username}', '{username}@example.com', password_hash, status FROM users \
             WHERE username_key = 'admin'"
        ))
        .await
        .unwrap();
    }
    for sql in [
        "INSERT INTO roles (machine_name, label) VALUES ('keepers', 'Keepers')",
        "INSERT INTO role_effective_permissions (role_id, permission_key) \
         SELECT id, 'catalog:view_rules' FROM roles WHERE machine_name = 'keepers' UNION ALL \
         SELECT id, 'catalog:manage_rules' FROM roles WHERE machine_name = 'keepers'",
        "INSERT INTO user_roles (user_id, role_id) SELECT users.id, roles.id FROM users, roles \
         WHERE username_key IN ('tomas', 'vera') AND machine_name = 'keepers'",
    ] {
        execute(sql.to_owned()).await.unwrap();
    }

    the_first_signature_creates_the_code(&client).await;
    the_signature_is_asked_for_in_every_page(&client).await;
    another_person_signs(&client).await;
}

async fn the_first_signature_creates_the_code(client: &Client) {
    let tomas = client.login("tomas").await;
    let new = format!("{LIST}/new");
    let page = client.get(&new, &tomas).await;
    assert_eq!(page.status, Status::OK);
    assert!(
        page.body
            .contains("<legend>Signature: tomas, author of the change</legend>"),
        "{}",
        page.body
    );
    assert!(page.body.contains(r#"name="signing.new_code""#));
    assert!(page.body.contains(">Sign and save</button>"));
    assert!(!page.body.contains(">Save</button>"), "{}", page.body);

    let reply = client
        .post(
            &new,
            &[
                ("code", "COLD"),
                ("name", "Cold"),
                ("signing.password", PASSWORD),
                ("signing.new_code", "AB12"),
                ("signing.confirm_code", "AB12"),
            ],
            &tomas,
        )
        .await;
    reply.assert_saved();
    // The session does not change.
    assert!(reply.cookie("_session=").is_none(), "{:?}", reply.cookies);
    let id = user_id("tomas").await;
    assert_eq!(
        last_change(),
        format!("create COLD by {id}, signed by {id}")
    );
}

async fn the_signature_is_asked_for_in_every_page(client: &Client) {
    let tomas = client.login("tomas").await;
    let edit = format!("{LIST}/1/edit");
    let fields = |code| {
        [
            ("name", "Very cold"),
            ("row_version", "1"),
            ("signing.code", code),
        ]
    };
    let before = CHANGES.lock().unwrap().len();
    let reply = client.post(&edit, &fields("ZZ99"), &tomas).await;
    assert_eq!(reply.status, Status::OK);
    assert!(reply.body.contains("The signing code is incorrect."));
    assert!(reply.body.contains(r#"value="Very cold""#));
    assert!(!reply.body.contains("ZZ99"), "{}", reply.body);
    assert_eq!(CHANGES.lock().unwrap().len(), before);
    client
        .post(&edit, &fields("AB12"), &tomas)
        .await
        .assert_saved();
    assert!(last_change().starts_with("update COLD"));

    // The button says what is signed when it is not saving the form.
    for (action, button) in [
        ("deactivate", "Sign and save"),
        ("delete", "Sign and delete"),
    ] {
        let page = client.get(&format!("{LIST}/1/{action}"), &tomas).await;
        assert_eq!(page.status, Status::OK);
        assert!(page.body.contains(&format!(">{button}</button>")));
        assert!(page.body.contains(r#"name="signing.code""#));
    }
    let deactivate = format!("{LIST}/1/deactivate");
    let version = ("row_version", "2");
    let reply = client.post(&deactivate, &[version], &tomas).await;
    assert_eq!(reply.status, Status::OK, "without a signature");
    let signed = [version, ("signing.code", "AB12")];
    client
        .post(&deactivate, &signed, &tomas)
        .await
        .assert_saved();
    assert!(last_change().starts_with("deactivate COLD"));
}

// After "I am not tomas", the change is of whoever signs, if they can make it, and the session
// becomes theirs. If nothing is saved in the end, the session opened to sign is closed.
async fn another_person_signs(client: &Client) {
    let tomas = client.login("tomas").await;
    let reactivate = format!("{LIST}/1/reactivate");
    let before = CHANGES.lock().unwrap().len();
    let version = ("row_version", "3");
    let reply = client
        .post(&reactivate, &[version, ("signing.other", "1")], &tomas)
        .await;
    assert!(
        reply
            .body
            .contains("<legend>Signature of another person</legend>")
    );

    let signed_by = |username| {
        [
            version,
            ("signing.username", username),
            ("signing.password", PASSWORD),
        ]
    };
    let reply = client.post(&reactivate, &signed_by("nora"), &tomas).await;
    assert_eq!(reply.status, Status::OK);
    assert!(
        reply
            .body
            .contains("nora cannot do this operation: nothing has been saved."),
        "{}",
        reply.body
    );
    sessions_of("nora", 0).await;

    // Vera can, but the record changes before saving: she has to review it and sign again.
    let mut late = signed_by("vera").to_vec();
    late.push((
        "test.meanwhile",
        "UPDATE rules SET row_version = row_version + 1",
    ));
    let reply = client.post(&reactivate, &late, &tomas).await;
    assert_eq!(reply.status, Status::OK);
    assert!(reply.body.contains("Review its current values"));
    assert!(reply.cookie("_session=").is_none(), "{:?}", reply.cookies);
    sessions_of("vera", 0).await;
    assert_eq!(CHANGES.lock().unwrap().len(), before);
    assert_eq!(client.get(LIST, &tomas).await.status, Status::OK);

    let mut signed = signed_by("vera");
    signed[0].1 = "4";
    let reply = client.post(&reactivate, &signed, &tomas).await;
    reply.assert_saved();
    let id = user_id("vera").await;
    assert_eq!(
        last_change(),
        format!("reactivate COLD by {id}, signed by {id}")
    );
    assert_eq!(
        number("SELECT updated_by FROM rules WHERE id = 1").await,
        id
    );

    // The list opens with her session, and says what was done.
    let vera = reply
        .cookie("_session=")
        .expect("the session of the signer");
    let flash = reply.cookie("_flash=").expect("the message for the list");
    let list = client.get(LIST, &format!("{vera}; {flash}")).await;
    assert!(
        list.body.contains("The record has been reactivated."),
        "{}",
        list.body
    );
    assert_eq!(client.get(LIST, &tomas).await.status, Status::SEE_OTHER);
}
