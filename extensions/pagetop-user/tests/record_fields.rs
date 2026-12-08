// Fields of other extensions in the form of a role: they are painted inside the form, checked
// before anything is written and saved in the transaction of the role, and their columns are
// audited as the role's own. `config/common.toml` gives these tests an in-memory SQLite database
// with a single connection; every scenario shares it, so they run one after another in a single
// test.
//
// Two sets of fields: the tier of a role (`tier.level`, from 0 to 5), with a permission of its own,
// and its motto (`motto.text`), without one, trimmed on checking. The motto has no column at all
// for a role without one, and fails on purpose: it cannot be checked nor read once stored
// ("unreadable"), it cannot be saved ("fail"), or it breaks a unique key when saved ("twice"), to
// prove that nothing is left half written and that each failure is reported as what it is. It also
// tells which role it checks ("which").

use pagetop::prelude::*;
use pagetop_seaorm::db::*;
use pagetop_user::actions::RoleRecord;
use pagetop_user::fields::{DeclareRecordFields, RecordFields, RecordFieldsBag};

use serde_json::Value as Json;

use std::collections::HashMap;
use std::sync::Mutex;

struct TestApp;

#[async_trait]
impl Extension for TestApp {
    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![&pagetop_user::User]
    }

    fn actions(&self) -> Vec<ActionBox> {
        actions![
            action::auth::DeclarePermissions::new(declare_permissions),
            audit::DeclareAuditors::new(declare_auditors),
            audit::DeclareHistorySources::new(declare_history_sources),
            // The motto after the tier, though declared first.
            DeclareRecordFields::<RoleRecord>::new(declare_motto).with_weight(10),
            DeclareRecordFields::<RoleRecord>::new(declare_tier),
        ]
    }

    async fn initialize(&self) -> Result<(), BoxError> {
        for sql in [
            "CREATE TABLE IF NOT EXISTS role_tiers (role_id INTEGER PRIMARY KEY \
             REFERENCES roles (id) ON DELETE CASCADE, level INTEGER NOT NULL)",
            "CREATE TABLE IF NOT EXISTS role_mottos (role_id INTEGER PRIMARY KEY \
             REFERENCES roles (id) ON DELETE CASCADE, text TEXT NOT NULL)",
        ] {
            dbconn().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
enum TestPermission {
    ManageTiers,
}

impl Permission for TestPermission {
    fn key(&self) -> CowStr {
        "test:manage_tiers".into()
    }
}

fn declare_permissions(registry: &mut PermissionRegistry) {
    registry.register(&TestPermission::ManageTiers);
}

// **< The fields >*********************************************************************************

fn statement(sql: &str, values: Vec<Value>) -> sea_orm::Statement {
    sea_orm::Statement::from_sql_and_values(DbBackend::Sqlite, sql, values)
}

// The value of the first column of the row of `role` in `table`, if it has one.
async fn read<C: ConnectionTrait, T: sea_orm::TryGetable>(
    conn: &C,
    table: &str,
    column: &str,
    role: i32,
) -> Result<Option<T>, DbErr> {
    let sql = format!("SELECT {column} FROM {table} WHERE role_id = ?");
    match conn.query_one(statement(&sql, vec![role.into()])).await? {
        Some(row) => Ok(Some(row.try_get_by_index(0)?)),
        None => Ok(None),
    }
}

const LEVEL: &str = "tier.level";

struct Tier;

#[async_trait]
impl RecordFields<RoleRecord> for Tier {
    fn permission(&self) -> Option<PermissionRef> {
        Some(&TestPermission::ManageTiers)
    }

    async fn load(
        &self,
        role: &RoleRecord,
        values: &mut HashMap<String, String>,
    ) -> Result<(), DbErr> {
        let level: Option<i64> = read(dbconn(), "role_tiers", "level", role.id()).await?;
        values.insert(LEVEL.to_owned(), level.unwrap_or(0).to_string());
        Ok(())
    }

    fn control(&self, values: &HashMap<String, String>) -> Child {
        let level = values.get(LEVEL).and_then(|value| value.parse().ok());
        Child::with(
            form::Number::new()
                .with_name(LEVEL)
                .with_label(Lc::n("Tier"))
                .with_min(0)
                .with_max(5)
                .with_value(level.unwrap_or(0)),
        )
    }

    async fn check(
        &self,
        values: &mut HashMap<String, String>,
        _role: Option<&RoleRecord>,
    ) -> Result<Vec<Lc>, DbErr> {
        match values.get(LEVEL).map_or("0", |value| value.trim()).parse() {
            Ok(level @ 0..=5u8) => {
                values.insert(LEVEL.to_owned(), level.to_string());
                Ok(Vec::new())
            }
            _ => Ok(vec![Lc::n("The tier goes from 0 to 5.")]),
        }
    }

    async fn save(
        &self,
        txn: &DatabaseTransaction,
        role: &RoleRecord,
        values: &HashMap<String, String>,
    ) -> Result<(), DbErr> {
        let level: i64 = values[LEVEL].parse().expect("checked");
        let sql = "INSERT INTO role_tiers (role_id, level) VALUES (?, ?) \
                   ON CONFLICT (role_id) DO UPDATE SET level = excluded.level";
        txn.execute(statement(sql, vec![role.id().into(), level.into()]))
            .await?;
        Ok(())
    }

    async fn columns(
        &self,
        txn: &DatabaseTransaction,
        role: &RoleRecord,
    ) -> Result<Vec<(&'static str, Json)>, DbErr> {
        let level: Option<i64> = read(txn, "role_tiers", "level", role.id()).await?;
        Ok(vec![(LEVEL, Json::from(level.unwrap_or(0)))])
    }

    fn column_label(&self, column: &str) -> Option<Lc> {
        (column == LEVEL).then(|| Lc::n("Tier"))
    }
}

const MOTTO: &str = "motto.text";

struct Motto;

#[async_trait]
impl RecordFields<RoleRecord> for Motto {
    async fn load(
        &self,
        role: &RoleRecord,
        values: &mut HashMap<String, String>,
    ) -> Result<(), DbErr> {
        if let Some(text) = read::<_, String>(dbconn(), "role_mottos", "text", role.id()).await? {
            if text == "unreadable" {
                return Err(DbErr::Custom("the motto cannot be read".to_owned()));
            }
            values.insert(MOTTO.to_owned(), text);
        }
        Ok(())
    }

    fn control(&self, values: &HashMap<String, String>) -> Child {
        let field = form::input::Field::text()
            .with_name(MOTTO)
            .with_label(Lc::n("Motto"));
        Child::with(match values.get(MOTTO) {
            Some(text) => field.with_value(text),
            None => field,
        })
    }

    async fn check(
        &self,
        values: &mut HashMap<String, String>,
        role: Option<&RoleRecord>,
    ) -> Result<Vec<Lc>, DbErr> {
        assert!(
            values.keys().all(|name| name.contains('.')),
            "only the names with a dot reach the fields: {values:?}"
        );
        let text = values.get(MOTTO).map_or("", |text| text.trim()).to_owned();
        if text == "unreadable" {
            return Err(DbErr::Custom("the motto cannot be checked".to_owned()));
        }
        if text == "which" {
            let role = role.map(RoleRecord::id);
            return Ok(vec![Lc::n(format!("Checked for {role:?}."))]);
        }
        if text.chars().count() > 20 {
            return Ok(vec![Lc::n("The motto has at most 20 characters.")]);
        }
        values.insert(MOTTO.to_owned(), text);
        Ok(Vec::new())
    }

    async fn save(
        &self,
        txn: &DatabaseTransaction,
        role: &RoleRecord,
        values: &HashMap<String, String>,
    ) -> Result<(), DbErr> {
        let text = values.get(MOTTO).map_or("", String::as_str);
        if text == "fail" {
            return Err(DbErr::Custom("the motto cannot be saved".to_owned()));
        }
        let sql = if text.is_empty() {
            "DELETE FROM role_mottos WHERE role_id = ?"
        } else {
            "INSERT INTO role_mottos (role_id, text) VALUES (?, ?) \
             ON CONFLICT (role_id) DO UPDATE SET text = excluded.text"
        };
        let mut values: Vec<Value> = vec![role.id().into()];
        if !text.is_empty() {
            values.push(text.into());
        }
        txn.execute(statement(sql, values.clone())).await?;
        if text == "twice" {
            let sql = "INSERT INTO role_mottos (role_id, text) VALUES (?, ?)";
            txn.execute(statement(sql, values)).await?;
        }
        Ok(())
    }

    async fn columns(
        &self,
        txn: &DatabaseTransaction,
        role: &RoleRecord,
    ) -> Result<Vec<(&'static str, Json)>, DbErr> {
        // Without a row, no column: the audit takes it as null.
        let text: Option<String> = read(txn, "role_mottos", "text", role.id()).await?;
        if text.as_deref() == Some("unreadable") {
            return Err(DbErr::Custom("the motto cannot be read".to_owned()));
        }
        Ok(text
            .map(|text| (MOTTO, Json::from(text)))
            .into_iter()
            .collect())
    }
}

fn declare_tier(bag: &mut RecordFieldsBag<RoleRecord>) {
    bag.add(&Tier);
}

fn declare_motto(bag: &mut RecordFieldsBag<RoleRecord>) {
    bag.add(&Motto);
}

// **< The auditor >********************************************************************************

// Changes received, one line per record: "<user> <entity> <id> <code> <action>", and then
// " <column>=<before>-><after>" for each column, with the values in JSON.
static CHANGES: Mutex<Vec<String>> = Mutex::new(Vec::new());
// The same changes as entries of the history of each record (entity and key), oldest first.
static HISTORY: Mutex<Vec<(String, String, audit::HistoryEntry)>> = Mutex::new(Vec::new());

struct MemoryAuditor;

#[async_trait]
impl audit::Auditor for MemoryAuditor {
    async fn audit(&self, _txn: &DatabaseTransaction, set: &audit::ChangeSet) -> Result<(), DbErr> {
        let user = set
            .user_id()
            .map_or_else(|| "-".to_owned(), |id| id.to_string());
        for change in set.changes() {
            let mut line = format!(
                "{user} {} {} {} {}",
                change.entity(),
                change.id(),
                change.code().unwrap_or("-"),
                change.action().as_str()
            );
            for field in change.fields() {
                line.push_str(&format!(
                    " {}={}->{}",
                    field.column(),
                    field.before(),
                    field.after()
                ));
            }
            CHANGES.lock().unwrap().push(line);
            let entry = audit::HistoryEntry::new(Utc::now(), change.action())
                .with_user(user.clone())
                .with_fields(change.fields().to_vec());
            HISTORY.lock().unwrap().push((
                change.entity().to_owned(),
                change.id().to_owned(),
                entry,
            ));
        }
        Ok(())
    }
}

#[async_trait]
impl audit::HistorySource for MemoryAuditor {
    async fn history(&self, entity: &str, id: &str) -> Result<Vec<audit::HistoryEntry>, DbErr> {
        Ok(HISTORY
            .lock()
            .unwrap()
            .iter()
            .rev()
            .filter(|(e, i, _)| e == entity && i == id)
            .map(|(_, _, entry)| entry.clone())
            .collect())
    }
}

fn declare_auditors(bag: &mut audit::AuditorBag) {
    bag.add(&MemoryAuditor);
}

fn declare_history_sources(bag: &mut audit::HistorySourceBag) {
    bag.add(&MemoryAuditor);
}

// The changes received since the last call.
fn changes() -> Vec<String> {
    std::mem::take(&mut *CHANGES.lock().unwrap())
}

// **< The test client >****************************************************************************

type Status = web::http::StatusCode;

struct Reply {
    status: Status,
    body: String,
}

struct Client {
    app: Router,
}

impl Client {
    async fn send(&self, request: web::test::TestRequest, session: &str) -> Reply {
        let request = request.header("cookie", session);
        let response = web::test::send_request(&self.app, request.to_request()).await;
        let status = response.status();
        let body = web::test::read_body_text(response).await;
        Reply { status, body }
    }

    async fn get(&self, uri: &str, session: &str) -> Reply {
        self.send(web::test::TestRequest::get().uri(uri), session)
            .await
    }

    async fn post(&self, uri: &str, fields: &[(&str, &str)], session: &str) -> Reply {
        let request = web::test::TestRequest::post().uri(uri).form(form(fields));
        self.send(request, session).await
    }

    async fn login(&self, username: &str, password: &str) -> String {
        let fields = form(&[("username", username), ("password", password)]);
        let request = web::test::TestRequest::post()
            .uri("/user/login")
            .form(fields);
        let response = web::test::send_request(&self.app, request.to_request()).await;
        assert_eq!(response.status(), Status::SEE_OTHER, "login of {username}");
        let cookie = response.headers()["set-cookie"].to_str().unwrap();
        cookie.split(';').next().unwrap().to_owned()
    }
}

// Form body with every value encoded.
fn form(fields: &[(&str, &str)]) -> String {
    let mut body = String::new();
    for (name, value) in fields {
        if !body.is_empty() {
            body.push('&');
        }
        body.push_str(name);
        body.push('=');
        for byte in value.bytes() {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                body.push(char::from(byte));
            } else {
                body.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    body
}

async fn query_i64(sql: &str) -> Option<i64> {
    dbconn()
        .query_one(statement(sql, Vec::new()))
        .await
        .unwrap()
        .map(|row| row.try_get_by_index::<i64>(0).unwrap())
}

async fn query_text(sql: &str) -> Option<String> {
    dbconn()
        .query_one(statement(sql, Vec::new()))
        .await
        .unwrap()
        .map(|row| row.try_get_by_index::<String>(0).unwrap())
}

async fn role_id(name: &str) -> Option<i64> {
    query_i64(&format!(
        "SELECT id FROM roles WHERE machine_name = '{name}'"
    ))
    .await
}

async fn tier(role: i64) -> Option<i64> {
    query_i64(&format!(
        "SELECT level FROM role_tiers WHERE role_id = {role}"
    ))
    .await
}

async fn motto(role: i64) -> Option<String> {
    query_text(&format!(
        "SELECT text FROM role_mottos WHERE role_id = {role}"
    ))
    .await
}

// **< The scenarios >******************************************************************************

#[pagetop::test]
async fn record_fields() {
    let client = Client {
        app: Application::prepare(&TestApp).await.test(),
    };
    let admin = client.login("admin", "admin-password").await;
    let by = query_i64("SELECT id FROM users WHERE username_key = 'admin'")
        .await
        .unwrap();

    fields_are_saved_with_the_role(&client, &admin, by).await;
    nothing_is_written_while_a_field_is_wrong(&client, &admin).await;
    a_failure_while_saving_leaves_nothing_half_written(&client, &admin).await;
    fields_need_their_own_permission(&client, &admin).await;
    columns_that_cannot_be_read_stop_the_role(&client, &admin).await;
    the_history_and_the_deletion_include_the_fields(&client, &admin, by).await;
}

async fn fields_are_saved_with_the_role(client: &Client, admin: &str, by: i64) {
    // The new role form has the fields inside the form, in the order of their weight.
    let reply = client.get("/admin/user/roles/new", admin).await;
    assert_eq!(reply.status, Status::OK);
    let tier_at = reply.body.find(r#"name="tier.level""#).expect("tier");
    let motto_at = reply.body.find(r#"name="motto.text""#).expect("motto");
    let end_of_form = reply.body.find("</form>").unwrap();
    assert!(
        tier_at < motto_at && motto_at < end_of_form,
        "{}",
        reply.body
    );

    let fields = [
        ("machine_name", "clerks"),
        ("label", "Clerks"),
        ("tier.level", "3"),
        ("motto.text", "  Ready  "),
    ];
    let reply = client.post("/admin/user/roles/new", &fields, admin).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    let clerks = role_id("clerks").await.unwrap();
    assert_eq!(tier(clerks).await, Some(3));
    assert_eq!(motto(clerks).await.as_deref(), Some("Ready"));
    assert_eq!(
        changes(),
        [format!(
            "{by} roles {clerks} clerks create machine_name=null->\"clerks\" \
             label=null->\"Clerks\" weight=null->0 tier.level=null->3 \
             motto.text=null->\"Ready\""
        )]
    );

    // The edit form shows what was saved, and only what changes is audited.
    let edit = format!("/admin/user/roles/{clerks}/edit");
    let reply = client.get(&edit, admin).await;
    assert!(
        reply
            .body
            .contains(r#"name="tier.level" min="0" max="5" value="3""#),
        "{}",
        reply.body
    );
    assert!(
        reply.body.contains(r#"name="motto.text" value="Ready""#),
        "{}",
        reply.body
    );
    let fields = [
        ("label", "Clerks"),
        ("tier.level", "4"),
        ("motto.text", "Ready"),
    ];
    let reply = client.post(&edit, &fields, admin).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(tier(clerks).await, Some(4));
    assert_eq!(
        changes(),
        [format!("{by} roles {clerks} clerks update tier.level=3->4")]
    );

    // The record of the role shows them with its own data, as its history does.
    let reply = client
        .get(&format!("/admin/user/roles/{clerks}/view"), admin)
        .await;
    assert_eq!(reply.status, Status::OK);
    assert!(
        reply.body.contains("<td>Tier</td><td>4</td>"),
        "{}",
        reply.body
    );
    assert!(
        reply.body.contains("<td>motto.text</td><td>Ready</td>"),
        "{}",
        reply.body
    );

    // Its permissions are saved apart, without touching the fields.
    let reply = client
        .post(
            &format!("/admin/user/roles/{clerks}/permissions"),
            &[],
            admin,
        )
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(changes(), Vec::<String>::new());
}

async fn nothing_is_written_while_a_field_is_wrong(client: &Client, admin: &str) {
    let clerks = role_id("clerks").await.unwrap();
    let edit = format!("/admin/user/roles/{clerks}/edit");
    let long = "A motto far too long to fit";
    let fields = [
        ("label", "Clerks of the office"),
        ("tier.level", "9"),
        ("motto.text", long),
    ];
    let reply = client.post(&edit, &fields, admin).await;

    // The form comes back with every message and with what was sent, and nothing is written.
    assert_eq!(reply.status, Status::OK);
    assert!(
        reply.body.contains("<li>The tier goes from 0 to 5.</li>"),
        "{}",
        reply.body
    );
    assert!(
        reply
            .body
            .contains("<li>The motto has at most 20 characters.</li>"),
        "{}",
        reply.body
    );
    assert!(
        reply.body.contains(r#"value="Clerks of the office""#),
        "{}",
        reply.body
    );
    assert!(reply.body.contains(long), "{}", reply.body);
    let label = query_text(&format!("SELECT label FROM roles WHERE id = {clerks}")).await;
    assert_eq!(label.as_deref(), Some("Clerks"));
    assert_eq!(tier(clerks).await, Some(4));
    assert_eq!(changes(), Vec::<String>::new());

    // Nor is a new role created.
    let fields = [
        ("machine_name", "tiered"),
        ("label", "Tiered"),
        ("tier.level", "6"),
    ];
    let reply = client.post("/admin/user/roles/new", &fields, admin).await;
    assert_eq!(reply.status, Status::OK);
    assert!(
        reply.body.contains(">The tier goes from 0 to 5.</div>"),
        "{}",
        reply.body
    );
    assert_eq!(role_id("tiered").await, None);
    assert_eq!(changes(), Vec::<String>::new());

    // A single message comes alone, as the errors of the role itself.
    let fields = [("label", "Clerks"), ("tier.level", "-1")];
    let reply = client.post(&edit, &fields, admin).await;
    assert!(
        reply.body.contains(">The tier goes from 0 to 5.</div>"),
        "{}",
        reply.body
    );

    // A field that cannot be checked brings the form back with the generic message and with what
    // was sent, as an error while saving does.
    let fields = [
        ("label", "Clerks of the office"),
        ("tier.level", "2"),
        ("motto.text", "unreadable"),
    ];
    let reply = client.post(&edit, &fields, admin).await;
    assert_eq!(reply.status, Status::OK);
    assert!(
        reply.body.contains("An unexpected error occurred"),
        "{}",
        reply.body
    );
    assert!(
        reply.body.contains(r#"value="Clerks of the office""#),
        "{}",
        reply.body
    );
    assert_eq!(tier(clerks).await, Some(4));
    assert_eq!(changes(), Vec::<String>::new());

    // Nor when a field cannot be checked on creating.
    let fields = [
        ("machine_name", "unchecked"),
        ("label", "Unchecked"),
        ("motto.text", "unreadable"),
    ];
    let reply = client.post("/admin/user/roles/new", &fields, admin).await;
    assert_eq!(reply.status, Status::OK);
    assert!(
        reply.body.contains("An unexpected error occurred"),
        "{}",
        reply.body
    );
    assert_eq!(role_id("unchecked").await, None);

    // The fields are checked without a role on creating, and with the role on editing.
    let fields = [
        ("machine_name", "which"),
        ("label", "Which"),
        ("motto.text", "which"),
    ];
    let reply = client.post("/admin/user/roles/new", &fields, admin).await;
    assert!(reply.body.contains("Checked for None."), "{}", reply.body);
    let fields = [("label", "Clerks"), ("motto.text", "which")];
    let reply = client.post(&edit, &fields, admin).await;
    assert!(
        reply.body.contains(&format!("Checked for Some({clerks}).")),
        "{}",
        reply.body
    );
    assert_eq!(changes(), Vec::<String>::new());

    // A name with brackets sent unencoded would be nested data: the request is rejected.
    let fields = [("label", "Clerks"), ("tier[level]", "1")];
    let reply = client.post(&edit, &fields, admin).await;
    assert_eq!(reply.status, Status::BAD_REQUEST);
    assert_eq!(changes(), Vec::<String>::new());

    // An error of the role itself also keeps what was sent to the fields.
    let fields = [
        ("machine_name", "clerks"),
        ("label", "More clerks"),
        ("tier.level", "2"),
        ("motto.text", "Again"),
    ];
    let reply = client.post("/admin/user/roles/new", &fields, admin).await;
    assert_eq!(reply.status, Status::OK);
    assert!(
        reply.body.contains("This machine name is already taken."),
        "{}",
        reply.body
    );
    assert!(
        reply
            .body
            .contains(r#"name="tier.level" min="0" max="5" value="2""#),
        "{}",
        reply.body
    );
    assert!(
        reply.body.contains(r#"name="motto.text" value="Again""#),
        "{}",
        reply.body
    );
    assert_eq!(changes(), Vec::<String>::new());
}

async fn a_failure_while_saving_leaves_nothing_half_written(client: &Client, admin: &str) {
    // The motto fails to save after the role is written: the whole transaction is undone.
    let fields = [
        ("machine_name", "failing"),
        ("label", "Failing"),
        ("tier.level", "1"),
        ("motto.text", "fail"),
    ];
    let reply = client.post("/admin/user/roles/new", &fields, admin).await;
    assert_eq!(reply.status, Status::OK);
    assert!(reply.body.contains("user-form-error"), "{}", reply.body);
    assert_eq!(role_id("failing").await, None);
    assert_eq!(
        query_i64("SELECT COUNT(*) FROM role_tiers WHERE level = 1").await,
        Some(0)
    );

    let clerks = role_id("clerks").await.unwrap();
    let fields = [
        ("label", "Failing clerks"),
        ("tier.level", "2"),
        ("motto.text", "fail"),
    ];
    let reply = client
        .post(&format!("/admin/user/roles/{clerks}/edit"), &fields, admin)
        .await;
    assert_eq!(reply.status, Status::OK);
    let label = query_text(&format!("SELECT label FROM roles WHERE id = {clerks}")).await;
    assert_eq!(label.as_deref(), Some("Clerks"));
    assert_eq!(tier(clerks).await, Some(4));
    assert_eq!(changes(), Vec::<String>::new());

    // A unique key broken by the fields is not taken for the machine name of the role.
    let fields = [
        ("machine_name", "doubled"),
        ("label", "Doubled"),
        ("motto.text", "twice"),
    ];
    let reply = client.post("/admin/user/roles/new", &fields, admin).await;
    assert_eq!(reply.status, Status::OK);
    assert!(
        reply.body.contains("An unexpected error occurred"),
        "{}",
        reply.body
    );
    assert!(!reply.body.contains("machine name"), "{}", reply.body);
    assert_eq!(role_id("doubled").await, None);
    assert_eq!(changes(), Vec::<String>::new());
}

async fn fields_need_their_own_permission(client: &Client, admin: &str) {
    // A manager of roles without the permission of the tiers.
    let fields = [("machine_name", "managers"), ("label", "Managers")];
    let reply = client.post("/admin/user/roles/new", &fields, admin).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    let managers = role_id("managers").await.unwrap();
    let grant = [("permission_keys", "user:admin_roles")];
    let reply = client
        .post(
            &format!("/admin/user/roles/{managers}/permissions"),
            &grant,
            admin,
        )
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    let managers_id = managers.to_string();
    let fields = [
        ("username", "rui"),
        ("email", "rui@example.com"),
        ("password", "rui-password"),
        ("confirm_password", "rui-password"),
        ("role_ids", managers_id.as_str()),
    ];
    let reply = client.post("/admin/user/users/new", &fields, admin).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    let rui = client.login("rui", "rui-password").await;
    let rui_id = query_i64("SELECT id FROM users WHERE username_key = 'rui'")
        .await
        .unwrap();
    changes();

    // The tier is neither shown, checked nor saved for rui, who sends a wrong value; the motto is.
    let reply = client.get("/admin/user/roles/new", &rui).await;
    assert_eq!(reply.status, Status::OK);
    assert!(!reply.body.contains("tier.level"), "{}", reply.body);
    let clerks = role_id("clerks").await.unwrap();
    let edit = format!("/admin/user/roles/{clerks}/edit");
    let reply = client.get(&edit, &rui).await;
    assert_eq!(reply.status, Status::OK);
    assert!(!reply.body.contains("tier.level"), "{}", reply.body);
    assert!(
        reply.body.contains(r#"name="motto.text""#),
        "{}",
        reply.body
    );
    let fields = [("label", "Clerks"), ("tier.level", "9"), ("motto.text", "")];
    let reply = client.post(&edit, &fields, &rui).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(tier(clerks).await, Some(4));
    assert_eq!(motto(clerks).await, None);
    assert_eq!(
        changes(),
        [format!(
            "{rui_id} roles {clerks} clerks update motto.text=\"Ready\"->null"
        )]
    );

    // The permission does not hide the columns: the record of the role shows the tier to rui.
    let reply = client
        .get(&format!("/admin/user/roles/{clerks}/view"), &rui)
        .await;
    assert_eq!(reply.status, Status::OK);
    assert!(
        reply.body.contains("<td>Tier</td><td>4</td>"),
        "{}",
        reply.body
    );

    // A column that appears only after the change is audited too. A repeated name keeps its last
    // value, as a hidden field before a checkbox needs.
    let fields = [
        ("label", "Clerks"),
        ("motto.text", "Ignored"),
        ("motto.text", "Again"),
    ];
    let reply = client.post(&edit, &fields, &rui).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(
        changes(),
        [format!(
            "{rui_id} roles {clerks} clerks update motto.text=null->\"Again\""
        )]
    );

    // A role rui creates gets the default tier: no row, audited with its default value.
    let fields = [
        ("machine_name", "interns"),
        ("label", "Interns"),
        ("tier.level", "5"),
    ];
    let reply = client.post("/admin/user/roles/new", &fields, &rui).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    let interns = role_id("interns").await.unwrap();
    assert_eq!(tier(interns).await, None);
    assert_eq!(
        changes(),
        [format!(
            "{rui_id} roles {interns} interns create machine_name=null->\"interns\" \
             label=null->\"Interns\" weight=null->0 tier.level=null->0"
        )]
    );
}

async fn columns_that_cannot_be_read_stop_the_role(client: &Client, admin: &str) {
    let fields = [("machine_name", "stuck"), ("label", "Stuck")];
    let reply = client.post("/admin/user/roles/new", &fields, admin).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    let stuck = role_id("stuck").await.unwrap();
    changes();
    let motto =
        |text: &str| format!("INSERT INTO role_mottos (role_id, text) VALUES ({stuck}, '{text}')");
    dbconn()
        .execute_unprepared(&motto("unreadable"))
        .await
        .unwrap();

    // Neither its edit form nor its record can be shown.
    let reply = client
        .get(&format!("/admin/user/roles/{stuck}/edit"), admin)
        .await;
    assert_eq!(reply.status, Status::INTERNAL_SERVER_ERROR);
    let reply = client
        .get(&format!("/admin/user/roles/{stuck}/view"), admin)
        .await;
    assert_eq!(reply.status, Status::INTERNAL_SERVER_ERROR);

    // Nor can its permissions change, nor can it be deleted: every write is audited.
    let grant = [("permission_keys", "user:view_profiles")];
    let reply = client
        .post(
            &format!("/admin/user/roles/{stuck}/permissions"),
            &grant,
            admin,
        )
        .await;
    assert_eq!(reply.status, Status::OK);
    assert!(
        reply.body.contains("An unexpected error occurred"),
        "{}",
        reply.body
    );
    let reply = client
        .post(&format!("/admin/user/roles/{stuck}/delete"), &[], admin)
        .await;
    assert_ne!(reply.status, Status::SEE_OTHER);
    assert_eq!(role_id("stuck").await, Some(stuck));
    assert_eq!(changes(), Vec::<String>::new());

    // Once the motto can be read, the role can be deleted.
    dbconn()
        .execute_unprepared(&format!("DELETE FROM role_mottos WHERE role_id = {stuck}"))
        .await
        .unwrap();
    let reply = client
        .post(&format!("/admin/user/roles/{stuck}/delete"), &[], admin)
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(role_id("stuck").await, None);
    changes();
}

async fn the_history_and_the_deletion_include_the_fields(client: &Client, admin: &str, by: i64) {
    let clerks = role_id("clerks").await.unwrap();

    // The history names the columns of the fields with their labels, or with their own names.
    let reply = client
        .get(&format!("/admin/user/roles/{clerks}/history"), admin)
        .await;
    assert_eq!(reply.status, Status::OK);
    assert!(
        reply.body.contains("<li>Tier: 3 -&gt; 4</li>"),
        "{}",
        reply.body
    );
    assert!(
        reply.body.contains("<li>motto.text: Ready -&gt; -</li>"),
        "{}",
        reply.body
    );

    // Deleting the role takes the rows of the fields with it, and audits what they had.
    let reply = client
        .post(&format!("/admin/user/roles/{clerks}/delete"), &[], admin)
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(tier(clerks).await, None);
    assert_eq!(
        changes(),
        [format!(
            "{by} roles {clerks} clerks delete machine_name=\"clerks\"->null \
             label=\"Clerks\"->null weight=0->null tier.level=4->null \
             motto.text=\"Again\"->null"
        )]
    );
}
