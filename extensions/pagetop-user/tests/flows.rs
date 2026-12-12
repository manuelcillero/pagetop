// End-to-end account flows against a real database. `config/common.toml` gives these tests an
// in-memory SQLite database with a single connection, the memory mail transport, email
// verification on sign-up, `max_failed_logins = 3`, `max_ip_requests = 3`,
// `max_ip_failed_logins = 3`, `max_email_changes = 2` (`max_password_resets` keeps its default,
// 3) and `write_interval_secs = 0`, so "remember me" sessions renew their cookie on every request.
//
// Every scenario shares the same database, so they run one after another in a single test (and a
// single runtime, which also keeps the database connection alive). Each one uses its own accounts
// and addresses, and emails are sent in the background, so `mail_to()` waits for them. An auditor
// keeps in memory the changes that reach it, to check what is audited.

use pagetop::prelude::*;
use pagetop_mail::outbox::{self, SentEmail};
use pagetop_seaorm::db::*;

use std::net::SocketAddr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

struct TestApp;

#[async_trait]
impl Extension for TestApp {
    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![&pagetop_user::User]
    }

    fn actions(&self) -> Vec<ActionBox> {
        actions![
            audit::DeclareAuditors::new(declare_auditors),
            audit::DeclareHistorySources::new(declare_history_sources),
        ]
    }

    fn configure_router(&self, routes: Routes) -> Routes {
        routes.public_route("/menu", web::get(menu_page))
    }
}

// A page with the account menu, which the pages of the extension do not include.
async fn menu_page(request: HttpRequest) -> Result<Markup, ErrorPage> {
    Page::new(request)
        .with_child(pagetop_user::prelude::AccountMenu::new())
        .render()
        .await
}

// **< The auditor >********************************************************************************

// Changes received, one line per record: "<user> <entity> <id> <code> <action>", and then
// " <column>=<before>-><after>" for each column, with the values in JSON.
static CHANGES: Mutex<Vec<String>> = Mutex::new(Vec::new());
// Makes the auditor fail, as an unavailable audit trail would.
static FAIL: AtomicBool = AtomicBool::new(false);
// The same changes as entries of the history of each record (entity and key), oldest first.
static HISTORY: Mutex<Vec<(String, String, audit::HistoryEntry)>> = Mutex::new(Vec::new());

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

// The changes received since the last call, with every instant replaced by "<at>". No change ever
// carries the hash of a password.
fn changes() -> Vec<String> {
    let lines = std::mem::take(&mut *CHANGES.lock().unwrap());
    assert!(
        !lines.iter().any(|line| line.contains("$argon2")),
        "a password hash reached the auditor: {lines:?}"
    );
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

type Status = web::http::StatusCode;

// Response status, headers and body text.
struct Reply {
    status: Status,
    headers: web::http::HeaderMap,
    body: String,
}

impl Reply {
    fn location(&self) -> &str {
        self.header("location")
    }

    fn header(&self, name: &str) -> &str {
        self.headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
    }

    // `name=value` of the session cookie, to send it back.
    fn session_cookie(&self) -> Option<String> {
        let cookie = self.header("set-cookie");
        let pair = cookie.split(';').next()?;
        (!pair.ends_with('=')).then(|| pair.to_owned())
    }
}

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

    async fn get(&self, uri: &str, session: Option<&str>) -> Reply {
        self.send(with_session(
            web::test::TestRequest::get().uri(uri),
            session,
        ))
        .await
    }

    async fn post(&self, uri: &str, fields: &str, session: Option<&str>) -> Reply {
        let request = web::test::TestRequest::post().uri(uri).form(fields);
        self.send(with_session(request, session)).await
    }

    // A form sent from a browser, which PageTop checks against the user its page was rendered for.
    async fn browser_post(&self, uri: &str, fields: &str, session: Option<&str>) -> Reply {
        let request = web::test::TestRequest::post()
            .uri(uri)
            .header("sec-fetch-site", "same-origin")
            .form(fields);
        self.send(with_session(request, session)).await
    }

    // Signs in and returns the session cookie, or `None` if the credentials are rejected.
    async fn login(&self, username: &str, password: &str) -> Option<String> {
        let fields = form(&[("username", username), ("password", password)]);
        let reply = self.post("/user/login", &fields, None).await;
        match reply.status {
            Status::SEE_OTHER => Some(reply.session_cookie().expect("login sets the cookie")),
            Status::OK => None,
            status => panic!("unexpected login status {status}"),
        }
    }
}

fn with_session(request: web::test::TestRequest, session: Option<&str>) -> web::test::TestRequest {
    match session {
        Some(cookie) => request.header("cookie", cookie),
        None => request,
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

// Waits for the only email sent to `address` in the background.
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

// Waits a while to check that nothing has been sent to `address`.
async fn no_mail_to(address: &str) {
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(
        outbox::take_to(address).is_empty(),
        "no email expected for {address}"
    );
}

// Path of the first link in the email that starts with `prefix`, without the base URL.
fn link(sent: &SentEmail, prefix: &str) -> String {
    sent.links()
        .into_iter()
        .filter_map(|link| link.strip_prefix("https://example.com").map(str::to_owned))
        .find(|path| path.starts_with(prefix))
        .unwrap_or_else(|| panic!("no {prefix} link in {:?}", sent.links()))
}

// User id in a `/{base}/{uid}/{token}` link.
fn uid(path: &str) -> &str {
    path.rsplit('/').nth(1).unwrap()
}

// Path without its query string.
fn path(link: &str) -> &str {
    link.split('?').next().unwrap()
}

// Number in the column `column` of the first row of the query `sql`.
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

// Registers and verifies an account, and returns its id.
async fn verified_account(client: &Client, username: &str, email: &str, password: &str) -> String {
    let fields = form(&[
        ("username", username),
        ("email", email),
        ("password", password),
        ("confirm_password", password),
    ]);
    let reply = client.post("/user/register", &fields, None).await;
    assert_eq!(reply.status, Status::OK, "sign-up of {username} failed");
    let verify = link(&mail_to(email).await, "/user/verify/");
    let reply = client.post(path(&verify), "", None).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    uid(path(&verify)).to_owned()
}

#[pagetop::test]
async fn account_flows() {
    let client = Client {
        app: Application::prepare(&TestApp).await.test(),
    };
    // The administrator of the seed is not audited: when it is created, the audit trail of the
    // application may not exist yet.
    assert_eq!(changes(), Vec::<String>::new());
    registration_requires_confirming_the_address(&client).await;
    password_reset_links_are_single_use(&client).await;
    failed_logins_lock_the_account(&client).await;
    password_changes_are_notified(&client).await;
    email_changes_are_confirmed_from_the_new_address(&client).await;
    password_reset_cancels_a_pending_email_change(&client).await;
    administrators_activate_accounts_and_reset_passwords(&client).await;
    password_changes_revoke_older_reset_links(&client).await;
    email_changes_revoke_links_sent_to_the_old_address(&client).await;
    email_change_links_are_bound_to_their_address(&client).await;
    wrong_current_passwords_lock_the_account(&client).await;
    email_changes_are_limited_by_account(&client).await;
    password_resets_are_limited_by_account(&client).await;
    requests_are_limited_by_address(&client).await;
    failed_logins_are_limited_by_address(&client).await;
    anonymous_visitors_are_offered_to_sign_in(&client).await;
    user_and_role_lists_remember_their_state(&client).await;
    users_switch_without_signing_out(&client).await;
    pages_of_another_user_are_refused(&client).await;
    htmx_sign_ins_and_outs_navigate_to_the_next_page(&client).await;
    user_search_keeps_the_order_and_history_gets_whole_pages(&client).await;
    remembered_sessions_are_renewed_alongside_other_cookies(&client).await;
    roles_are_deleted_after_confirming_in_the_shared_dialog(&client).await;
    blocking_and_unrestricted_access_are_confirmed_naming_the_account(&client).await;
    admin_forms_group_their_fields_and_new_roles_suggest_a_name(&client).await;
    interrupted_changes_leave_nothing_half_done(&client).await;
    account_changes_are_audited(&client).await;
    changes_through_links_are_audited_as_the_account(&client).await;
    a_failing_auditor_undoes_every_write(&client).await;
    accounts_and_roles_show_their_history(&client).await;
    records_offer_editing_only_what_can_be_managed(&client).await;
}

async fn registration_requires_confirming_the_address(client: &Client) {
    let fields = form(&[
        ("username", "ana"),
        ("email", "ana@example.com"),
        ("password", "ana-password"),
        ("confirm_password", "ana-password"),
    ]);
    let reply = client.post("/user/register", &fields, None).await;
    assert_eq!(reply.status, Status::OK);
    let sent = mail_to("ana@example.com").await;
    // The address may belong to someone else: the email does not include the chosen username.
    assert!(!sent.email().html().unwrap().as_str().contains("ana,"));
    let verify = link(&sent, "/user/verify/");

    // A pending account cannot sign in.
    assert_eq!(client.login("ana", "ana-password").await, None);

    // Opening the link only asks for confirmation, without leaking the token to other sites.
    let reply = client.get(&verify, None).await;
    assert_eq!(reply.status, Status::OK);
    assert_eq!(reply.header("referrer-policy"), "no-referrer");
    assert_eq!(client.login("ana", "ana-password").await, None);

    let reply = client.post(path(&verify), "", None).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(path(reply.location()), "/user/login");
    // The login page tells so.
    let flash = reply.header("set-cookie").split(';').next().unwrap();
    let page = client.get("/user/login", Some(flash)).await;
    assert!(page.body.contains("Your email address has been confirmed"));
    assert!(client.login("ana", "ana-password").await.is_some());
    assert!(
        client
            .login("ANA@example.com", "ana-password")
            .await
            .is_some()
    );

    // The link is single use.
    assert_eq!(client.get(&verify, None).await.status, Status::NOT_FOUND);
}

// Deferred components leave a mark (`<!-- placeholder ... -->`) with a value of its own on every
// page, so two answers are never identical byte for byte.
fn without_marks(body: &str) -> String {
    let mut rest = body;
    let mut out = String::with_capacity(body.len());
    while let Some(start) = rest.find("<!-- placeholder ") {
        out.push_str(&rest[..start]);
        rest = rest[start..]
            .split_once(" -->")
            .map_or("", |(_, after)| after);
    }
    out.push_str(rest);
    out
}

async fn password_reset_links_are_single_use(client: &Client) {
    verified_account(client, "bea", "bea@example.com", "bea-password").await;

    // Unknown addresses get the same answer, and no email.
    let unknown = client
        .post("/user/password/reset", "email=nobody%40example.com", None)
        .await;
    let reply = client
        .post("/user/password/reset", "email=bea%40example.com", None)
        .await;
    assert_eq!(unknown.status, Status::OK);
    assert_eq!(without_marks(&unknown.body), without_marks(&reply.body));
    no_mail_to("nobody@example.com").await;
    let reset = link(&mail_to("bea@example.com").await, "/user/password/reset/");

    let reply = client.get(&reset, None).await;
    assert_eq!(reply.status, Status::OK);
    assert_eq!(reply.header("referrer-policy"), "no-referrer");

    // An invalid password does not spend the link.
    let mismatch = form(&[
        ("password", "bea-new-password"),
        ("confirm_password", "something-else"),
    ]);
    let reply = client.post(path(&reset), &mismatch, None).await;
    assert_eq!(reply.status, Status::OK);
    assert_eq!(reply.header("referrer-policy"), "no-referrer");
    assert_eq!(client.get(&reset, None).await.status, Status::OK);

    let fields = form(&[
        ("password", "bea-new-password"),
        ("confirm_password", "bea-new-password"),
    ]);
    let reply = client.post(path(&reset), &fields, None).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(client.get(&reset, None).await.status, Status::NOT_FOUND);
    assert_eq!(client.login("bea", "bea-password").await, None);
    assert!(client.login("bea", "bea-new-password").await.is_some());
}

async fn failed_logins_lock_the_account(client: &Client) {
    verified_account(client, "carla", "carla@example.com", "carla-password").await;
    for _ in 0..3 {
        assert_eq!(client.login("carla", "wrong-password").await, None);
    }
    // Locked: even the right password is rejected until the lock expires. Through the email, so
    // that it is the account that rejects it and not the limit of the identifier.
    let fields = form(&[
        ("username", "carla@example.com"),
        ("password", "carla-password"),
    ]);
    let reply = client.post("/user/login", &fields, None).await;
    assert!(reply.body.contains("Too many failed attempts"));

    // Insisting checks no password, so it does not count for the identifier, which would stay
    // refused after the lock of the account; it does count for the address.
    let from = |ip: [u8; 4]| {
        web::test::TestRequest::post()
            .with_extension(web::ConnectInfo(SocketAddr::from((ip, 4711))))
            .uri("/user/login")
            .form(&fields)
    };
    for _ in 0..3 {
        let reply = client.send(from([192, 0, 2, 30])).await;
        assert!(
            reply.body.contains("Too many failed attempts"),
            "{}",
            reply.body
        );
    }
    let reply = client.send(from([192, 0, 2, 30])).await;
    assert!(reply.body.contains("Too many requests"), "{}", reply.body);
    let reply = client.send(from([192, 0, 2, 31])).await;
    assert!(
        reply.body.contains("Too many failed attempts"),
        "{}",
        reply.body
    );

    // Resetting the password lifts the lock.
    client
        .post("/user/password/reset", "email=carla%40example.com", None)
        .await;
    let reset = link(&mail_to("carla@example.com").await, "/user/password/reset/");
    let fields = form(&[
        ("password", "carla-new-password"),
        ("confirm_password", "carla-new-password"),
    ]);
    client.post(path(&reset), &fields, None).await;
    assert!(client.login("carla", "carla-new-password").await.is_some());
}

async fn password_changes_are_notified(client: &Client) {
    verified_account(client, "dani", "dani@example.com", "dani-password").await;
    let session = client.login("dani", "dani-password").await.unwrap();

    let wrong = form(&[
        ("current_password", "wrong-password"),
        ("password", "dani-new-password"),
        ("confirm_password", "dani-new-password"),
    ]);
    let reply = client.post("/user/password", &wrong, Some(&session)).await;
    assert_eq!(reply.status, Status::OK);
    no_mail_to("dani@example.com").await;

    let fields = form(&[
        ("current_password", "dani-password"),
        ("password", "dani-new-password"),
        ("confirm_password", "dani-new-password"),
    ]);
    let reply = client.post("/user/password", &fields, Some(&session)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    let notice = mail_to("dani@example.com").await;
    // A verified address is greeted by name and offered the way to recover the account.
    assert!(notice.email().html().unwrap().as_str().contains("dani"));
    link(&notice, "/user/password/reset");
}

async fn email_changes_are_confirmed_from_the_new_address(client: &Client) {
    verified_account(client, "eva", "eva@example.com", "eva-password").await;
    let session = client.login("eva", "eva-password").await.unwrap();
    assert_eq!(
        client.get("/user/email", Some(&session)).await.status,
        Status::OK
    );

    // The current password is required.
    let wrong = form(&[
        ("email", "eva.new@example.com"),
        ("current_password", "wrong-password"),
    ]);
    let reply = client.post("/user/email", &wrong, Some(&session)).await;
    assert_eq!(reply.status, Status::OK);
    no_mail_to("eva.new@example.com").await;

    // The profile form cannot change the address.
    let profile = form(&[("email", "eva.other@example.com"), ("display_name", "Eva")]);
    let reply = client.post("/user/edit", &profile, Some(&session)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(
        client.login("eva.other@example.com", "eva-password").await,
        None
    );

    let fields = form(&[
        ("email", "eva.new@example.com"),
        ("current_password", "eva-password"),
    ]);
    let reply = client.post("/user/email", &fields, Some(&session)).await;
    assert_eq!(reply.status, Status::OK);
    let confirm = mail_to("eva.new@example.com").await;
    // The new address may belong to someone else: no name in the greeting.
    assert!(!confirm.email().html().unwrap().as_str().contains("Eva"));
    let confirm = link(&confirm, "/user/email/");
    link(&mail_to("eva@example.com").await, "/user/password/reset");

    // Nothing changes until the new address is confirmed.
    assert_eq!(
        client.login("eva.new@example.com", "eva-password").await,
        None
    );
    assert!(
        client
            .login("eva@example.com", "eva-password")
            .await
            .is_some()
    );
    let reply = client.get(&confirm, None).await;
    assert_eq!(reply.status, Status::OK);
    assert_eq!(reply.header("referrer-policy"), "no-referrer");

    let reply = client.post(path(&confirm), "", None).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(path(reply.location()), "/user");
    assert!(
        client
            .login("eva.new@example.com", "eva-password")
            .await
            .is_some()
    );
    assert_eq!(client.login("eva@example.com", "eva-password").await, None);
    assert_eq!(client.get(&confirm, None).await.status, Status::NOT_FOUND);

    // The address of another account cannot be requested.
    let taken = form(&[
        ("email", "ana@example.com"),
        ("current_password", "eva-password"),
    ]);
    let reply = client.post("/user/email", &taken, Some(&session)).await;
    assert_eq!(reply.status, Status::OK);
    no_mail_to("ana@example.com").await;
}

async fn password_reset_cancels_a_pending_email_change(client: &Client) {
    verified_account(client, "fede", "fede@example.com", "fede-password").await;
    let session = client.login("fede", "fede-password").await.unwrap();
    let fields = form(&[
        ("email", "intruder@example.com"),
        ("current_password", "fede-password"),
    ]);
    client.post("/user/email", &fields, Some(&session)).await;
    let confirm = link(&mail_to("intruder@example.com").await, "/user/email/");
    mail_to("fede@example.com").await;

    // The owner follows the notice and resets the password.
    client
        .post("/user/password/reset", "email=fede%40example.com", None)
        .await;
    let reset = link(&mail_to("fede@example.com").await, "/user/password/reset/");
    let new_password = form(&[
        ("password", "fede-new-password"),
        ("confirm_password", "fede-new-password"),
    ]);
    client.post(path(&reset), &new_password, None).await;

    assert_eq!(client.get(&confirm, None).await.status, Status::NOT_FOUND);
    assert_eq!(
        client.post(path(&confirm), "", None).await.status,
        Status::NOT_FOUND
    );
    assert!(
        client
            .login("fede@example.com", "fede-new-password")
            .await
            .is_some()
    );
    // The reset also closed the session that requested the change.
    let reply = client.get("/user/email", Some(&session)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
}

async fn administrators_activate_accounts_and_reset_passwords(client: &Client) {
    let fields = form(&[
        ("username", "gil"),
        ("email", "gil@example.com"),
        ("password", "gil-password"),
        ("confirm_password", "gil-password"),
    ]);
    client.post("/user/register", &fields, None).await;
    let id = uid(path(&link(
        &mail_to("gil@example.com").await,
        "/user/verify/",
    )))
    .to_owned();
    assert_eq!(client.login("gil", "gil-password").await, None);

    // Only users with the permission reach the administration.
    let ana = client.login("ana", "ana-password").await.unwrap();
    let status = format!("/admin/user/users/{id}/status");
    let reply = client.post(&status, "status=active", Some(&ana)).await;
    assert_eq!(reply.status, Status::FORBIDDEN);
    assert_eq!(client.login("gil", "gil-password").await, None);

    let admin = client.login("admin", "admin-password").await.unwrap();
    let edit = client
        .get(&format!("/admin/user/users/{id}/edit"), Some(&admin))
        .await;
    assert_eq!(edit.status, Status::OK);
    assert!(edit.body.contains(&format!("action=\"{status}\"")));
    let reply = client.post(&status, "status=active", Some(&admin)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    let gil = client.login("gil", "gil-password").await.unwrap();

    // An address set by an administrator replaces the one pending confirmation.
    let request = form(&[
        ("email", "gil.pending@example.com"),
        ("current_password", "gil-password"),
    ]);
    client.post("/user/email", &request, Some(&gil)).await;
    let confirm = link(&mail_to("gil.pending@example.com").await, "/user/email/");
    mail_to("gil@example.com").await;
    let edit = form(&[("username", "gil"), ("email", "gil.admin@example.com")]);
    let reply = client
        .post(&format!("/admin/user/users/{id}/edit"), &edit, Some(&admin))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(
        client.post(path(&confirm), "", None).await.status,
        Status::NOT_FOUND
    );
    assert!(
        client
            .login("gil.admin@example.com", "gil-password")
            .await
            .is_some()
    );

    let fields = form(&[
        ("password", "gil-new-password"),
        ("confirm_password", "gil-new-password"),
    ]);
    let password = format!("/admin/user/users/{id}/password");
    let reply = client.post(&password, &fields, Some(&admin)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    link(
        &mail_to("gil.admin@example.com").await,
        "/user/password/reset",
    );
    assert!(client.login("gil", "gil-new-password").await.is_some());
    // Every session of the user is closed.
    assert_eq!(
        client.get("/user/email", Some(&gil)).await.status,
        Status::SEE_OTHER
    );
}

async fn password_changes_revoke_older_reset_links(client: &Client) {
    verified_account(client, "irene", "irene@example.com", "irene-password").await;
    client
        .post("/user/password/reset", "email=irene%40example.com", None)
        .await;
    let reset = link(&mail_to("irene@example.com").await, "/user/password/reset/");

    let session = client.login("irene", "irene-password").await.unwrap();
    let fields = form(&[
        ("current_password", "irene-password"),
        ("password", "irene-new-password"),
        ("confirm_password", "irene-new-password"),
    ]);
    let reply = client.post("/user/password", &fields, Some(&session)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    mail_to("irene@example.com").await;
    // A link requested before must not undo the change.
    assert_eq!(client.get(&reset, None).await.status, Status::NOT_FOUND);
}

async fn email_changes_revoke_links_sent_to_the_old_address(client: &Client) {
    verified_account(client, "juan", "juan@example.com", "juan-password").await;
    // Whoever still reads the old address (e.g. a former employer) may hold this link.
    client
        .post("/user/password/reset", "email=juan%40example.com", None)
        .await;
    let reset = link(&mail_to("juan@example.com").await, "/user/password/reset/");

    let session = client.login("juan", "juan-password").await.unwrap();
    let request = |email| form(&[("email", email), ("current_password", "juan-password")]);
    client
        .post(
            "/user/email",
            &request("juan.first@example.com"),
            Some(&session),
        )
        .await;
    let first = link(&mail_to("juan.first@example.com").await, "/user/email/");
    mail_to("juan@example.com").await;
    client
        .post(
            "/user/email",
            &request("juan.second@example.com"),
            Some(&session),
        )
        .await;
    let second = link(&mail_to("juan.second@example.com").await, "/user/email/");
    mail_to("juan@example.com").await;

    // Only the last requested change can be confirmed.
    assert_eq!(client.get(&first, None).await.status, Status::NOT_FOUND);
    assert_eq!(
        client.post(path(&first), "", None).await.status,
        Status::NOT_FOUND
    );
    assert_eq!(
        client.post(path(&second), "", None).await.status,
        Status::SEE_OTHER
    );
    assert!(
        client
            .login("juan.second@example.com", "juan-password")
            .await
            .is_some()
    );
    assert_eq!(client.get(&reset, None).await.status, Status::NOT_FOUND);
}

async fn email_change_links_are_bound_to_their_address(client: &Client) {
    verified_account(client, "lia", "lia@example.com", "lia-password").await;
    let session = client.login("lia", "lia-password").await.unwrap();
    let fields = form(&[
        ("email", "lia.own@example.com"),
        ("current_password", "lia-password"),
    ]);
    client.post("/user/email", &fields, Some(&session)).await;
    let confirm = link(&mail_to("lia.own@example.com").await, "/user/email/");
    mail_to("lia@example.com").await;

    // A newer request may replace the pending address before the older link is revoked: that link
    // must not apply an address nobody has confirmed.
    let pending =
        |email: &str| format!("UPDATE users SET pending_email = '{email}' WHERE username = 'lia'");
    execute(pending("someone.else@example.com")).await.unwrap();
    assert_eq!(client.get(&confirm, None).await.status, Status::NOT_FOUND);
    assert_eq!(
        client.post(path(&confirm), "", None).await.status,
        Status::NOT_FOUND
    );
    assert_eq!(
        client
            .login("someone.else@example.com", "lia-password")
            .await,
        None
    );

    // The link itself is still valid for its own address.
    execute(pending("lia.own@example.com")).await.unwrap();
    assert_eq!(
        client.post(path(&confirm), "", None).await.status,
        Status::SEE_OTHER
    );
    assert!(
        client
            .login("lia.own@example.com", "lia-password")
            .await
            .is_some()
    );
}

async fn wrong_current_passwords_lock_the_account(client: &Client) {
    verified_account(client, "kim", "kim@example.com", "kim-password").await;
    let session = client.login("kim", "kim-password").await.unwrap();
    let change = |current| {
        form(&[
            ("current_password", current),
            ("password", "kim-new-password"),
            ("confirm_password", "kim-new-password"),
        ])
    };
    for _ in 0..3 {
        let reply = client
            .post("/user/password", &change("wrong-password"), Some(&session))
            .await;
        assert_eq!(reply.status, Status::OK);
    }
    // With a stolen session, guessing the password here is as limited as signing in.
    let reply = client
        .post("/user/password", &change("kim-password"), Some(&session))
        .await;
    assert_eq!(reply.status, Status::OK);
    let email = form(&[
        ("email", "kim.new@example.com"),
        ("current_password", "kim-password"),
    ]);
    let reply = client.post("/user/email", &email, Some(&session)).await;
    assert_eq!(reply.status, Status::OK);
    no_mail_to("kim.new@example.com").await;
    no_mail_to("kim@example.com").await;
    assert_eq!(client.login("kim", "kim-password").await, None);
}

async fn email_changes_are_limited_by_account(client: &Client) {
    verified_account(client, "mar", "mar@example.com", "mar-password").await;
    let session = client.login("mar", "mar-password").await.unwrap();
    let request = |email| form(&[("email", email), ("current_password", "mar-password")]);
    let mut confirm = String::new();
    for email in ["mar.one@example.com", "mar.two@example.com"] {
        let reply = client
            .post("/user/email", &request(email), Some(&session))
            .await;
        assert_eq!(reply.status, Status::OK);
        confirm = link(&mail_to(email).await, "/user/email/");
        mail_to("mar@example.com").await;
    }
    // `max_email_changes = 2`: the third request sends nothing, to either address.
    let reply = client
        .post(
            "/user/email",
            &request("mar.three@example.com"),
            Some(&session),
        )
        .await;
    assert!(reply.body.contains("Too many requests"));
    no_mail_to("mar.three@example.com").await;
    no_mail_to("mar@example.com").await;

    // The refused request leaves the pending change and its link as they were.
    let reply = client.post(path(&confirm), "", None).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert!(
        client
            .login("mar.two@example.com", "mar-password")
            .await
            .is_some()
    );
}

async fn password_resets_are_limited_by_account(client: &Client) {
    verified_account(client, "nora", "nora@example.com", "nora-password").await;
    let mut reset = String::new();
    for _ in 0..3 {
        client
            .post("/user/password/reset", "email=nora%40example.com", None)
            .await;
        reset = link(&mail_to("nora@example.com").await, "/user/password/reset/");
    }
    // `max_password_resets` is 3 by default: the fourth request sends nothing, with the same
    // answer, and the last link still works.
    let reply = client
        .post("/user/password/reset", "email=nora%40example.com", None)
        .await;
    assert_eq!(reply.status, Status::OK);
    no_mail_to("nora@example.com").await;
    assert_eq!(client.get(&reset, None).await.status, Status::OK);
}

async fn requests_are_limited_by_address(client: &Client) {
    let from = |ip: [u8; 4]| {
        web::test::TestRequest::post()
            .with_extension(web::ConnectInfo(SocketAddr::from((ip, 4711))))
    };
    let reset = |ip, email: &str| {
        from(ip)
            .uri("/user/password/reset")
            .form(form(&[("email", email)]))
    };
    for _ in 0..2 {
        client.send(reset([192, 0, 2, 9], "bea@example.com")).await;
        mail_to("bea@example.com").await;
    }
    let register = |ip| {
        from(ip).uri("/user/register").form(form(&[
            ("username", "hugo"),
            ("email", "hugo@example.com"),
            ("password", "short"),
            ("confirm_password", "short"),
        ]))
    };
    let reply = client.send(register([192, 0, 2, 9])).await;
    assert!(!reply.body.contains("Too many requests"));

    // The fourth request from the same address is refused, with the same answer for resets.
    let reply = client.send(reset([192, 0, 2, 9], "ana@example.com")).await;
    assert_eq!(reply.status, Status::OK);
    no_mail_to("ana@example.com").await;
    let reply = client.send(register([192, 0, 2, 9])).await;
    assert!(reply.body.contains("Too many requests"));

    // Other addresses keep their own count.
    let reply = client.send(register([192, 0, 2, 10])).await;
    assert!(!reply.body.contains("Too many requests"));
}

async fn failed_logins_are_limited_by_address(client: &Client) {
    verified_account(client, "iris", "iris@example.com", "iris-password").await;
    let login = |ip: [u8; 4], username: &str, password: &str| {
        web::test::TestRequest::post()
            .with_extension(web::ConnectInfo(SocketAddr::from((ip, 4711))))
            .uri("/user/login")
            .form(form(&[("username", username), ("password", password)]))
    };
    // One guess on each of several accounts: none of them gets locked.
    for username in ["iris", "nobody", "carla"] {
        let reply = client
            .send(login([192, 0, 2, 20], username, "123456"))
            .await;
        assert_eq!(reply.status, Status::OK);
        assert!(!reply.body.contains("Too many requests"));
    }

    // The address is refused, even with the right password.
    let reply = client
        .send(login([192, 0, 2, 20], "iris", "iris-password"))
        .await;
    assert_eq!(reply.status, Status::OK);
    assert!(reply.body.contains("Too many requests"));

    // Other addresses keep their own count, and the account was never locked.
    let reply = client
        .send(login([192, 0, 2, 21], "iris", "iris-password"))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
}

// A route that needs a session or a permission sends an anonymous visitor to the login form, which
// returns to that route afterwards. An HTMX request gets the same login as a full-page redirect,
// returning to the page open in the browser, instead of the form inside the fragment it expected.
async fn anonymous_visitors_are_offered_to_sign_in(client: &Client) {
    let reply = client.get("/user/edit?tab=1", None).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(
        reply.location(),
        "/user/login?waypoint=%2Fuser%2Fedit%3Ftab%3D1"
    );
    // A public profile checks its permission in the handler, with the same answer.
    let reply = client.get("/user/1", None).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(reply.location(), "/user/login?waypoint=%2Fuser%2F1");

    let request = web::test::TestRequest::get()
        .uri("/admin/user/users?page=2")
        .header("hx-request", "true")
        .header(
            "hx-current-url",
            "http://localhost:8080/admin/user/users?sort=name",
        );
    let reply = client.send(request).await;
    assert_eq!(reply.status, Status::OK);
    assert!(reply.body.is_empty(), "{}", reply.body);
    assert_eq!(
        reply.header("hx-redirect"),
        "/user/login?waypoint=%2Fadmin%2Fuser%2Fusers%3Fsort%3Dname"
    );
    // Reading a page or a fragment loses nothing, so there is nothing to warn about.
    assert_eq!(reply.header("set-cookie"), "");

    // A submission returns to the page it came from: its own route may only accept `POST`.
    let submit = || {
        web::test::TestRequest::post()
            .uri("/admin/user/users/new")
            .header("host", "app.example")
    };
    let reply = client
        .send(submit().header("referer", "https://app.example/admin/user/users?page=2"))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(
        reply.location(),
        "/user/login?waypoint=%2Fadmin%2Fuser%2Fusers%3Fpage%3D2"
    );
    // The login page warns that it was not saved.
    let flash = reply.header("set-cookie").split(';').next().unwrap();
    let page = client.get("/user/login", Some(flash)).await;
    assert!(page.body.contains("Sign in to continue"), "{}", page.body);

    // Without a page to return to, or with one of another site, it signs in without a destination.
    for reply in [
        client.send(submit()).await,
        client
            .send(submit().header("referer", "https://other.example/admin/user/users"))
            .await,
    ] {
        assert_eq!(reply.status, Status::SEE_OTHER);
        assert_eq!(reply.location(), "/user/login");
        assert!(
            reply
                .header("set-cookie")
                .starts_with("__Host-pagetop_app_flash=")
        );
    }

    // With HTMX, a submission also warns, and returns to the page open in the browser.
    let reply = client
        .send(
            submit()
                .header("hx-request", "true")
                .header("hx-current-url", "https://app.example/admin/user/users"),
        )
        .await;
    assert_eq!(
        reply.header("hx-redirect"),
        "/user/login?waypoint=%2Fadmin%2Fuser%2Fusers"
    );
    assert!(
        reply
            .header("set-cookie")
            .starts_with("__Host-pagetop_app_flash=")
    );
}

// The lists of users and roles remember their search, order and page: coming back to them without
// parameters, as the back links and the redirections after saving do, restores the state, and
// "Clear" forgets it.
async fn user_and_role_lists_remember_their_state(client: &Client) {
    let admin = client.login("admin", "admin-password").await.unwrap();
    let admin_id = query_i64("SELECT id FROM users WHERE username = 'admin'", "id")
        .await
        .unwrap();
    for (list, state) in [
        ("/admin/user/users", "q=gil&sort=email&dir=desc&page=1"),
        ("/admin/user/roles", "sort=label&dir=desc&page=1"),
    ] {
        let filtered = client.get(&format!("{list}?{state}"), Some(&admin)).await;
        assert_eq!(filtered.status, Status::OK, "{list}");
        let saved = filtered.header("set-cookie").split(';').next().unwrap();
        assert!(saved.starts_with("pagetop_app_list_"), "{list}: {saved}");
        // The state belongs to the account of the session.
        assert!(saved.contains(&format!("={admin_id}:")), "{list}: {saved}");
        let cookies = format!("{admin}; {saved}");

        let back = client.get(list, Some(&cookies)).await;
        assert_eq!(back.status, Status::SEE_OTHER, "{list}");
        assert_eq!(back.location(), format!("{list}?{state}"));

        let reset = client.get(&format!("{list}?reset"), Some(&cookies)).await;
        assert_eq!(reset.location(), list);
    }
}

// Another user signs in without signing out the one at the computer: the previous session is closed
// only if the new one opens, and the new user lands on the home page. That the lists do not restore
// the filters of the previous user is checked by `user_and_role_lists_remember_their_state` and by
// the tests of `remember_query()`.
async fn users_switch_without_signing_out(client: &Client) {
    verified_account(client, "pau", "pau@example.com", "pau-password").await;
    let admin = client.login("admin", "admin-password").await.unwrap();
    let back = "/admin/user/users";
    let switch = "/user/switch?waypoint=%2Fadmin%2Fuser%2Fusers";

    // The account menu offers it, with the page where it is opened to go back when cancelling.
    let menu = client.get("/menu?tab=2", Some(&admin)).await;
    assert!(
        menu.body
            .contains(r#"href="/user/switch?waypoint=%2Fmenu%3Ftab%3D2""#),
        "{}",
        menu.body
    );
    // Also when the page is loaded with `hx-boost`, whose current URL is the page before it.
    let request = web::test::TestRequest::get()
        .uri("/menu?tab=2")
        .header("hx-request", "true")
        .header("hx-boosted", "true")
        .header("hx-current-url", "https://app.example/admin/user/users");
    let menu = client.send(with_session(request, Some(&admin))).await;
    assert!(
        menu.body
            .contains(r#"href="/user/switch?waypoint=%2Fmenu%3Ftab%3D2""#),
        "{}",
        menu.body
    );

    // The page says who is signed in, as an information message, and the form comes without
    // "Remember me" or the sign-up link, and goes back without switching.
    let page = client.get(switch, Some(&admin)).await;
    assert_eq!(page.status, Status::OK);
    assert!(page.body.contains("| Switch user</title>"), "{}", page.body);
    assert!(
        page.body
            .contains(r#"<div class="message message-info">You are signed in as Administrator."#),
        "{}",
        page.body
    );
    assert!(page.body.contains(&format!(r#"action="{switch}""#)));
    assert!(!page.body.contains(r#"name="remember""#));
    assert!(!page.body.contains(r#"href="/user/register""#));
    assert!(page.body.contains(&format!(r#"href="{back}""#)));
    // Without a session, it is the login form, which also ends on the home page.
    let page = client.get(switch, None).await;
    assert_eq!(page.status, Status::SEE_OTHER);
    assert_eq!(page.location(), "/user/login");

    // A failed attempt keeps the session open.
    let fields = form(&[("username", "pau"), ("password", "wrong-password")]);
    let reply = client.post(switch, &fields, Some(&admin)).await;
    assert_eq!(reply.status, Status::OK);
    assert!(
        reply.body.contains("Invalid username or password"),
        "{}",
        reply.body
    );
    assert!(reply.body.contains("| Switch user</title>"));
    assert_eq!(client.get("/user", Some(&admin)).await.status, Status::OK);

    // The right one closes it, ignoring "Remember me", and goes to the home page, not back to the
    // previous user's page: the new one might not have access to it.
    let fields = form(&[
        ("username", "pau"),
        ("password", "pau-password"),
        ("remember", "true"),
    ]);
    let reply = client.post(switch, &fields, Some(&admin)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(reply.location(), "/");
    assert!(!reply.header("set-cookie").contains("Max-Age"));
    let pau = reply.session_cookie().unwrap();
    assert_ne!(pau, admin);
    assert_eq!(
        client.get("/user", Some(&admin)).await.status,
        Status::SEE_OTHER
    );
    assert!(
        client
            .get("/user", Some(&pau))
            .await
            .body
            .contains("pau@example.com")
    );

    // Without a session any more (it expired with the form open), it is just a login, also to the
    // home page: whoever signs in may not be the one who opened the form. A failed attempt gives
    // the login form, which does not go back to the page either.
    let fields = form(&[("username", "pau"), ("password", "wrong-password")]);
    let reply = client.post(switch, &fields, Some(&admin)).await;
    assert_eq!(reply.status, Status::OK);
    assert!(reply.body.contains("| Sign in</title>"), "{}", reply.body);
    assert!(
        reply.body.contains(r#"action="/user/login""#),
        "{}",
        reply.body
    );
    let fields = form(&[("username", "admin"), ("password", "admin-password")]);
    let reply = client.post(switch, &fields, Some(&admin)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(reply.location(), "/");

    // Signing in again also closes the session that the browser had.
    let again = client
        .post(
            "/user/login",
            &form(&[("username", "pau"), ("password", "pau-password")]),
            Some(&pau),
        )
        .await;
    assert_eq!(again.status, Status::SEE_OTHER);
    assert_eq!(
        client.get("/user", Some(&pau)).await.status,
        Status::SEE_OTHER
    );
}

// Field with the user a form was rendered for, that every `POST` form of PageTop carries.
const MARK: &str = "pagetop_expected_user";

// The user the forms of a page were rendered for.
fn expected_user(body: &str) -> String {
    let field = r#"name="pagetop_expected_user" value=""#;
    let start = body.find(field).expect("the page has a form") + field.len();
    body[start..].split('"').next().unwrap().to_owned()
}

// Every page carries the user it was rendered for. After another user signs in on another tab of
// the same browser, what is sent from the pages of the previous one is refused (a 409 page, or a
// reload with HTMX) instead of being saved in the name of the new one; and once the previous user
// signs in again, those pages are valid again.
async fn pages_of_another_user_are_refused(client: &Client) {
    verified_account(client, "marta", "marta@example.com", "marta-password").await;
    let luis_id = verified_account(client, "luis", "luis@example.com", "luis-password").await;
    let marta = client.login("marta", "marta-password").await.unwrap();

    // Marta opens her profile on a tab.
    let profile = client.get("/user/edit", Some(&marta)).await;
    let marta_id = expected_user(&profile.body);
    let marta_key = query_i64("SELECT id FROM users WHERE username_key = 'marta'", "id").await;
    assert_eq!(Some(marta_id.parse().unwrap()), marta_key);
    let edit = form(&[
        (MARK, &marta_id),
        ("username", "marta"),
        ("display_name", "Marta Tabs"),
    ]);

    // On another tab, Luis signs in with "Switch user", whose page was rendered for her.
    let switch = client.get("/user/switch", Some(&marta)).await;
    assert_eq!(expected_user(&switch.body), marta_id);
    let fields = form(&[
        (MARK, &marta_id),
        ("username", "luis"),
        ("password", "luis-password"),
    ]);
    let reply = client
        .browser_post("/user/switch", &fields, Some(&marta))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    let luis = reply.session_cookie().unwrap();

    // Her profile form, sent now from the first tab, is not saved for Luis.
    let reply = client.browser_post("/user/edit", &edit, Some(&luis)).await;
    assert_eq!(reply.status, Status::CONFLICT);
    assert!(
        reply
            .body
            .contains("Go back, copy anything you have not saved"),
        "{}",
        reply.body
    );
    assert!(
        !client
            .get("/user", Some(&luis))
            .await
            .body
            .contains("Marta Tabs")
    );

    // Her "Sign out" (HTMX) does not sign Luis out: the page reloads as his.
    let request = web::test::TestRequest::post()
        .uri("/user/logout")
        .header("sec-fetch-site", "same-origin")
        .header("hx-request", "true")
        .header("pagetop-expected-user", &marta_id);
    let reply = client.send(with_session(request, Some(&luis))).await;
    assert_eq!(reply.status, Status::CONFLICT);
    assert_eq!(reply.header("hx-refresh"), "true");
    assert_eq!(client.get("/user", Some(&luis)).await.status, Status::OK);

    // Nor does a sign-in form that was opened before Luis signed in, without a session.
    let fields = form(&[
        (MARK, ""),
        ("username", "marta"),
        ("password", "marta-password"),
    ]);
    let reply = client
        .browser_post("/user/login", &fields, Some(&luis))
        .await;
    assert_eq!(reply.status, Status::CONFLICT);
    assert_eq!(client.get("/user", Some(&luis)).await.status, Status::OK);

    // A form without the mark, as one written by hand, is refused from a browser with a session.
    let fields = form(&[("username", "luis"), ("display_name", "Luis")]);
    let reply = client
        .browser_post("/user/edit", &fields, Some(&luis))
        .await;
    assert_eq!(reply.status, Status::CONFLICT);

    // Once Luis signs out and Marta signs in again, her profile form is valid again.
    let fields = form(&[(MARK, &luis_id)]);
    let reply = client
        .browser_post("/user/logout", &fields, Some(&luis))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    let marta = client.login("marta", "marta-password").await.unwrap();
    let reply = client.browser_post("/user/edit", &edit, Some(&marta)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert!(
        client
            .get("/user", Some(&marta))
            .await
            .body
            .contains("Marta Tabs")
    );
}

// With `hx-boost`, signing in, switching user and signing out are HTMX requests whose next page is
// for another user. They answer with a full navigation (`HX-Redirect`) and the cookie, instead of a
// `303` that HTMX would follow with the headers of the previous page, as a page of another user.
async fn htmx_sign_ins_and_outs_navigate_to_the_next_page(client: &Client) {
    verified_account(client, "nuria", "nuria@example.com", "nuria-password").await;
    verified_account(client, "oriol", "oriol@example.com", "oriol-password").await;
    // A boosted form, which sends the user of its page both in the field and in the header.
    let boosted = |uri: &str, fields: &[(&str, &str)], session: Option<&str>| {
        let expected = fields[0].1;
        let request = web::test::TestRequest::post()
            .uri(uri)
            .header("sec-fetch-site", "same-origin")
            .header("hx-request", "true")
            .header("hx-boosted", "true")
            .header("pagetop-expected-user", expected)
            .form(form(fields));
        with_session(request, session)
    };

    let fields = [
        (MARK, ""),
        ("username", "nuria"),
        ("password", "nuria-password"),
    ];
    let reply = client.send(boosted("/user/login", &fields, None)).await;
    assert_eq!(reply.status, Status::OK);
    assert_eq!(reply.header("hx-redirect"), "/");
    assert_eq!(reply.location(), "");
    let nuria = reply.session_cookie().expect("signing in sets the cookie");
    let nuria_id = expected_user(&client.get("/user/switch", Some(&nuria)).await.body);
    assert_ne!(nuria_id, "");

    let fields = [
        (MARK, nuria_id.as_str()),
        ("username", "oriol"),
        ("password", "oriol-password"),
    ];
    let reply = client
        .send(boosted("/user/switch", &fields, Some(&nuria)))
        .await;
    assert_eq!(reply.status, Status::OK);
    assert_eq!(reply.header("hx-redirect"), "/");
    let oriol = reply.session_cookie().expect("switching sets the cookie");
    let oriol_id = expected_user(&client.get("/user/switch", Some(&oriol)).await.body);
    assert_ne!(oriol_id, nuria_id);

    let fields = [(MARK, oriol_id.as_str())];
    let reply = client
        .send(boosted("/user/logout", &fields, Some(&oriol)))
        .await;
    assert_eq!(reply.status, Status::OK);
    assert_eq!(reply.header("hx-redirect"), "/user/login");
    assert!(
        reply.header("set-cookie").ends_with("; Max-Age=0"),
        "{}",
        reply.header("set-cookie")
    );
    assert_eq!(
        client.get("/user", Some(&oriol)).await.status,
        Status::SEE_OTHER
    );
}

// The search form keeps the order of the table: the list carries it in hidden fields tied to the
// form, rendered again with every update. And going back in the browser history (HTMX asks for the
// page without `HX-Request`) gets the whole page, not just the list.
async fn user_search_keeps_the_order_and_history_gets_whole_pages(client: &Client) {
    let admin = client.login("admin", "admin-password").await.unwrap();
    let uri = "/admin/user/users?sort=email&dir=desc";
    let get = |headers: &'static [(&'static str, &'static str)]| {
        let mut request = web::test::TestRequest::get().uri(uri);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        client.send(with_session(request, Some(&admin)))
    };
    let sort = r#"<input type="hidden" form="user-filter" name="sort" value="email">"#;
    let dir = r#"<input type="hidden" form="user-filter" name="dir" value="desc">"#;

    let page = get(&[]).await;
    assert_eq!(page.status, Status::OK);
    assert!(page.body.contains(r#"id="user-filter""#), "{}", page.body);
    assert!(
        page.body.contains(sort) && page.body.contains(dir),
        "{}",
        page.body
    );

    let list = get(&[("hx-request", "true")]).await;
    assert!(!list.body.contains("<html"), "{}", list.body);
    assert!(list.body.contains(r#"id="user-list""#), "{}", list.body);
    assert!(
        list.body.contains(sort) && list.body.contains(dir),
        "{}",
        list.body
    );

    let restored = get(&[("hx-history-restore-request", "true")]).await;
    assert!(restored.body.contains("<html"), "{}", restored.body);
    assert!(
        restored.body.contains(r#"id="user-filter""#),
        "{}",
        restored.body
    );
}

// A "remember me" session renews its cookie even when the response sets another one, such as the
// state of a list: otherwise the cookie would expire in the browser before the session does. But
// not when the response sets the session cookie itself, as signing out does.
async fn remembered_sessions_are_renewed_alongside_other_cookies(client: &Client) {
    let fields = form(&[
        ("username", "admin"),
        ("password", "admin-password"),
        ("remember", "true"),
    ]);
    let login = client.post("/user/login", &fields, None).await;
    assert_eq!(login.status, Status::SEE_OTHER);
    let session = login.session_cookie().expect("login sets the cookie");
    // The prefix comes from the default app name, and `secure_cookies` puts `__Host-` before it,
    // which the browser only accepts for the root path.
    assert!(
        session.starts_with("__Host-pagetop_app_session="),
        "{session}"
    );
    assert!(login.header("set-cookie").contains("; Path=/;"));

    let reply = client
        .get("/admin/user/users?q=renewal", Some(&session))
        .await;
    assert_eq!(reply.status, Status::OK);
    let cookies: Vec<&str> = reply
        .headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .collect();
    assert!(
        cookies.iter().any(|c| c.starts_with("pagetop_app_list_")),
        "{cookies:?}"
    );
    assert!(
        cookies.iter().any(|c| c.starts_with(&format!("{session};"))
            && c.contains("; Secure")
            && c.contains("Max-Age=")),
        "{cookies:?}"
    );

    // A renewal after the expiry would keep the cookie in the browser.
    let logout = client.post("/user/logout", "", Some(&session)).await;
    let name = session.split('=').next().unwrap();
    let cookies: Vec<&str> = logout
        .headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|value| value.to_str().ok())
        .filter(|c| c.starts_with(&format!("{name}=")))
        .collect();
    assert_eq!(cookies.len(), 1, "{cookies:?}");
    assert!(cookies[0].ends_with("; Max-Age=0"), "{cookies:?}");
}

// Each row asks to confirm the deletion in the dialog shared by the whole page, naming the role in
// the question and, for screen readers, in its buttons; the request goes straight to the deletion,
// without the route that used to prepare the confirmation.
async fn roles_are_deleted_after_confirming_in_the_shared_dialog(client: &Client) {
    let admin = client.login("admin", "admin-password").await.unwrap();
    let fields = form(&[("machine_name", "editors"), ("label", "Editors")]);
    let created = client
        .post("/admin/user/roles/new", &fields, Some(&admin))
        .await;
    assert_eq!(created.status, Status::SEE_OTHER);

    let list = "/admin/user/roles?sort=label&dir=asc&page=1";
    let page = client.get(list, Some(&admin)).await;
    assert_eq!(page.status, Status::OK);
    let body = &page.body;
    assert_eq!(
        body.matches(r#"id="hx-confirm-delete""#).count(),
        1,
        "{body}"
    );
    assert!(
        body.contains(
            r#"hx-confirm="Delete the role &quot;Editors&quot;? This cannot be undone.""#
        ),
        "{body}"
    );
    assert!(
        body.matches(r#"<span class="visually-hidden"> Editors</span>"#)
            .count()
            >= 3,
        "{body}"
    );

    let start = body.find(r#"hx-post="/admin/user/roles/"#).expect(body) + 9;
    let delete = &body[start..start + body[start..].find('"').unwrap()];
    let delete = delete.replace("&amp;", "&");
    // The row carries the list state, so the refreshed list keeps its order and page.
    for param in ["sort=label", "dir=asc", "page=1"] {
        assert!(delete.contains(param), "{delete}");
    }
    let id = delete
        .trim_start_matches("/admin/user/roles/")
        .split('/')
        .next()
        .unwrap();
    let removed = client
        .get(
            &format!("/admin/user/roles/{id}/delete/confirm"),
            Some(&admin),
        )
        .await;
    assert_eq!(removed.status, Status::NOT_FOUND);

    let request = web::test::TestRequest::post()
        .uri(&delete)
        .header("hx-request", "true")
        .header("cookie", admin.as_str());
    let reply = client.send(request).await;
    assert_eq!(reply.status, Status::OK);
    assert!(reply.body.contains(r#"id="role-list""#), "{}", reply.body);
    assert!(!reply.body.contains("Editors"), "{}", reply.body);
    // The dialog stays in the page, out of the refreshed list.
    assert!(!reply.body.contains("hx-confirm-delete"), "{}", reply.body);
}

// Blocking an account and granting or revoking its unrestricted access ask for confirmation in
// their own dialogs, naming the account; activating it does not. With HTMX, a failure sends the
// browser back to the edit page with the error as a message, instead of a page nested in the
// button.
async fn blocking_and_unrestricted_access_are_confirmed_naming_the_account(client: &Client) {
    let id = verified_account(client, "hana", "hana@example.com", "hana-password").await;
    let admin = client.login("admin", "admin-password").await.unwrap();
    let edit = format!("/admin/user/users/{id}/edit");

    let page = client.get(&edit, Some(&admin)).await.body;
    assert_eq!(
        page.matches(r#"id="hx-confirm-block-account""#).count(),
        1,
        "{page}"
    );
    assert!(
        page.contains(r#"data-hx-confirm="block-account""#),
        "{page}"
    );
    assert!(
        page.contains(
            r#"hx-confirm="Block the account &quot;hana&quot;? Its sessions will be closed"#
        ),
        "{page}"
    );
    assert_eq!(
        page.matches(r#"id="hx-confirm-admin-access""#).count(),
        1,
        "{page}"
    );
    assert!(
        page.contains(r#"hx-confirm="Grant unrestricted access to the account &quot;hana&quot;?"#),
        "{page}"
    );
    assert!(page.contains("Grant unrestricted access</"), "{page}");

    // Once blocked, activating it again does not ask.
    let status = format!("/admin/user/users/{id}/status");
    let reply = client.post(&status, "status=blocked", Some(&admin)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    let page = client.get(&edit, Some(&admin)).await.body;
    assert!(!page.contains("hx-confirm-block-account"), "{page}");
    assert!(!page.contains("Block the account"), "{page}");
    assert!(page.contains("hx-confirm-admin-access"), "{page}");

    // Blocking oneself fails: the browser goes back to the edit page and shows the error there.
    let users = client.get("/admin/user/users", Some(&admin)).await.body;
    let name = users.find("> admin</span>").expect(&users);
    let start = users[..name].rfind("/admin/user/users/").expect(&users);
    let own_edit = &users[start..start + users[start..].find('"').unwrap()];
    let own_status = own_edit.replace("/edit", "/status");
    let request = web::test::TestRequest::post()
        .uri(&own_status)
        .form("status=blocked")
        .header("hx-request", "true")
        .header("cookie", admin.as_str());
    let reply = client.send(request).await;
    assert_eq!(reply.status, Status::OK);
    assert_eq!(reply.header("hx-redirect"), own_edit);
    assert!(reply.body.is_empty(), "{}", reply.body);
    let flash = reply.header("set-cookie").split(';').next().unwrap();
    assert!(flash.starts_with("__Host-pagetop_app_flash="), "{flash}");
    let cookies = format!("{admin}; {flash}");
    let page = client.get(own_edit, Some(&cookies)).await.body;
    assert!(
        page.contains("You cannot block your own account."),
        "{page}"
    );
}

// The account and role fields go in a fieldset of their own, the role label comes before its
// machine name, and only the new role form loads the script that suggests that name. Permission
// tables give their first column the same width, so groups line up.
async fn admin_forms_group_their_fields_and_new_roles_suggest_a_name(client: &Client) {
    let admin = client.login("admin", "admin-password").await.unwrap();
    let script = r#"const form = document.getElementById("role-admin-form");"#;
    let position = |body: &str, needle: &str| {
        body.find(needle)
            .unwrap_or_else(|| panic!("{needle} not found in {body}"))
    };

    let new_role = client.get("/admin/user/roles/new", Some(&admin)).await;
    assert_eq!(new_role.status, Status::OK);
    let body = &new_role.body;
    assert_eq!(body.matches(script).count(), 1, "{body}");
    let fieldset = position(body, "<fieldset");
    let label = position(body, r#"name="label""#);
    let machine_name = position(body, r#"name="machine_name""#);
    assert!(fieldset < label && label < machine_name, "{body}");

    let fields = form(&[("machine_name", "reviewers"), ("label", "Reviewers")]);
    let created = client
        .post("/admin/user/roles/new", &fields, Some(&admin))
        .await;
    assert_eq!(created.status, Status::SEE_OTHER);
    let list = client.get("/admin/user/roles", Some(&admin)).await;
    let tail = &list.body[..position(&list.body, ">Reviewers<")];
    let start = tail
        .rfind("/admin/user/roles/")
        .expect("link to the new role");
    let id: String = tail[start + "/admin/user/roles/".len()..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let edit = client
        .get(&format!("/admin/user/roles/{id}/edit"), Some(&admin))
        .await;
    assert_eq!(edit.status, Status::OK);
    assert!(!edit.body.contains(script), "{}", edit.body);
    assert!(edit.body.contains("<fieldset"), "{}", edit.body);

    let new_user = client.get("/admin/user/users/new", Some(&admin)).await;
    assert_eq!(new_user.status, Status::OK);
    let body = &new_user.body;
    assert!(
        position(body, "<fieldset") < position(body, r#"name="username""#),
        "{body}"
    );

    let permissions = client.get("/admin/user/permissions", Some(&admin)).await;
    assert_eq!(permissions.status, Status::OK);
    let body = &permissions.body;
    assert!(body.contains("<tr"), "{body}");
    assert_eq!(
        body.matches(r#"style="width: 40%""#).count(),
        body.matches("<tr").count(),
        "{body}"
    );
}

// Each change fails at a write after its first one: nothing of it is kept, and the links it used up
// are still valid.
async fn interrupted_changes_leave_nothing_half_done(client: &Client) {
    let id = verified_account(client, "olga", "olga@example.com", "olga-password").await;
    let admin = client.login("admin", "admin-password").await.unwrap();
    let olga = client.login("olga", "olga-password").await.unwrap();
    // Another session, for the change of the own password, which keeps the current one.
    let other = client.login("olga", "olga-password").await.unwrap();

    // The sessions cannot be closed.
    interrupt("BEFORE DELETE ON sessions").await;
    let new_password = form(&[
        ("password", "olga-new-password"),
        ("confirm_password", "olga-new-password"),
    ]);
    let password = format!("/admin/user/users/{id}/password");
    client.post(&password, &new_password, Some(&admin)).await;
    let status = format!("/admin/user/users/{id}/status");
    client.post(&status, "status=blocked", Some(&admin)).await;
    let own = form(&[
        ("current_password", "olga-password"),
        ("password", "olga-new-password"),
        ("confirm_password", "olga-new-password"),
    ]);
    client.post("/user/password", &own, Some(&olga)).await;
    client
        .post("/user/password/reset", "email=olga%40example.com", None)
        .await;
    let reset = link(&mail_to("olga@example.com").await, "/user/password/reset/");
    client.post(path(&reset), &new_password, None).await;
    resume().await;
    assert_eq!(client.get("/user", Some(&olga)).await.status, Status::OK);
    assert_eq!(client.get("/user", Some(&other)).await.status, Status::OK);
    assert_eq!(client.login("olga", "olga-new-password").await, None);
    assert!(client.login("olga", "olga-password").await.is_some());
    let reply = client.post(path(&reset), &new_password, None).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    let session = client.login("olga", "olga-new-password").await.unwrap();

    // The roles cannot be saved: neither are the data of the same form.
    let fields = form(&[("machine_name", "crew"), ("label", "Crew")]);
    client
        .post("/admin/user/roles/new", &fields, Some(&admin))
        .await;
    let crew = query_i64("SELECT id FROM roles WHERE machine_name = 'crew'", "id")
        .await
        .unwrap()
        .to_string();
    interrupt("BEFORE INSERT ON user_roles").await;
    let edit = form(&[
        ("username", "olga"),
        ("email", "olga@example.com"),
        ("display_name", "Olga"),
        ("role_ids", &crew),
    ]);
    client
        .post(&format!("/admin/user/users/{id}/edit"), &edit, Some(&admin))
        .await;
    resume().await;
    let unnamed =
        format!("SELECT COUNT(*) AS n FROM users WHERE id = {id} AND display_name IS NULL");
    assert_eq!(query_i64(&unnamed, "n").await, Some(1));

    // The new address cannot be saved.
    let request = form(&[
        ("email", "olga.new@example.com"),
        ("current_password", "olga-new-password"),
    ]);
    client.post("/user/email", &request, Some(&session)).await;
    let confirm = link(&mail_to("olga.new@example.com").await, "/user/email/");
    mail_to("olga@example.com").await;
    interrupt("BEFORE UPDATE OF email_key ON users").await;
    client.post(path(&confirm), "", None).await;
    resume().await;
    let reply = client.post(path(&confirm), "", None).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert!(
        client
            .login("olga.new@example.com", "olga-new-password")
            .await
            .is_some()
    );

    // A new account cannot be activated.
    let fields = form(&[
        ("username", "pablo"),
        ("email", "pablo@example.com"),
        ("password", "pablo-password"),
        ("confirm_password", "pablo-password"),
    ]);
    client.post("/user/register", &fields, None).await;
    let verify = link(&mail_to("pablo@example.com").await, "/user/verify/");
    interrupt("BEFORE UPDATE OF status ON users").await;
    client.post(path(&verify), "", None).await;
    resume().await;
    let reply = client.post(path(&verify), "", None).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert!(client.login("pablo", "pablo-password").await.is_some());
}

async fn account_changes_are_audited(client: &Client) {
    let admin = client.login("admin", "admin-password").await.unwrap();
    let by = query_i64("SELECT id FROM users WHERE username_key = 'admin'", "id")
        .await
        .unwrap();
    changes();

    // A role and its permissions.
    let fields = form(&[
        ("machine_name", "scribes"),
        ("label", "Scribes"),
        ("weight", "3"),
    ]);
    let reply = client
        .post("/admin/user/roles/new", &fields, Some(&admin))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    let role = query_i64("SELECT id FROM roles WHERE machine_name = 'scribes'", "id")
        .await
        .unwrap();
    let permissions = form(&[
        ("permission_keys", "user:view_profiles"),
        ("permission_keys", "user:edit_own_profile"),
    ]);
    let uri = format!("/admin/user/roles/{role}/permissions");
    let reply = client.post(&uri, &permissions, Some(&admin)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    // Saving the same permissions changes nothing.
    client.post(&uri, &permissions, Some(&admin)).await;
    assert_eq!(
        changes(),
        [
            format!(
                "{by} roles {role} scribes create machine_name=null->\"scribes\" \
                 label=null->\"Scribes\" weight=null->3"
            ),
            format!(
                "{by} roles {role} scribes update \
                 permissions=null->[\"user:edit_own_profile\",\"user:view_profiles\"]"
            ),
        ]
    );
    // Adding one keeps when the others were granted.
    let granted_at = || async move {
        let sql = format!(
            "SELECT granted_at FROM role_permissions \
             WHERE role_id = {role} AND permission_key = 'user:view_profiles'"
        );
        let row = dbconn()
            .query_one(sea_orm::Statement::from_string(DbBackend::Sqlite, sql))
            .await
            .unwrap()
            .unwrap();
        row.try_get::<String>("", "granted_at").unwrap()
    };
    let before = granted_at().await;
    let more = form(&[
        ("permission_keys", "user:view_profiles"),
        ("permission_keys", "user:edit_own_profile"),
        ("permission_keys", "user:change_own_password"),
    ]);
    client.post(&uri, &more, Some(&admin)).await;
    assert_eq!(granted_at().await, before);
    client.post(&uri, &permissions, Some(&admin)).await;
    assert_eq!(
        changes(),
        [
            format!(
                "{by} roles {role} scribes update \
                 permissions=[\"user:edit_own_profile\",\"user:view_profiles\"]->\
                 [\"user:change_own_password\",\"user:edit_own_profile\",\"user:view_profiles\"]"
            ),
            format!(
                "{by} roles {role} scribes update \
                 permissions=[\"user:change_own_password\",\"user:edit_own_profile\",\
                 \"user:view_profiles\"]->[\"user:edit_own_profile\",\"user:view_profiles\"]"
            ),
        ]
    );

    // An account created by the administrator, with a password and the role.
    let fields = form(&[
        ("username", "quim"),
        ("email", "quim@example.com"),
        ("password", "quim-password"),
        ("confirm_password", "quim-password"),
        ("role_ids", &role.to_string()),
    ]);
    let reply = client
        .post("/admin/user/users/new", &fields, Some(&admin))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    let quim = query_i64("SELECT id FROM users WHERE username_key = 'quim'", "id")
        .await
        .unwrap();
    assert_eq!(
        changes(),
        [format!(
            "{by} users {quim} quim create username=null->\"quim\" \
             email=null->\"quim@example.com\" email_verified_at=null->\"<at>\" \
             status=null->\"active\" password=null->\"[redacted]\" roles=null->[\"scribes\"]"
        )]
    );

    // Only what changes, once: saving the same data again delivers nothing.
    let edit = format!("/admin/user/users/{quim}/edit");
    let fields = form(&[
        ("username", "quim"),
        ("email", "quim@example.com"),
        ("display_name", "Quim"),
    ]);
    let reply = client.post(&edit, &fields, Some(&admin)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    client.post(&edit, &fields, Some(&admin)).await;
    assert_eq!(
        changes(),
        [format!(
            "{by} users {quim} quim update display_name=null->\"Quim\" \
             roles=[\"scribes\"]->null"
        )]
    );

    // Blocking deactivates the account and activating it reactivates it.
    let status = format!("/admin/user/users/{quim}/status");
    client.post(&status, "status=blocked", Some(&admin)).await;
    client.post(&status, "status=active", Some(&admin)).await;
    let flag = format!("/admin/user/users/{quim}/admin");
    client.post(&flag, "is_admin=true", Some(&admin)).await;
    client.post(&flag, "is_admin=false", Some(&admin)).await;
    assert_eq!(
        changes(),
        [
            format!("{by} users {quim} quim deactivate status=\"active\"->\"blocked\""),
            format!("{by} users {quim} quim reactivate status=\"blocked\"->\"active\""),
            format!("{by} users {quim} quim update is_admin=false->true"),
            format!("{by} users {quim} quim update is_admin=true->false"),
        ]
    );

    // Of the password, only that it changed.
    let fields = form(&[
        ("password", "quim-new-password"),
        ("confirm_password", "quim-new-password"),
    ]);
    let password = format!("/admin/user/users/{quim}/password");
    client.post(&password, &fields, Some(&admin)).await;
    mail_to("quim@example.com").await;
    assert_eq!(
        changes(),
        [format!(
            "{by} users {quim} quim update password=\"[redacted]\"->\"[redacted]\""
        )]
    );

    // Self-service changes are the account's own; signing in and out is not audited.
    let session = client.login("quim", "quim-new-password").await.unwrap();
    let fields = form(&[("username", "quim"), ("display_name", "Joaquim")]);
    let reply = client.post("/user/edit", &fields, Some(&session)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    let fields = form(&[
        ("current_password", "quim-new-password"),
        ("password", "quim-own-password"),
        ("confirm_password", "quim-own-password"),
    ]);
    let reply = client.post("/user/password", &fields, Some(&session)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    mail_to("quim@example.com").await;
    client.post("/user/logout", "", Some(&session)).await;
    assert_eq!(client.login("quim", "wrong-password").await, None);
    assert_eq!(
        changes(),
        [
            format!("{quim} users {quim} quim update display_name=\"Quim\"->\"Joaquim\""),
            format!("{quim} users {quim} quim update password=\"[redacted]\"->\"[redacted]\""),
        ]
    );

    // A deleted role keeps in the audit what it had.
    let fields = form(&[("machine_name", "temps"), ("label", "Temps")]);
    client
        .post("/admin/user/roles/new", &fields, Some(&admin))
        .await;
    let temps = query_i64("SELECT id FROM roles WHERE machine_name = 'temps'", "id")
        .await
        .unwrap();
    let permissions = form(&[("permission_keys", "user:view_profiles")]);
    let uri = format!("/admin/user/roles/{temps}/permissions");
    client.post(&uri, &permissions, Some(&admin)).await;
    let uri = format!("/admin/user/roles/{temps}/delete");
    client.post(&uri, "", Some(&admin)).await;
    assert_eq!(
        changes(),
        [
            format!(
                "{by} roles {temps} temps create machine_name=null->\"temps\" \
                 label=null->\"Temps\" weight=null->0"
            ),
            format!("{by} roles {temps} temps update permissions=null->[\"user:view_profiles\"]"),
            format!(
                "{by} roles {temps} temps delete machine_name=\"temps\"->null \
                 label=\"Temps\"->null weight=0->null permissions=[\"user:view_profiles\"]->null"
            ),
        ]
    );
}

async fn changes_through_links_are_audited_as_the_account(client: &Client) {
    changes();
    let fields = form(&[
        ("username", "rosa"),
        ("email", "rosa@example.com"),
        ("password", "rosa-password"),
        ("confirm_password", "rosa-password"),
    ]);
    client.post("/user/register", &fields, None).await;
    let verify = link(&mail_to("rosa@example.com").await, "/user/verify/");
    let rosa = uid(path(&verify)).to_owned();
    client.post(path(&verify), "", None).await;
    assert_eq!(
        changes(),
        [
            format!(
                "{rosa} users {rosa} rosa create username=null->\"rosa\" \
                 email=null->\"rosa@example.com\" status=null->\"pending\" \
                 password=null->\"[redacted]\""
            ),
            format!(
                "{rosa} users {rosa} rosa update email_verified_at=null->\"<at>\" \
                 status=\"pending\"->\"active\""
            ),
        ]
    );

    // A new password from the recovery link.
    client
        .post("/user/password/reset", "email=rosa%40example.com", None)
        .await;
    let reset = link(&mail_to("rosa@example.com").await, "/user/password/reset/");
    let fields = form(&[
        ("password", "rosa-new-password"),
        ("confirm_password", "rosa-new-password"),
    ]);
    let reply = client.post(path(&reset), &fields, None).await;
    assert_eq!(reply.status, Status::SEE_OTHER);

    // Asking for a new address changes nothing; confirming it does.
    let session = client.login("rosa", "rosa-new-password").await.unwrap();
    let request = form(&[
        ("email", "rosa.new@example.com"),
        ("current_password", "rosa-new-password"),
    ]);
    client.post("/user/email", &request, Some(&session)).await;
    let confirm = link(&mail_to("rosa.new@example.com").await, "/user/email/");
    mail_to("rosa@example.com").await;
    let reply = client.post(path(&confirm), "", None).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(
        changes(),
        [
            format!("{rosa} users {rosa} rosa update password=\"[redacted]\"->\"[redacted]\""),
            format!(
                "{rosa} users {rosa} rosa update \
                 email=\"rosa@example.com\"->\"rosa.new@example.com\" \
                 email_verified_at=\"<at>\"->\"<at>\""
            ),
        ]
    );
}

async fn a_failing_auditor_undoes_every_write(client: &Client) {
    let admin = client.login("admin", "admin-password").await.unwrap();
    let toni = verified_account(client, "toni", "toni@example.com", "toni-password").await;
    let session = client.login("toni", "toni-password").await.unwrap();
    let fields = form(&[("machine_name", "ghosts"), ("label", "Ghosts")]);
    client
        .post("/admin/user/roles/new", &fields, Some(&admin))
        .await;
    let ghosts = query_i64("SELECT id FROM roles WHERE machine_name = 'ghosts'", "id")
        .await
        .unwrap();
    let fields = form(&[
        ("username", "vera"),
        ("email", "vera@example.com"),
        ("password", "vera-password"),
        ("confirm_password", "vera-password"),
    ]);
    client.post("/user/register", &fields, None).await;
    let verify = link(&mail_to("vera@example.com").await, "/user/verify/");
    changes();

    FAIL.store(true, Ordering::SeqCst);
    // Signing in is not audited, so it still works.
    assert!(client.login("toni", "toni-password").await.is_some());

    // The administration.
    let fields = form(&[("machine_name", "phantoms"), ("label", "Phantoms")]);
    client
        .post("/admin/user/roles/new", &fields, Some(&admin))
        .await;
    let edit = form(&[("label", "Spirits")]);
    let uri = format!("/admin/user/roles/{ghosts}/edit");
    client.post(&uri, &edit, Some(&admin)).await;
    let permissions = form(&[("permission_keys", "user:view_profiles")]);
    let uri = format!("/admin/user/roles/{ghosts}/permissions");
    client.post(&uri, &permissions, Some(&admin)).await;
    let uri = format!("/admin/user/roles/{ghosts}/delete");
    client.post(&uri, "", Some(&admin)).await;
    let fields = form(&[
        ("username", "wendy"),
        ("email", "wendy@example.com"),
        ("password", "wendy-password"),
        ("confirm_password", "wendy-password"),
    ]);
    client
        .post("/admin/user/users/new", &fields, Some(&admin))
        .await;
    let edit = form(&[
        ("username", "toni"),
        ("email", "toni@example.com"),
        ("display_name", "Toni"),
        ("role_ids", &ghosts.to_string()),
    ]);
    let uri = format!("/admin/user/users/{toni}/edit");
    client.post(&uri, &edit, Some(&admin)).await;
    let uri = format!("/admin/user/users/{toni}/status");
    client.post(&uri, "status=blocked", Some(&admin)).await;
    let uri = format!("/admin/user/users/{toni}/admin");
    client.post(&uri, "is_admin=true", Some(&admin)).await;
    let new_password = form(&[
        ("password", "toni-new-password"),
        ("confirm_password", "toni-new-password"),
    ]);
    let uri = format!("/admin/user/users/{toni}/password");
    client.post(&uri, &new_password, Some(&admin)).await;

    // The account itself.
    let fields = form(&[("username", "toni"), ("display_name", "Antonio")]);
    client.post("/user/edit", &fields, Some(&session)).await;
    let own = form(&[
        ("current_password", "toni-password"),
        ("password", "toni-new-password"),
        ("confirm_password", "toni-new-password"),
    ]);
    client.post("/user/password", &own, Some(&session)).await;
    let fields = form(&[
        ("username", "xavi"),
        ("email", "xavi@example.com"),
        ("password", "xavi-password"),
        ("confirm_password", "xavi-password"),
    ]);
    client.post("/user/register", &fields, None).await;
    // A link that cannot be applied is an error of the application, not a link that is not valid.
    let reply = client.post(path(&verify), "", None).await;
    assert_eq!(reply.status, Status::INTERNAL_SERVER_ERROR);
    FAIL.store(false, Ordering::SeqCst);

    // Nothing was written, and nothing was audited.
    assert_eq!(changes(), Vec::<String>::new());
    let count = |sql: &'static str| async move { query_i64(sql, "n").await.unwrap() };
    assert_eq!(
        count("SELECT COUNT(*) AS n FROM roles WHERE machine_name = 'phantoms'").await,
        0
    );
    let sql = format!(
        "SELECT COUNT(*) AS n FROM roles WHERE id = {ghosts} AND label = 'Ghosts' \
         AND NOT EXISTS (SELECT 1 FROM role_permissions WHERE role_id = {ghosts})"
    );
    assert_eq!(query_i64(&sql, "n").await, Some(1));
    assert_eq!(
        count("SELECT COUNT(*) AS n FROM users WHERE username_key IN ('wendy', 'xavi')").await,
        0
    );
    let sql = format!(
        "SELECT COUNT(*) AS n FROM users WHERE id = {toni} AND display_name IS NULL \
         AND status = 1 AND is_admin = 0 \
         AND NOT EXISTS (SELECT 1 FROM user_roles WHERE user_id = {toni})"
    );
    assert_eq!(query_i64(&sql, "n").await, Some(1));
    assert!(client.login("toni", "toni-password").await.is_some());
    let sql = "SELECT COUNT(*) AS n FROM users WHERE username_key = 'vera' AND status = 2";
    assert_eq!(query_i64(sql, "n").await, Some(1));
    // The link still works.
    let reply = client.post(path(&verify), "", None).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
}

// The buttons that follow the link to `href` in its row, or nothing if there is no such link.
fn button_row_after<'a>(body: &'a str, href: &str) -> &'a str {
    body.split(&format!("href=\"{href}\""))
        .nth(1)
        .and_then(|rest| rest.split("</div>").next())
        .unwrap_or_default()
}

async fn accounts_and_roles_show_their_history(client: &Client) {
    let admin = client.login("admin", "admin-password").await.unwrap();
    let quim = query_i64("SELECT id FROM users WHERE username_key = 'quim'", "id")
        .await
        .unwrap();
    let scribes = query_i64("SELECT id FROM roles WHERE machine_name = 'scribes'", "id")
        .await
        .unwrap();

    // The record links to its history, which shows each change in the language of the reader.
    // "Edit", "History" and "Back" go in that order in the same row of buttons.
    let history = format!("/admin/user/users/{quim}/history");
    let view = client
        .get(&format!("/admin/user/users/{quim}/view"), Some(&admin))
        .await;
    let row = button_row_after(&view.body, &format!("/admin/user/users/{quim}/edit"));
    assert!(
        button_row_after(row, &history).contains("href=\"/admin/user/users\""),
        "{}",
        view.body
    );
    let page = client.get(&history, Some(&admin)).await;
    assert_eq!(page.status, Status::OK);
    for text in [
        "History of quim",
        "<li>Display name: Quim -&gt; Joaquim</li>",
        "<li>Status: Active -&gt; Blocked</li>",
        "<li>Administrator (unrestricted access): No -&gt; Yes</li>",
        "<li>Password: (hidden) -&gt; (hidden)</li>",
        "<li>Roles: - -&gt; scribes</li>",
        "Deactivated",
        "Reactivated",
        "Created",
    ] {
        assert!(page.body.contains(text), "{text} not in {}", page.body);
    }
    assert!(!page.body.contains("$argon2"));
    // The instant when the address was verified, in the format of the language, not as stored.
    let verified = page
        .body
        .split("<li>Email verified: - -&gt; ")
        .nth(1)
        .and_then(|rest| rest.split("</li>").next())
        .unwrap_or_default();
    assert!(
        verified.contains('/') && !verified.contains('T'),
        "{}",
        page.body
    );

    // The links with providers say with whom the account may be linked and with whom it is.
    HISTORY.lock().unwrap().push((
        "users".to_owned(),
        quim.to_string(),
        audit::HistoryEntry::new(Utc::now(), audit::AuditAction::Update).with_fields(vec![
            audit::FieldChange::new(
                "identities",
                serde_json::json!({"ldap": {"pending": "quim"}}),
                serde_json::json!({"ldap": {"linked": "uid=quim"}}),
            ),
        ]),
    ));
    let page = client
        .get(&format!("{history}?lang=es-ES"), Some(&admin))
        .await;
    for text in [
        "Historial de quim",
        "<li>Estado: Activo -&gt; Bloqueado</li>",
        "<li>Origen: Cuenta local, puede vincularse con ldap (quim) -&gt; ldap: uid=quim</li>",
        "Desactivación",
    ] {
        assert!(page.body.contains(text), "{text} not in {}", page.body);
    }

    let history = format!("/admin/user/roles/{scribes}/history");
    let view = client
        .get(&format!("/admin/user/roles/{scribes}/view"), Some(&admin))
        .await;
    let row = button_row_after(&view.body, &format!("/admin/user/roles/{scribes}/edit"));
    assert!(
        button_row_after(row, &history).contains("href=\"/admin/user/roles\""),
        "{}",
        view.body
    );
    // A role of the system is not edited.
    let system = query_i64("SELECT MIN(id) AS id FROM roles WHERE locked", "id")
        .await
        .unwrap();
    let view = client
        .get(&format!("/admin/user/roles/{system}/view"), Some(&admin))
        .await;
    assert_eq!(view.status, Status::OK);
    assert!(
        !view
            .body
            .contains(&format!("/admin/user/roles/{system}/edit")),
        "{}",
        view.body
    );
    let page = client.get(&history, Some(&admin)).await;
    assert!(
        page.body
            .contains("<li>Permissions: - -&gt; user:edit_own_profile, user:view_profiles</li>"),
        "{}",
        page.body
    );

    // Only for those who manage the accounts and the roles.
    let session = client.login("quim", "quim-own-password").await.unwrap();
    let reply = client
        .get(&format!("/admin/user/users/{quim}/history"), Some(&session))
        .await;
    assert_eq!(reply.status, Status::FORBIDDEN);
    let reply = client.get(&history, Some(&session)).await;
    assert_eq!(reply.status, Status::FORBIDDEN);
}

// Who manages the accounts without being an administrator is not offered to edit the account of an
// administrator, whose edit page would deny it.
async fn records_offer_editing_only_what_can_be_managed(client: &Client) {
    let admin = client.login("admin", "admin-password").await.unwrap();
    let fields = form(&[("machine_name", "keepers"), ("label", "Keepers")]);
    let reply = client
        .post("/admin/user/roles/new", &fields, Some(&admin))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    let keepers = query_i64("SELECT id FROM roles WHERE machine_name = 'keepers'", "id")
        .await
        .unwrap()
        .to_string();
    let uri = format!("/admin/user/roles/{keepers}/permissions");
    let permissions = form(&[("permission_keys", "user:admin_users")]);
    let reply = client.post(&uri, &permissions, Some(&admin)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    let kai = verified_account(client, "kai", "kai@example.com", "kai-password").await;
    let edit = form(&[
        ("username", "kai"),
        ("email", "kai@example.com"),
        ("role_ids", &keepers),
    ]);
    let reply = client
        .post(
            &format!("/admin/user/users/{kai}/edit"),
            &edit,
            Some(&admin),
        )
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);

    let session = client.login("kai", "kai-password").await.unwrap();
    let own = format!("/admin/user/users/{kai}/edit");
    let view = client
        .get(&format!("/admin/user/users/{kai}/view"), Some(&session))
        .await;
    assert!(
        view.body.contains(&format!("href=\"{own}\"")),
        "{}",
        view.body
    );
    let root = query_i64("SELECT id FROM users WHERE username_key = 'admin'", "id")
        .await
        .unwrap();
    let view = client
        .get(&format!("/admin/user/users/{root}/view"), Some(&session))
        .await;
    assert_eq!(view.status, Status::OK);
    let edit = format!("/admin/user/users/{root}/edit");
    assert!(!view.body.contains(&edit), "{}", view.body);
    assert_eq!(
        client.get(&edit, Some(&session)).await.status,
        Status::FORBIDDEN
    );
}
