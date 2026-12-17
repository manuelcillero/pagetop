// Operations that read a row before changing it, while another connection is writing. SQLite locks
// the whole database to write, and a transaction that has already read cannot wait for the lock:
// it fails at once with `SQLITE_BUSY`. These operations open their transactions with
// `begin_write()` or `transaction_write()`, which take the lock before reading, so they wait for
// the other connection as any other write does. So do the transactions of an authentication
// provider.
//
// The other tests use an in-memory database with a single connection, where nothing runs at the
// same time: with more, each one would have its own database. This one writes its own configuration
// (`CONFIG_DIR`) with several connections to a database file, as an application has.

use pagetop::prelude::*;
use pagetop_seaorm::db::*;
use pagetop_user::prelude::*;
use pagetop_user::provider::*;

use std::sync::OnceLock;
use std::time::Duration;

// **< A directory provider >***********************************************************************

static HANDLE: OnceLock<ProviderHandle> = OnceLock::new();

fn handle() -> &'static ProviderHandle {
    HANDLE.get().expect("the provider is attached")
}

// Knows only "dora", and creates her account on her first login.
struct Directory;

#[async_trait]
impl AuthProvider for Directory {
    fn id(&self) -> &'static str {
        "directory"
    }

    fn label(&self) -> Lc {
        Lc::n("Directory")
    }

    fn attach(&self, handle: ProviderHandle) {
        assert!(HANDLE.set(handle).is_ok(), "attached only once");
    }

    async fn authenticate(&self, attempt: &LoginAttempt<'_>) -> ProviderOutcome {
        // A directory that does not answer in time.
        if attempt.identifier() == "dora" && attempt.password().expose() == "dora-slow" {
            tokio::time::sleep(Duration::from_millis(300)).await;
            return ProviderOutcome::Unavailable;
        }
        if attempt.identifier() != "dora" || attempt.password().expose() != "dora-dir" {
            return ProviderOutcome::NotFound;
        }
        match handle().find_user("directory:dora").await {
            Ok(Some(user)) => return ProviderOutcome::Authenticated { user_id: user.id() },
            Ok(None) => {}
            Err(_) => return ProviderOutcome::Unavailable,
        }
        let data = ExternalUserData::new("dora", "dora@example.com");
        let Ok(account) = handle().begin_create("dora", "directory:dora", data).await else {
            return ProviderOutcome::Rejected(RejectReason::Conflict);
        };
        let user_id = account.user_id();
        if account.commit().await.is_err() {
            return ProviderOutcome::Rejected(RejectReason::Conflict);
        }
        ProviderOutcome::Authenticated { user_id }
    }

    async fn reauthenticate(&self, _user: &UserRef, _password: &util::SecretStr) -> ReauthOutcome {
        ReauthOutcome::Unavailable
    }
}

static DIRECTORY: Directory = Directory;

fn declare_providers(providers: &mut AuthProviders) {
    providers.add(&DIRECTORY);
}

// **< The test application >***********************************************************************

struct TestApp;

impl Extension for TestApp {
    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![&pagetop_user::User]
    }

    fn actions(&self) -> Vec<ActionBox> {
        actions![DeclareAuthProviders::new(declare_providers)]
    }

    fn configure_router(&self, routes: Routes) -> Routes {
        routes.public_route("/test/value", web::post(keep_value))
    }
}

#[derive(serde::Deserialize)]
struct Entry {
    key: String,
    value: i32,
}

// Keeps a value in the session, and returns "ok" or the error.
async fn keep_value(request: HttpRequest, web::Form(entry): web::Form<Entry>) -> String {
    let result = pagetop_user::session::set_value(&request, &entry.key, entry.value).await;
    result.map_or_else(|err| err.to_string(), |()| "ok".to_owned())
}

type Status = web::http::StatusCode;

struct Reply {
    status: Status,
    body: String,
}

struct Client {
    app: Router,
}

impl Client {
    async fn post(&self, uri: &str, fields: &str, session: Option<&str>) -> Reply {
        let mut request = web::test::TestRequest::post().uri(uri).form(fields);
        if let Some(cookie) = session {
            request = request.header("cookie", cookie);
        }
        let response = web::test::send_request(&self.app, request.to_request()).await;
        let status = response.status();
        let body = web::test::read_body_text(response).await;
        Reply { status, body }
    }

    async fn try_login(&self, username: &str, password: &str) -> (Reply, Option<String>) {
        let fields = form(&[("username", username), ("password", password)]);
        let request = web::test::TestRequest::post()
            .uri("/user/login")
            .form(&fields);
        let response = web::test::send_request(&self.app, request.to_request()).await;
        let status = response.status();
        let session = response
            .headers()
            .get("set-cookie")
            .and_then(|value| value.to_str().ok())
            .and_then(|cookie| cookie.split(';').next())
            .filter(|pair| status == Status::SEE_OTHER && !pair.ends_with('='))
            .map(str::to_owned);
        let body = web::test::read_body_text(response).await;
        (Reply { status, body }, session)
    }
}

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

async fn query_i64(sql: &str) -> i64 {
    let statement = sea_orm::Statement::from_string(DbBackend::Sqlite, sql);
    let row = dbconn()
        .query_one(statement)
        .await
        .unwrap()
        .expect("one row");
    row.try_get_by_index::<i64>(0).unwrap()
}

// Runs `operation` while `other` is writing, and ends that write a moment later: the operation has
// to wait for it, not fail.
async fn while_another_writes<T>(
    other: &DatabaseConnection,
    operation: impl Future<Output = T>,
) -> T {
    let writing = other.begin().await.unwrap();
    writing
        .execute_unprepared("UPDATE sessions SET user_id = user_id WHERE 0")
        .await
        .unwrap();
    let (result, ()) = tokio::join!(operation, async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        writing.commit().await.unwrap();
    });
    result
}

#[pagetop::test]
async fn writes_wait_for_another_connection() {
    let dir = std::env::temp_dir().join(format!("pagetop-user-writes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let database = dir.join("users.sqlite");
    let settings = format!(
        r#"
[app]
language = "en-US"

[database]
db_type       = "sqlite"
db_name       = '{}?mode=rwc'
max_pool_size = 4

[mail]
transport = "memory"
from      = "PageTop Tests <tests@example.com>"
base_url  = "https://example.com/"

[user.password]
argon2_m_cost = 64
argon2_t_cost = 1

[user.login]
sources = ["directory", "local"]

[user.seed]
admin_username = "admin"
admin_email    = "admin@example.com"
admin_password = "admin-password"
"#,
        database.display()
    );
    std::fs::write(dir.join("common.toml"), settings).unwrap();
    // SAFETY: the only test of this binary sets it before reading any setting.
    unsafe { std::env::set_var("CONFIG_DIR", &dir) };
    let client = Client {
        app: Application::prepare(&TestApp).await.test(),
    };
    let other = sea_orm::Database::connect(format!("sqlite://{}?mode=rwc", database.display()))
        .await
        .unwrap();

    // A login is counted in the account before checking the password, and a wrong one stays as a
    // failure.
    let (reply, _) = while_another_writes(&other, client.try_login("admin", "wrong")).await;
    assert!(
        reply.body.contains("Invalid username or password"),
        "{}",
        reply.body
    );
    let failed = "SELECT failed_login_count FROM users WHERE username_key = 'admin'";
    assert_eq!(query_i64(failed).await, 1);
    let (reply, admin) =
        while_another_writes(&other, client.try_login("admin", "admin-password")).await;
    let admin = admin.unwrap_or_else(|| panic!("{}", reply.body));
    assert_eq!(query_i64(failed).await, 0);

    // Blocking an account first locks the active administrators; activating it, only the account.
    let fields = form(&[
        ("username", "ana"),
        ("email", "ana@example.com"),
        ("password", "ana-password"),
        ("confirm_password", "ana-password"),
    ]);
    let reply = client
        .post("/admin/user/users/new", &fields, Some(&admin))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    let ana = query_i64("SELECT id FROM users WHERE username_key = 'ana'").await;
    let status = format!("/admin/user/users/{ana}/status");
    for value in ["blocked", "active"] {
        let fields = format!("status={value}");
        let change = client.post(&status, &fields, Some(&admin));
        let reply = while_another_writes(&other, change).await;
        assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    }
    let active = format!("SELECT status FROM users WHERE id = {ana}");
    assert_eq!(
        query_i64(&active).await,
        i64::from(account::Status::Active.as_i16())
    );

    // A role is locked before changing it.
    let fields = form(&[("machine_name", "editors"), ("label", "Editors")]);
    let reply = client
        .post("/admin/user/roles/new", &fields, Some(&admin))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    let role = query_i64("SELECT id FROM roles WHERE machine_name = 'editors'").await;
    let permissions = form(&[("permission_keys", "user:view_profiles")]);
    let uri = format!("/admin/user/roles/{role}/permissions");
    let reply = while_another_writes(&other, client.post(&uri, &permissions, Some(&admin))).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    let granted = format!("SELECT COUNT(*) FROM role_permissions WHERE role_id = {role}");
    assert_eq!(query_i64(&granted).await, 1);

    // A provider creates an account in a transaction that starts with a write, and changes or links
    // one in a transaction that reads it first.
    let (reply, session) = while_another_writes(&other, client.try_login("dora", "dora-dir")).await;
    assert!(session.is_some(), "{}", reply.body);
    let dora = handle().find_user("directory:dora").await.unwrap();
    let dora = dora.expect("created by the provider").id();
    let change = async {
        let mut account = handle().begin(dora, None).await?;
        let update = ExternalUserUpdate::new().with_display_name(Some("Dora".to_owned()));
        account.update_user(update).await?;
        account.commit().await
    };
    while_another_writes(&other, change).await.unwrap();
    let name = format!("SELECT COUNT(*) FROM users WHERE id = {dora} AND display_name = 'Dora'");
    assert_eq!(query_i64(&name).await, 1);

    // A login that could not check the password is withdrawn, also if it is interrupted (e.g. the
    // connection is closed) while it waits to be withdrawn: the withdrawal goes on alone.
    let interrupted = tokio::time::timeout(
        Duration::from_millis(600),
        client.try_login("dora", "dora-slow"),
    );
    let (result, writing) = tokio::join!(interrupted, async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let writing = other.begin().await.unwrap();
        writing
            .execute_unprepared("UPDATE sessions SET user_id = user_id WHERE 0")
            .await
            .unwrap();
        writing
    });
    assert!(result.is_err(), "interrupted while it is withdrawn");
    let counted = format!("SELECT failed_login_count FROM users WHERE id = {dora}");
    assert_eq!(query_i64(&counted).await, 1);
    writing.commit().await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(query_i64(&counted).await, 0);

    let fields = form(&[
        ("username", "lena"),
        ("email", "lena@example.com"),
        ("provider", "directory"),
    ]);
    let reply = client
        .post("/admin/user/users/new", &fields, Some(&admin))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    let pending = handle().find_pending("lena").await.unwrap();
    let lena = pending.first().expect("allowed to link").id();
    let link = async {
        let account = handle()
            .begin_link(lena, &["lena"], "lena", "directory:lena")
            .await?;
        account.commit().await
    };
    while_another_writes(&other, link).await.unwrap();
    let linked = handle().find_user("directory:lena").await.unwrap();
    assert_eq!(linked.map(|user| user.id()), Some(lena));

    // The row of a session is locked before reading its data: two values kept at the same time in
    // the same session are both there, also while another connection is writing.
    let (first, second) = tokio::join!(
        client.post("/test/value", "key=test.a&value=1", Some(&admin)),
        client.post("/test/value", "key=test.b&value=2", Some(&admin)),
    );
    assert_eq!((first.body.as_str(), second.body.as_str()), ("ok", "ok"));
    let keep = client.post("/test/value", "key=test.c&value=3", Some(&admin));
    assert_eq!(while_another_writes(&other, keep).await.body, "ok");
    let kept = r#"SELECT COUNT(*) FROM sessions
                  WHERE data = '{"test.a":1,"test.b":2,"test.c":3}'"#;
    assert_eq!(query_i64(kept).await, 1);

    drop(other);
    let _ = std::fs::remove_dir_all(&dir);
}
