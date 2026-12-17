// Login flows with an authentication provider, against a real database. `CONFIG_DIR` points to
// `tests/providers/`, whose `common.toml` sets `[user.login] sources = ["fake", "local"]`: a fake
// directory provider checked before the local passwords.
//
// Every scenario shares the same database, so they run one after another in a single test, as in
// `tests/flows.rs`, with an auditor that keeps in memory the changes that reach it.

use pagetop::prelude::*;
use pagetop_mail::outbox::{self, SentEmail};
use pagetop_seaorm::db::*;
use pagetop_user::actions::{AfterSessionResolved, AfterUserStatusChanged, RoleRecord, UserRecord};
use pagetop_user::password::confirm_password;
use pagetop_user::prelude::*;
use pagetop_user::provider::*;

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

// **< The fake provider >**************************************************************************

// People in the fake directory: username, email and password.
const PEOPLE: &[(&str, &str, &str)] = &[
    ("dora", "dora@example.com", "dora-dir"),
    ("eva", "eva@example.com", "eva-dir"),
    ("rejected", "rejected@example.com", "rejected-dir"),
    ("admin", "admin@example.com", "admin-dir"),
    ("released", "released@example.com", "released-dir"),
    ("fran", "fran@example.com", "fran-dir"),
    ("gema", "gema@example.com", "gema-dir"),
    ("iker", "iker@example.com", "iker-dir"),
];

static HANDLE: OnceLock<ProviderHandle> = OnceLock::new();
// Calls to `authenticate()` and `reauthenticate()`, to check what never reaches the provider.
static CALLS: AtomicUsize = AtomicUsize::new(0);
// Simulates a provider that does not answer.
static DOWN: AtomicBool = AtomicBool::new(false);
// Simulates a provider that takes too long to check a password again.
static SLOW: AtomicBool = AtomicBool::new(false);
// Simulates a provider that checks the password even when the attempt cannot be counted in its
// account.
static CARELESS: AtomicBool = AtomicBool::new(false);

// Domain of the aliases, like the principal names of a directory: "<username>@corp.example" is
// known to the provider, but it is neither the name nor the email of any account.
const ALIAS_DOMAIN: &str = "@corp.example";
// Role managed by the provider (0 = none yet).
static STAFF: AtomicI32 = AtomicI32::new(0);
// Status changes announced by `AfterUserStatusChanged`.
static STATUS_CHANGES: Mutex<Vec<(i32, account::Status, account::Status)>> = Mutex::new(Vec::new());

fn person(identifier: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    let identifier = identifier.to_lowercase();
    let alias = identifier.strip_suffix(ALIAS_DOMAIN);
    PEOPLE.iter().find(|(username, email, _)| {
        *username == identifier || *email == identifier || alias == Some(*username)
    })
}

fn handle() -> &'static ProviderHandle {
    HANDLE.get().expect("the fake provider is attached")
}

struct Fake;

#[async_trait]
impl AuthProvider for Fake {
    fn id(&self) -> &'static str {
        "fake"
    }

    fn label(&self) -> Lc {
        Lc::n("Fake directory")
    }

    fn attach(&self, handle: ProviderHandle) {
        assert!(HANDLE.set(handle).is_ok(), "attached only once");
    }

    async fn releases(&self, user: &UserRef) -> bool {
        user.username() == "released"
    }

    async fn authenticate(&self, attempt: &LoginAttempt<'_>) -> ProviderOutcome {
        CALLS.fetch_add(1, Ordering::SeqCst);
        if DOWN.load(Ordering::SeqCst) {
            return ProviderOutcome::Unavailable;
        }
        let Some((username, email, password)) = person(attempt.identifier()) else {
            return ProviderOutcome::NotFound;
        };
        let key = format!("fake:{username}");
        let Ok(linked) = handle().find_user(&key).await else {
            return ProviderOutcome::Unavailable;
        };
        // Known by an alias: the attempt is counted in the account before checking the password.
        if let Some(user) = &linked
            && attempt.local().is_none()
            && attempt.count_against(user.id()).await.is_err()
            && !CARELESS.load(Ordering::SeqCst)
        {
            return ProviderOutcome::NotFound;
        }
        if attempt.password().expose() != *password {
            return ProviderOutcome::InvalidCredentials;
        }
        if *username == "rejected" {
            return ProviderOutcome::Rejected(RejectReason::Disallowed);
        }
        // The account, linked or created, and its managed role, in a single transaction.
        let account = match linked {
            Some(user) => handle().begin(user.id(), None).await,
            None => {
                let pending = handle().find_pending(username).await.unwrap_or_default();
                if let [user] = pending.as_slice() {
                    handle()
                        .begin_link(user.id(), &[username], username, &key)
                        .await
                } else if attempt.local().is_some() {
                    return ProviderOutcome::Rejected(RejectReason::Conflict);
                } else {
                    let data = ExternalUserData::new(*username, *email).with_email_verified(true);
                    handle().begin_create(username, &key, data).await
                }
            }
        };
        let Ok(mut account) = account else {
            return ProviderOutcome::Rejected(RejectReason::Conflict);
        };
        let staff = STAFF.load(Ordering::SeqCst);
        if staff > 0 {
            account.grant_roles(&[staff]).await.unwrap();
        }
        let user_id = account.user_id();
        if account.commit().await.is_err() {
            return ProviderOutcome::Rejected(RejectReason::Conflict);
        }
        ProviderOutcome::Authenticated { user_id }
    }

    async fn reauthenticate(&self, user: &UserRef, password: &util::SecretStr) -> ReauthOutcome {
        CALLS.fetch_add(1, Ordering::SeqCst);
        if DOWN.load(Ordering::SeqCst) {
            return ReauthOutcome::Unavailable;
        }
        if SLOW.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_secs(10)).await;
        }
        match person(user.username()) {
            Some((_, _, expected)) if password.expose() == *expected => ReauthOutcome::Valid,
            _ => ReauthOutcome::Invalid,
        }
    }

    async fn account_policy(&self, user: &UserRef) -> Option<AccountPolicy> {
        // A released account is treated as local.
        if self.releases(user).await {
            return None;
        }
        let staff = STAFF.load(Ordering::SeqCst);
        Some(
            AccountPolicy::new(Lc::n("Fake directory"))
                .with_password(FieldPolicy::ReadOnly)
                .with_email(FieldPolicy::ReadOnly)
                .with_managed_fields(vec![UserField::DisplayName])
                .with_managed_roles(if staff > 0 { vec![staff] } else { vec![] })
                .with_password_reset(ResetPolicy::Forbidden {
                    help_link: HelpLink::new("https://help.example.com/password", Lc::none()),
                }),
        )
    }

    fn allows_remember(&self) -> bool {
        false
    }

    fn login_hints(&self) -> Option<LoginHints> {
        Some(LoginHints::default().with_note(Lc::n("Use your network account.")))
    }
}

static FAKE: Fake = Fake;

// **< The test application >***********************************************************************

fn declare_providers(providers: &mut AuthProviders) {
    providers.add(&FAKE);
}

fn redirect_dora(request: &HttpRequest, account: &Account) -> Option<Response> {
    (request.path() == "/user/redirect-me" && account.username() == "dora")
        .then(|| Redirect::see_other("/user"))
}

fn record_status_change(user_id: i32, before: account::Status, after: account::Status) {
    STATUS_CHANGES
        .lock()
        .unwrap()
        .push((user_id, before, after));
}

fn fake_user_panel(parts: &mut action::record::RecordParts, user: &UserRecord) {
    let user_id = user.id();
    parts.add_content(Html::with(move |_| {
        html! { p class="fake-panel" { "Fake panel of " (user_id) } }
    }));
    parts.add_action(Html::with(move |_| {
        html! { a class="fake-button" { "Fake button of " (user_id) } }
    }));
}

fn fake_role_panel(parts: &mut action::record::RecordParts, role: &RoleRecord) {
    let role_id = role.id();
    parts.add_content(Html::with(move |_| {
        html! { p class="fake-panel" { "Fake panel of role " (role_id) } }
    }));
    parts.add_action(Html::with(move |_| {
        html! { a class="fake-button" { "Fake button of role " (role_id) } }
    }));
}

struct TestApp;

#[async_trait]
impl Extension for TestApp {
    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![&pagetop_user::User]
    }

    fn actions(&self) -> Vec<ActionBox> {
        actions![
            DeclareAuthProviders::new(declare_providers),
            AfterSessionResolved::new(redirect_dora),
            AfterUserStatusChanged::new(record_status_change),
            action::record::ExtendRecord::<UserRecord>::new(fake_user_panel),
            action::record::ExtendRecord::<RoleRecord>::new(fake_role_panel),
            audit::DeclareAuditors::new(declare_auditors),
        ]
    }
}

// **< The auditor >********************************************************************************

// Changes received, one line per record: "<user> <entity> <id> <code> <action>", and then
// " <column>=<before>-><after>" for each column, with the values in JSON.
static CHANGES: Mutex<Vec<String>> = Mutex::new(Vec::new());
// Makes the auditor fail, as an unavailable audit trail would.
static FAIL: AtomicBool = AtomicBool::new(false);

struct MemoryAuditor;

#[async_trait]
impl audit::Auditor for MemoryAuditor {
    async fn audit(&self, _txn: &DatabaseTransaction, set: &audit::ChangeSet) -> Result<(), DbErr> {
        if FAIL.load(Ordering::SeqCst) {
            return Err(DbErr::Custom("audit trail unavailable".to_owned()));
        }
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
        }
        Ok(())
    }
}

fn declare_auditors(bag: &mut audit::AuditorBag) {
    bag.add(&MemoryAuditor);
}

// The changes received since the last call, with every instant replaced by "<at>".
fn changes() -> Vec<String> {
    let lines = std::mem::take(&mut *CHANGES.lock().unwrap());
    lines.iter().map(|line| without_instants(line)).collect()
}

// The line with every instant ("2026-12-04T10:00:00.123456Z") replaced by "<at>".
fn without_instants(line: &str) -> String {
    let is_instant = |bytes: &[u8]| {
        bytes.len() == 27
            && bytes.iter().enumerate().all(|(i, b)| match i {
                4 | 7 => *b == b'-',
                10 => *b == b'T',
                13 | 16 => *b == b':',
                19 => *b == b'.',
                26 => *b == b'Z',
                _ => b.is_ascii_digit(),
            })
    };
    let mut text = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        if rest.len() >= 27 && is_instant(&rest.as_bytes()[..27]) {
            text.push_str("<at>");
            rest = &rest[27..];
        } else {
            text.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    text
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
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
    }

    fn session_cookie(&self) -> Option<String> {
        let pair = self.header("set-cookie").split(';').next()?;
        (!pair.ends_with('=')).then(|| pair.to_owned())
    }
}

struct Client {
    app: Router,
}

impl Client {
    async fn send(&self, request: web::test::TestRequest, session: Option<&str>) -> Reply {
        let request = match session {
            Some(cookie) => request.header("cookie", cookie),
            None => request,
        };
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

    async fn get(&self, uri: &str, session: Option<&str>) -> Reply {
        self.send(web::test::TestRequest::get().uri(uri), session)
            .await
    }

    async fn post(&self, uri: &str, fields: &str, session: Option<&str>) -> Reply {
        let request = web::test::TestRequest::post().uri(uri).form(fields);
        self.send(request, session).await
    }

    async fn try_login(&self, username: &str, password: &str) -> Reply {
        let fields = form(&[
            ("username", username),
            ("password", password),
            ("remember", "true"),
        ]);
        self.post("/user/login", &fields, None).await
    }

    async fn login(&self, username: &str, password: &str) -> Option<String> {
        let reply = self.try_login(username, password).await;
        match reply.status {
            Status::SEE_OTHER => Some(reply.session_cookie().expect("login sets the cookie")),
            Status::OK => None,
            status => panic!("unexpected login status {status}"),
        }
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

async fn mail_to(address: &str) -> SentEmail {
    for _ in 0..200 {
        let mut sent = outbox::take_to(address);
        if !sent.is_empty() {
            assert_eq!(sent.len(), 1, "expected exactly one email for {address}");
            return sent.remove(0);
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("no email sent to {address}");
}

async fn query_i64(sql: &str, column: &str) -> Option<i64> {
    let row = dbconn()
        .query_one(sea_orm::Statement::from_string(
            DbBackend::Sqlite,
            sql.to_owned(),
        ))
        .await
        .unwrap()?;
    Some(row.try_get::<i64>("", column).unwrap())
}

// Makes every write that fires `event` ("BEFORE DELETE ON sessions"...) fail until `resume()`, as
// a lost connection or a broken constraint would.
async fn interrupt(event: &str) {
    dbconn()
        .execute_unprepared(&format!(
            "CREATE TRIGGER interrupt {event} BEGIN SELECT RAISE(ABORT, 'interrupted'); END"
        ))
        .await
        .unwrap();
}

async fn resume() {
    dbconn()
        .execute_unprepared("DROP TRIGGER interrupt")
        .await
        .unwrap();
}

// Runs `step` in a transaction of the fake provider on the account `user_id`, decided by `by`, and
// commits it.
async fn change(
    user_id: i32,
    by: Option<i32>,
    step: impl AsyncFnOnce(&mut AccountTransaction) -> Result<(), AuthError>,
) -> Result<(), AuthError> {
    let mut account = handle().begin(user_id, by).await?;
    step(&mut account).await?;
    account.commit().await
}

async fn user_id(username: &str) -> i32 {
    let sql = format!("SELECT id FROM users WHERE username_key = '{username}'");
    i32::try_from(query_i64(&sql, "id").await.expect("user exists")).unwrap()
}

async fn failed_logins(username: &str) -> i64 {
    let sql = format!("SELECT failed_login_count FROM users WHERE username_key = '{username}'");
    query_i64(&sql, "failed_login_count").await.unwrap()
}

// **< Scenarios >**********************************************************************************

#[pagetop::test]
async fn provider_flows() {
    // SAFETY: the only test of this binary sets it before reading any setting.
    unsafe {
        std::env::set_var(
            "CONFIG_DIR",
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/providers"),
        );
    }
    let client = Client {
        app: Application::prepare(&TestApp).await.test(),
    };
    let admin = client.login("admin", "admin-password").await.unwrap();

    directory_people_get_a_linked_account(&client).await;
    rejections_are_only_revealed_with_the_right_password(&client).await;
    existing_local_accounts_are_never_taken_over(&client, &admin).await;
    an_unavailable_provider_answers_the_same_with_or_without_account(&client).await;
    failed_identifiers_stop_reaching_the_provider(&client).await;
    oversized_or_invalid_input_never_reaches_the_provider(&client).await;
    pages_follow_the_account_policy(&client).await;
    password_resets_send_a_notice_instead_of_a_link(&client).await;
    signing_code_notices_lead_to_the_provider(&client).await;
    passwords_are_confirmed_by_whoever_checks_them(&client).await;
    aliases_count_in_their_account(&client).await;
    the_handle_only_acts_on_its_own_accounts().await;
    display_names_are_stored_as_the_forms_store_them().await;
    managed_roles_survive_the_administration_form(&client, &admin).await;
    interrupted_changes_leave_nothing_half_done(&client).await;
    provider_data_goes_with_the_account_changes(&client).await;
    actions_reach_other_extensions(&client, &admin).await;
    unlinking_closes_the_sessions(&client).await;
    released_accounts_are_local_until_taken_back(&client).await;
    provider_changes_are_audited_as_the_system(&client, &admin).await;
}

async fn directory_people_get_a_linked_account(client: &Client) {
    let reply = client.try_login("dora", "dora-dir").await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    // "Remember me" was asked for, but the provider does not allow it: a browser session cookie.
    assert!(!reply.header("set-cookie").contains("Max-Age"));
    let session = reply.session_cookie().unwrap();
    assert_eq!(client.get("/user", Some(&session)).await.status, Status::OK);

    // A wrong password counts once on the account, not once per source.
    assert_eq!(client.login("dora", "wrong").await, None);
    assert_eq!(failed_logins("dora").await, 1);
    // The right one resets the count.
    assert!(client.login("dora@example.com", "dora-dir").await.is_some());
    assert_eq!(failed_logins("dora").await, 0);

    // The login form shows the provider's note.
    let page = client.get("/user/login", None).await;
    assert!(page.body.contains("Use your network account."));
    // "local" allows "remember me", so the box is still offered.
    assert!(page.body.contains("name=\"remember\""));
}

async fn rejections_are_only_revealed_with_the_right_password(client: &Client) {
    let wrong = client.try_login("rejected", "wrong").await;
    assert!(wrong.body.contains("Invalid username or password"));
    let right = client.try_login("rejected", "rejected-dir").await;
    assert!(
        right
            .body
            .contains("Your account has no access to this application.")
    );
}

async fn existing_local_accounts_are_never_taken_over(client: &Client, admin: &str) {
    // The local administrator is also in the directory: the directory password does not get in.
    let reply = client.try_login("admin", "admin-dir").await;
    assert!(reply.body.contains("You cannot sign in with this account."));
    assert!(client.login("admin", "admin-password").await.is_some());

    // A local account with a name in the directory.
    let fields = form(&[
        ("username", "eva"),
        ("email", "eva@example.com"),
        ("password", "eva-local"),
        ("confirm_password", "eva-local"),
    ]);
    let reply = client
        .post("/admin/user/users/new", &fields, Some(admin))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    let eva = user_id("eva").await;
    let local = client.login("eva", "eva-local").await.unwrap();
    let reply = client.try_login("eva", "eva-dir").await;
    assert!(reply.body.contains("You cannot sign in with this account."));

    // Once an administrator allows it, the directory links it: the local password and every open
    // session stop working.
    let link = format!("/admin/user/users/{eva}/identity");
    let reply = client
        .post(&link, "provider=fake&op=allow", Some(admin))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert!(client.login("eva", "eva-dir").await.is_some());
    assert_eq!(client.login("eva", "eva-local").await, None);
    assert_eq!(
        client.get("/user", Some(&local)).await.status,
        Status::SEE_OTHER
    );

    // Never for an administrator.
    let admin_id = user_id("admin").await;
    let link = format!("/admin/user/users/{admin_id}/identity");
    let reply = client
        .post(&link, "provider=fake&op=allow", Some(admin))
        .await;
    assert!(
        reply
            .body
            .contains("An administrator account cannot be linked")
    );
}

async fn an_unavailable_provider_answers_the_same_with_or_without_account(client: &Client) {
    DOWN.store(true, Ordering::SeqCst);
    let unavailable = "Your password cannot be checked right now.";
    assert!(
        client
            .try_login("nobody", "x")
            .await
            .body
            .contains(unavailable)
    );
    assert!(
        client
            .try_login("admin", "wrong")
            .await
            .body
            .contains(unavailable)
    );
    // Local accounts still get in with "local" in the sources.
    assert!(client.login("admin", "admin-password").await.is_some());

    // Attempts that could not be checked lock nobody out: neither the account nor its identifier.
    for _ in 0..4 {
        assert!(
            client
                .try_login("dora", "dora-dir")
                .await
                .body
                .contains(unavailable)
        );
    }
    assert_eq!(failed_logins("dora").await, 0);
    DOWN.store(false, Ordering::SeqCst);
    assert!(client.login("dora", "dora-dir").await.is_some());
}

async fn failed_identifiers_stop_reaching_the_provider(client: &Client) {
    let before = CALLS.load(Ordering::SeqCst);
    for _ in 0..3 {
        assert_eq!(client.login("mallory", "guess").await, None);
    }
    let reply = client.try_login("mallory", "guess").await;
    assert!(reply.body.contains("Too many requests"));
    assert_eq!(CALLS.load(Ordering::SeqCst), before + 3);
}

async fn oversized_or_invalid_input_never_reaches_the_provider(client: &Client) {
    let before = CALLS.load(Ordering::SeqCst);
    assert_eq!(client.login("dora\u{7}", "dora-dir").await, None);
    assert_eq!(client.login(&"d".repeat(256), "dora-dir").await, None);
    assert_eq!(client.login("dora", &"p".repeat(1025)).await, None);
    assert_eq!(CALLS.load(Ordering::SeqCst), before);

    // Nor does a password confirmed again in an open session, as to create a signing code.
    let dora = client.login("dora", "dora-dir").await.unwrap();
    let before = CALLS.load(Ordering::SeqCst);
    let long = "p".repeat(1025);
    let fields = form(&[
        ("current_password", long.as_str()),
        ("new_code", "AB12"),
        ("confirm_code", "AB12"),
    ]);
    let reply = client.post("/user/signing", &fields, Some(&dora)).await;
    assert!(
        reply.body.contains("The current password is incorrect."),
        "{}",
        reply.body
    );
    assert_eq!(CALLS.load(Ordering::SeqCst), before);
}

async fn pages_follow_the_account_policy(client: &Client) {
    let dora = client.login("dora", "dora-dir").await.unwrap();
    let managed = "Your account is managed by Fake directory";

    let profile = client.get("/user", Some(&dora)).await;
    assert!(profile.body.contains(managed));
    assert!(!profile.body.contains("href=\"/user/password\""));
    assert!(!profile.body.contains("href=\"/user/email\""));

    for path in ["/user/password", "/user/email"] {
        let page = client.get(path, Some(&dora)).await;
        assert!(page.body.contains(managed), "GET {path}");
        assert!(!page.body.contains("current_password"), "GET {path}");
    }
    let fields = form(&[
        ("current_password", "dora-dir"),
        ("password", "local-password"),
        ("confirm_password", "local-password"),
    ]);
    let page = client.post("/user/password", &fields, Some(&dora)).await;
    assert!(page.body.contains(managed));
    assert_eq!(client.login("dora", "local-password").await, None);
}

async fn password_resets_send_a_notice_instead_of_a_link(client: &Client) {
    let reply = client
        .post("/user/password/reset", "email=dora%40example.com", None)
        .await;
    assert_eq!(reply.status, Status::OK);
    let notice = mail_to("dora@example.com").await;
    let links = notice.links();
    assert!(
        links
            .iter()
            .any(|link| link == "https://help.example.com/password")
    );
    assert!(
        !links
            .iter()
            .any(|link| link.contains("/user/password/reset/"))
    );
}

// A new signing code is told to the account, as in a local one, but its password cannot be reset
// here: the notice names the provider, carries its help link instead of the reset one and, as in
// a local account, asks to change the code afterwards.
async fn signing_code_notices_lead_to_the_provider(client: &Client) {
    let dora = client.login("dora", "dora-dir").await.unwrap();
    let fields = form(&[
        ("current_password", "dora-dir"),
        ("new_code", "AB12"),
        ("confirm_code", "AB12"),
    ]);
    let reply = client.post("/user/signing", &fields, Some(&dora)).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    let notice = mail_to("dora@example.com").await;
    let subject = notice.email().subject();
    assert!(subject.starts_with("New signing code for "), "{subject}");
    let links = notice.links();
    assert_eq!(links, ["https://help.example.com/password"]);
    let html = notice.email().html().unwrap();
    for text in [
        "change it as soon as possible in Fake directory",
        "then change the signing code from your profile",
        "How to change my password",
    ] {
        assert!(html.as_str().contains(text), "{text}: {}", html.as_str());
    }
}

async fn passwords_are_confirmed_by_whoever_checks_them(client: &Client) {
    let secret = util::SecretStr::new;
    // A local account, with its local password.
    let admin = user_id("admin").await;
    assert!(
        confirm_password(admin, &secret("admin-password"))
            .await
            .is_ok()
    );
    assert!(matches!(
        confirm_password(admin, &secret("admin-dir")).await,
        Err(AuthError::InvalidCredentials)
    ));
    assert_eq!(failed_logins("admin").await, 1);
    assert!(client.login("admin", "admin-password").await.is_some());

    // An account of the provider, with the password of the provider (signing in first resets the
    // failures of other scenarios).
    assert!(client.login("dora", "dora-dir").await.is_some());
    let dora = user_id("dora").await;
    assert!(confirm_password(dora, &secret("dora-dir")).await.is_ok());
    assert!(matches!(
        confirm_password(dora, &secret("wrong")).await,
        Err(AuthError::InvalidCredentials)
    ));
    assert_eq!(failed_logins("dora").await, 1);
    // If the provider does not answer, nothing is checked and nothing counts.
    DOWN.store(true, Ordering::SeqCst);
    assert!(matches!(
        confirm_password(dora, &secret("wrong")).await,
        Err(AuthError::ExternalUnavailable)
    ));
    DOWN.store(false, Ordering::SeqCst);
    assert_eq!(failed_logins("dora").await, 1);
    // An attempt interrupted halfway (e.g. the connection is closed) is withdrawn in the
    // background.
    SLOW.store(true, Ordering::SeqCst);
    let wrong = secret("wrong");
    let attempt = tokio::time::timeout(Duration::from_millis(300), confirm_password(dora, &wrong));
    assert!(attempt.await.is_err());
    SLOW.store(false, Ordering::SeqCst);
    for _ in 0..100 {
        if failed_logins("dora").await == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(failed_logins("dora").await, 1);

    // Only an active account confirms, and that it is not is only told with the right password.
    change(dora, None, async |account| {
        account.set_status(account::Status::Blocked).await
    })
    .await
    .unwrap();
    assert!(matches!(
        confirm_password(dora, &secret("dora-dir")).await,
        Err(AuthError::AccountBlocked)
    ));
    assert!(matches!(
        confirm_password(dora, &secret("wrong")).await,
        Err(AuthError::InvalidCredentials)
    ));
    change(dora, None, async |account| {
        account.set_status(account::Status::Active).await
    })
    .await
    .unwrap();
    assert!(client.login("dora", "dora-dir").await.is_some());
    assert_eq!(failed_logins("dora").await, 0);

    // With the maximum already counted by attempts in progress, not even the right password is
    // checked, here or at sign-in, and nothing changes.
    let max = pagetop_user::config::SETTINGS.max_failed_logins;
    let in_progress = format!(
        "UPDATE users SET failed_login_count = {max}, \
         failed_login_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = {dora}"
    );
    dbconn().execute_unprepared(&in_progress).await.unwrap();
    assert!(matches!(
        confirm_password(dora, &secret("dora-dir")).await,
        Err(AuthError::AccountLocked)
    ));
    assert_eq!(client.login("dora", "dora-dir").await, None);
    assert_eq!(failed_logins("dora").await, i64::from(max));
    let reset = format!(
        "UPDATE users SET failed_login_count = 0, failed_login_at = NULL WHERE id = {dora}"
    );
    dbconn().execute_unprepared(&reset).await.unwrap();
    assert!(client.login("dora", "dora-dir").await.is_some());
}

async fn aliases_count_in_their_account(client: &Client) {
    let alias = "dora@corp.example";
    let dora = user_id("dora").await;
    // A wrong password through an alias counts once, on the account of the person, and the right
    // one signs in and resets the count.
    assert_eq!(client.login(alias, "wrong").await, None);
    assert_eq!(failed_logins("dora").await, 1);
    assert!(client.login(alias, "dora-dir").await.is_some());
    assert_eq!(failed_logins("dora").await, 0);

    // With the maximum already counted, the alias gets the same answer with or without the right
    // password, also from a provider that checks it anyway, and nothing changes.
    let max = pagetop_user::config::SETTINGS.max_failed_logins;
    let in_progress = format!(
        "UPDATE users SET failed_login_count = {max}, \
         failed_login_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = {dora}"
    );
    dbconn().execute_unprepared(&in_progress).await.unwrap();
    let locked = "Too many failed attempts";
    assert!(
        client
            .try_login(alias, "dora-dir")
            .await
            .body
            .contains(locked)
    );
    assert!(client.try_login(alias, "wrong").await.body.contains(locked));
    CARELESS.store(true, Ordering::SeqCst);
    assert!(
        client
            .try_login(alias, "dora-dir")
            .await
            .body
            .contains(locked)
    );
    CARELESS.store(false, Ordering::SeqCst);
    assert_eq!(failed_logins("dora").await, i64::from(max));
    let reset = format!(
        "UPDATE users SET failed_login_count = 0, failed_login_at = NULL WHERE id = {dora}"
    );
    dbconn().execute_unprepared(&reset).await.unwrap();
    assert!(client.login("dora", "dora-dir").await.is_some());
}

async fn the_handle_only_acts_on_its_own_accounts() {
    let admin = user_id("admin").await;
    assert!(matches!(
        handle().begin(admin, None).await,
        Err(AuthError::NotOwnedByProvider)
    ));
    assert!(matches!(
        handle().begin(i32::MAX, None).await,
        Err(AuthError::UserNotFound)
    ));
    assert!(matches!(
        handle()
            .begin_link(admin, &["admin"], "admin", "fake:admin")
            .await,
        Err(AuthError::NotPendingIdentity)
    ));
    // Even with a pending identity planted in the database, an administrator is never linked.
    dbconn()
        .execute_unprepared(&format!(
            "INSERT INTO user_identities (user_id, provider, pending, expected_key, created_at) \
             VALUES ({admin}, 'fake', true, 'admin', CURRENT_TIMESTAMP)"
        ))
        .await
        .unwrap();
    assert!(matches!(
        handle()
            .begin_link(admin, &["admin"], "admin", "fake:admin")
            .await,
        Err(AuthError::ProtectedAccount)
    ));
    dbconn()
        .execute_unprepared("DELETE FROM user_identities WHERE expected_key = 'admin'")
        .await
        .unwrap();
}

// Without the spaces around it and, blank, as no name, so that whatever reads the accounts with
// `accounts_subquery()` falls back to the username.
async fn display_names_are_stored_as_the_forms_store_them() {
    for (username, given, stored) in [
        ("hugo", "   ", "IS NULL"),
        ("ines", "  Inés Gil  ", "= 'Inés Gil'"),
    ] {
        let data = ExternalUserData::new(username, format!("{username}@example.com"))
            .with_display_name(given.to_owned());
        let key = format!("fake:{username}");
        let account = handle().begin_create(username, &key, data).await.unwrap();
        let id = account.user_id();
        account.commit().await.unwrap();
        let sql =
            format!("SELECT COUNT(*) AS n FROM users WHERE id = {id} AND display_name {stored}");
        assert_eq!(query_i64(&sql, "n").await, Some(1), "{username}");
    }
    // Longer than the forms take, refused before writing anything.
    let data = ExternalUserData::new("kai", "kai@example.com").with_display_name("k".repeat(129));
    assert!(matches!(
        handle().begin_create("kai", "fake:kai", data).await,
        Err(AuthError::DisplayNameTooLong(128))
    ));
    assert!(handle().find_user("fake:kai").await.unwrap().is_none());
    changes();
}

async fn managed_roles_survive_the_administration_form(client: &Client, admin: &str) {
    let fields = form(&[("machine_name", "staff"), ("label", "Staff")]);
    let reply = client
        .post("/admin/user/roles/new", &fields, Some(admin))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    let staff = query_i64("SELECT id FROM roles WHERE machine_name = 'staff'", "id")
        .await
        .unwrap();
    STAFF.store(i32::try_from(staff).unwrap(), Ordering::SeqCst);

    assert!(client.login("dora", "dora-dir").await.is_some());
    let dora = user_id("dora").await;
    let has_staff = format!(
        "SELECT COUNT(*) AS n FROM user_roles WHERE user_id = {dora} AND role_id = {staff}"
    );
    assert_eq!(query_i64(&has_staff, "n").await, Some(1));

    // The form shows it as managed, and saving it without the role keeps it.
    let edit = format!("/admin/user/users/{dora}/edit");
    let page = client.get(&edit, Some(admin)).await;
    assert!(page.body.contains("Staff (managed by Fake directory)"));
    let fields = form(&[
        ("username", "dora"),
        ("email", "dora@example.com"),
        ("display_name", "Changed by hand"),
    ]);
    let reply = client.post(&edit, &fields, Some(admin)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(query_i64(&has_staff, "n").await, Some(1));
    // The display name is managed too: the submitted one is ignored.
    let changed = format!(
        "SELECT COUNT(*) AS n FROM users WHERE id = {dora} AND display_name = 'Changed by hand'"
    );
    assert_eq!(query_i64(&changed, "n").await, Some(0));
    // And the password of an external account cannot be reset by an administrator.
    let page = client
        .get(&format!("/admin/user/users/{dora}/password"), Some(admin))
        .await;
    assert!(
        page.body
            .contains("is managed by Fake directory and cannot be changed here")
    );

    // Nor can it be given unrestricted access: whoever controls the person in the provider would
    // have it. The button is not offered, and a forged request is refused.
    assert!(
        !client
            .get(&edit, Some(admin))
            .await
            .body
            .contains("Grant administrator")
    );
    let reply = client
        .post(
            &format!("/admin/user/users/{dora}/admin"),
            "is_admin=true",
            Some(admin),
        )
        .await;
    assert!(
        reply
            .body
            .contains("An administrator account cannot be linked")
    );
    let is_admin = format!("SELECT is_admin AS n FROM users WHERE id = {dora}");
    assert_eq!(query_i64(&is_admin, "n").await, Some(0));

    // An account created for the provider gets its pending identity in the same step.
    let fields = form(&[
        ("username", "gina"),
        ("email", "gina@example.com"),
        ("provider", "fake"),
    ]);
    let reply = client
        .post("/admin/user/users/new", &fields, Some(admin))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    let gina = user_id("gina").await;
    let pending = format!(
        "SELECT COUNT(*) AS n FROM user_identities \
         WHERE user_id = {gina} AND provider = 'fake' AND pending AND expected_key = 'gina'"
    );
    assert_eq!(query_i64(&pending, "n").await, Some(1));
    // And only the person it waits for can take it, whatever the provider asks for.
    assert!(matches!(
        handle()
            .begin_link(
                gina,
                &["mallory", "mallory@example.com"],
                "mallory",
                "fake:mallory"
            )
            .await,
        Err(AuthError::NotPendingIdentity)
    ));
    assert_eq!(query_i64(&pending, "n").await, Some(1));
}

// Each step fails at a write after its first one: nothing of it is kept.
async fn interrupted_changes_leave_nothing_half_done(client: &Client) {
    let dora = user_id("dora").await;
    let session = client.login("dora", "dora-dir").await.unwrap();

    // The sessions cannot be closed: the account is not blocked.
    interrupt("BEFORE DELETE ON sessions").await;
    let blocked = change(dora, None, async |account| {
        account.set_status(account::Status::Blocked).await
    })
    .await;
    resume().await;
    assert!(blocked.is_err());
    assert_eq!(client.get("/user", Some(&session)).await.status, Status::OK);

    // The links sent to the old address cannot be revoked: the address does not change.
    let token = format!(
        "INSERT INTO user_tokens (user_id, kind, token_hash, expires_at) \
         VALUES ({dora}, 'password_reset', '{}', '2999-01-01 00:00:00')",
        "0".repeat(64)
    );
    dbconn().execute_unprepared(&token).await.unwrap();
    interrupt("BEFORE UPDATE ON user_tokens").await;
    let update = ExternalUserUpdate::new().with_email("dora.new@example.com", true);
    let updated = change(dora, None, async |account| {
        account.update_user(update).await.map(drop)
    })
    .await;
    resume().await;
    assert!(updated.is_err());
    let moved = format!(
        "SELECT COUNT(*) AS n FROM users WHERE id = {dora} AND email = 'dora.new@example.com'"
    );
    assert_eq!(query_i64(&moved, "n").await, Some(0));

    // A failed step is undone alone: the transaction goes on, and the rest is committed.
    changes();
    let mut account = handle().begin(dora, None).await.unwrap();
    let update = ExternalUserUpdate::new().with_display_name(Some("Dora".into()));
    account.update_user(update).await.unwrap();
    // The trigger goes through the transaction: with a single connection, `interrupt()` and
    // `resume()` would wait for it.
    let txn = account.txn();
    txn.execute_unprepared(
        "CREATE TRIGGER interrupt BEFORE DELETE ON sessions \
         BEGIN SELECT RAISE(ABORT, 'interrupted'); END",
    )
    .await
    .unwrap();
    assert!(account.set_status(account::Status::Blocked).await.is_err());
    account
        .txn()
        .execute_unprepared("DROP TRIGGER interrupt")
        .await
        .unwrap();
    account.commit().await.unwrap();
    assert_eq!(
        changes(),
        [format!(
            "- users {dora} dora update display_name=null->\"Dora\""
        )]
    );
    assert_eq!(client.get("/user", Some(&session)).await.status, Status::OK);
}

// What the provider keeps about an account is written in the same transaction as the changes of
// the account: all of it or nothing, and audited as a single change.
async fn provider_data_goes_with_the_account_changes(client: &Client) {
    dbconn()
        .execute_unprepared("CREATE TABLE fake_accounts (user_id INTEGER PRIMARY KEY)")
        .await
        .unwrap();
    let fake_rows = "SELECT COUNT(*) AS n FROM fake_accounts";
    let dora = user_id("dora").await;
    let session = client.login("dora", "dora-dir").await.unwrap();
    changes();

    // Dropped without committing: nothing is kept, audited or announced.
    let announced = STATUS_CHANGES.lock().unwrap().len();
    let mut account = handle().begin(dora, None).await.unwrap();
    let update = ExternalUserUpdate::new().with_about(Some("Dropped".into()));
    account.update_user(update).await.unwrap();
    account.set_status(account::Status::Blocked).await.unwrap();
    account
        .txn()
        .execute_unprepared(&format!("INSERT INTO fake_accounts VALUES ({dora})"))
        .await
        .unwrap();
    drop(account);
    assert_eq!(query_i64(fake_rows, "n").await, Some(0));
    let about = format!(
        "SELECT COUNT(*) AS n FROM users WHERE id = {dora} AND about IS NULL AND status = 1"
    );
    assert_eq!(query_i64(&about, "n").await, Some(1));
    assert_eq!(client.get("/user", Some(&session)).await.status, Status::OK);
    assert_eq!(changes(), Vec::<String>::new());
    assert_eq!(STATUS_CHANGES.lock().unwrap().len(), announced);

    // Committed: all of it, as a single change.
    let mut account = handle().begin(dora, None).await.unwrap();
    let update = ExternalUserUpdate::new().with_about(Some("Kept".into()));
    account.update_user(update).await.unwrap();
    account.destroy_sessions().await.unwrap();
    account
        .txn()
        .execute_unprepared(&format!("INSERT INTO fake_accounts VALUES ({dora})"))
        .await
        .unwrap();
    account.commit().await.unwrap();
    assert_eq!(query_i64(fake_rows, "n").await, Some(1));
    assert_ne!(client.get("/user", Some(&session)).await.status, Status::OK);
    assert_eq!(
        changes(),
        [format!("- users {dora} dora update about=null->\"Kept\"")]
    );

    // Once unlinked, the account is no longer of the provider, not even in the same transaction.
    // The transaction is dropped: Dora stays linked.
    let mut account = handle().begin(dora, None).await.unwrap();
    account.unlink_identity().await.unwrap();
    assert!(matches!(
        account.set_status(account::Status::Blocked).await,
        Err(AuthError::NotOwnedByProvider)
    ));
    drop(account);
    assert!(handle().find_user("fake:dora").await.unwrap().is_some());
}

async fn actions_reach_other_extensions(client: &Client, admin: &str) {
    let dora = user_id("dora").await;
    let session = client.login("dora", "dora-dir").await.unwrap();
    let reply = client.get("/user/redirect-me", Some(&session)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(reply.header("location"), "/user");
    // Without a session the action does not run: the request reaches the router (`/user/{id}`).
    assert_ne!(
        client.get("/user/redirect-me", None).await.status,
        Status::SEE_OTHER
    );

    let page = client
        .get(&format!("/admin/user/users/{dora}/view"), Some(admin))
        .await;
    assert!(page.body.contains(&format!("Fake panel of {dora}")));
    assert!(page.body.contains(&format!("Fake button of {dora}")));
    // The edit page gets them too.
    let page = client
        .get(&format!("/admin/user/users/{dora}/edit"), Some(admin))
        .await;
    assert!(page.body.contains(&format!("Fake panel of {dora}")));
    assert!(page.body.contains(&format!("Fake button of {dora}")));
    // And so do those of a role.
    let staff = STAFF.load(Ordering::SeqCst);
    for path in ["view", "edit"] {
        let page = client
            .get(&format!("/admin/user/roles/{staff}/{path}"), Some(admin))
            .await;
        assert!(page.body.contains(&format!("Fake panel of role {staff}")));
        assert!(page.body.contains(&format!("Fake button of role {staff}")));
    }

    let reply = client
        .post(
            &format!("/admin/user/users/{dora}/status"),
            "status=blocked",
            Some(admin),
        )
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert!(STATUS_CHANGES.lock().unwrap().contains(&(
        dora,
        account::Status::Active,
        account::Status::Blocked
    )));
    let reply = client.try_login("dora", "dora-dir").await;
    assert!(reply.body.contains("Your account is blocked"));
}

async fn unlinking_closes_the_sessions(client: &Client) {
    let session = client.login("eva", "eva-dir").await.unwrap();
    assert_eq!(client.get("/user", Some(&session)).await.status, Status::OK);
    change(user_id("eva").await, None, async |account| {
        account.unlink_identity().await
    })
    .await
    .unwrap();
    assert_ne!(client.get("/user", Some(&session)).await.status, Status::OK);
}

async fn released_accounts_are_local_until_taken_back(client: &Client) {
    assert!(client.login("released", "released-dir").await.is_some());
    let released = user_id("released").await;
    // An administrator gives it a local password (the administrator's own hash, to skip Argon2).
    dbconn()
        .execute_unprepared(&format!(
            "UPDATE users SET password_hash = \
             (SELECT password_hash FROM users WHERE username_key = 'admin') WHERE id = {released}"
        ))
        .await
        .unwrap();
    let session = client.login("released", "admin-password").await.unwrap();
    // Sensitive changes are confirmed with the local password, not with the provider's.
    let fields = form(&[
        ("email", "released.new@example.com"),
        ("current_password", "admin-password"),
    ]);
    client.post("/user/email", &fields, Some(&session)).await;
    mail_to("released.new@example.com").await;

    // Taken back by the provider: no local password and no sessions. The signing code does not
    // depend on the password, and stays as it was.
    let set_code = format!(
        "UPDATE users SET signing_code_hash = 'hash', signing_code_failures = 2 \
         WHERE id = {released}"
    );
    dbconn().execute_unprepared(&set_code).await.unwrap();
    change(released, None, async |account| {
        account.disable_password().await
    })
    .await
    .unwrap();
    let codes = format!(
        "SELECT COUNT(*) AS n FROM users WHERE id = {released} \
         AND signing_code_hash = 'hash' AND signing_code_failures = 2"
    );
    assert_eq!(query_i64(&codes, "n").await, Some(1));
    assert_eq!(client.login("released", "admin-password").await, None);
    assert_ne!(client.get("/user", Some(&session)).await.status, Status::OK);
    assert!(client.login("released", "released-dir").await.is_some());
}

async fn provider_changes_are_audited_as_the_system(client: &Client, admin: &str) {
    STAFF.store(0, Ordering::SeqCst);
    let by = user_id("admin").await;
    changes();

    // What comes from the provider has no user, even when an administrator starts it.
    assert!(client.login("fran", "fran-dir").await.is_some());
    let fran = user_id("fran").await;
    dbconn()
        .execute_unprepared("INSERT INTO roles (machine_name, label) VALUES ('guards', 'Guards')")
        .await
        .unwrap();
    let guards = i32::try_from(
        query_i64("SELECT id FROM roles WHERE machine_name = 'guards'", "id")
            .await
            .unwrap(),
    )
    .unwrap();
    // One transaction per step, to see what each one delivers.
    let granted =
        async |account: &mut AccountTransaction| account.grant_roles(&[guards]).await.map(drop);
    change(fran, None, granted).await.unwrap();
    let revoked =
        async |account: &mut AccountTransaction| account.revoke_roles(&[guards]).await.map(drop);
    change(fran, None, revoked).await.unwrap();
    let update = ExternalUserUpdate::new().with_display_name(Some("Fran".into()));
    change(fran, None, async |account| {
        account.update_user(update).await.map(drop)
    })
    .await
    .unwrap();
    change(fran, None, async |account| {
        account.update_identity("cn=fran", "fake:fran").await
    })
    .await
    .unwrap();
    change(fran, None, async |account| {
        account.rename_user("francisca").await
    })
    .await
    .unwrap();
    change(fran, None, async |account| {
        account.set_status(account::Status::Blocked).await
    })
    .await
    .unwrap();
    change(fran, None, async |account| {
        account.set_status(account::Status::Active).await
    })
    .await
    .unwrap();
    // Without a local password there is nothing to take away, and nothing is delivered.
    change(fran, Some(by), async |account| {
        account.disable_password().await
    })
    .await
    .unwrap();
    assert_eq!(
        changes(),
        [
            format!(
                "- users {fran} fran create username=null->\"fran\" \
                 email=null->\"fran@example.com\" email_verified_at=null->\"<at>\" \
                 status=null->\"active\" identities=null->{{\"fake\":{{\"linked\":\"fran\"}}}}"
            ),
            format!("- users {fran} fran update roles=null->[\"guards\"]"),
            format!("- users {fran} fran update roles=[\"guards\"]->null"),
            format!("- users {fran} fran update display_name=null->\"Fran\""),
            format!(
                "- users {fran} fran update \
                 identities={{\"fake\":{{\"linked\":\"fran\"}}}}->\
                 {{\"fake\":{{\"linked\":\"cn=fran\"}}}}"
            ),
            format!("- users {fran} francisca update username=\"fran\"->\"francisca\""),
            format!("- users {fran} francisca deactivate status=\"active\"->\"blocked\""),
            format!("- users {fran} francisca reactivate status=\"blocked\"->\"active\""),
        ]
    );

    // Several steps in one transaction are a single change.
    let update = ExternalUserUpdate::new().with_display_name(Some("Francisca".into()));
    change(fran, None, async |account| {
        account.grant_roles(&[guards]).await?;
        account.update_user(update).await?;
        account.set_status(account::Status::Blocked).await
    })
    .await
    .unwrap();
    assert_eq!(
        changes(),
        [format!(
            "- users {fran} francisca deactivate display_name=\"Fran\"->\"Francisca\" \
             status=\"active\"->\"blocked\" roles=null->[\"guards\"]"
        )]
    );
    // And the change of status is announced once committed.
    assert!(STATUS_CHANGES.lock().unwrap().ends_with(&[(
        fran,
        account::Status::Active,
        account::Status::Blocked
    )]));

    // A local account that an administrator lets the provider link, and then unlinks.
    let fields = form(&[
        ("username", "gema"),
        ("email", "gema@example.com"),
        ("password", "gema-local"),
        ("confirm_password", "gema-local"),
    ]);
    let reply = client
        .post("/admin/user/users/new", &fields, Some(admin))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    let gema = user_id("gema").await;
    let link = format!("/admin/user/users/{gema}/identity");
    for _ in 0..2 {
        let reply = client
            .post(&link, "provider=fake&op=allow", Some(admin))
            .await;
        assert_eq!(reply.status, Status::SEE_OTHER);
    }
    assert!(client.login("gema", "gema-dir").await.is_some());
    // Once linked, it cannot be marked again.
    let reply = client
        .post(&link, "provider=fake&op=allow", Some(admin))
        .await;
    assert!(
        reply
            .body
            .contains("Another account is already linked to that identity."),
        "{}",
        reply.body
    );
    change(gema, Some(by), async |account| {
        account.unlink_identity().await
    })
    .await
    .unwrap();
    assert_eq!(
        changes(),
        [
            format!(
                "{by} users {gema} gema create username=null->\"gema\" \
                 email=null->\"gema@example.com\" email_verified_at=null->\"<at>\" \
                 status=null->\"active\" password=null->\"[redacted]\""
            ),
            format!(
                "{by} users {gema} gema update \
                 identities=null->{{\"fake\":{{\"pending\":\"gema\"}}}}"
            ),
            format!(
                "- users {gema} gema update password=\"[redacted]\"->null \
                 identities={{\"fake\":{{\"pending\":\"gema\"}}}}->\
                 {{\"fake\":{{\"linked\":\"gema\"}}}}"
            ),
            format!(
                "{by} users {gema} gema update \
                 identities={{\"fake\":{{\"linked\":\"gema\"}}}}->null"
            ),
        ]
    );

    // Without its audit, the provider cannot create the account.
    FAIL.store(true, Ordering::SeqCst);
    assert_eq!(client.login("iker", "iker-dir").await, None);
    FAIL.store(false, Ordering::SeqCst);
    let sql = "SELECT COUNT(*) AS n FROM users WHERE username_key = 'iker'";
    assert_eq!(query_i64(sql, "n").await, Some(0));
    assert_eq!(changes(), Vec::<String>::new());

    // Without a history source there is no history to show.
    let history = format!("/admin/user/users/{gema}/history");
    let view = client
        .get(&format!("/admin/user/users/{gema}/view"), Some(admin))
        .await;
    assert!(!view.body.contains(&history));
    let reply = client.get(&history, Some(admin)).await;
    assert_eq!(reply.status, Status::NOT_FOUND);
}
