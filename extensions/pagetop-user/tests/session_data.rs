// Values that other extensions keep in the session, and the queries on the accounts that they join
// with their own tables: the roles of an account and the public data of every account, which
// `UserName` shows linked only to the profiles that can be seen.
// `config/common.toml` gives these tests an in-memory SQLite database with a single connection;
// every scenario shares it, so they run one after another in a single test.

use pagetop::prelude::*;
use pagetop_seaorm::db::*;
use pagetop_user::actions::AfterSessionResolved;
use pagetop_user::prelude::*;

use serde::Deserialize;

struct TestApp;

impl Extension for TestApp {
    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![&pagetop_user::User]
    }

    fn actions(&self) -> Vec<ActionBox> {
        actions![AfterSessionResolved::new(require_site)]
    }

    fn configure_router(&self, routes: Routes) -> Routes {
        routes
            .public_route("/test/value", web::get(read_value).post(write_value))
            .public_route("/test/write", web::get(write_from_get))
            .public_route("/test/area", web::get(async || "area"))
            .public_route("/test/name/{id}", web::get(user_name))
    }
}

// **< The test routes >****************************************************************************

#[derive(Deserialize)]
struct Key {
    key: String,
}

// A value to keep, in JSON, or none to remove the key.
#[derive(Deserialize)]
struct Entry {
    key: String,
    value: Option<String>,
}

// The value of a key in JSON, "none" if it is not there, or "anonymous" without a session.
async fn read_value(request: HttpRequest, web::Query(query): web::Query<Key>) -> String {
    match request.extension::<Account>() {
        Some(account) => account
            .session_value::<serde_json::Value>(&query.key)
            .map_or_else(|| "none".to_owned(), |value| value.to_string()),
        None => "anonymous".to_owned(),
    }
}

async fn write_value(request: HttpRequest, web::Form(entry): web::Form<Entry>) -> String {
    let result = match entry.value {
        Some(value) => {
            let value: serde_json::Value = serde_json::from_str(&value).unwrap();
            pagetop_user::session::set_value(&request, &entry.key, value).await
        }
        None => pagetop_user::session::remove_value(&request, &entry.key).await,
    };
    result.map_or_else(|err| err.to_string(), |()| "ok".to_owned())
}

async fn write_from_get(request: HttpRequest, web::Query(query): web::Query<Key>) -> String {
    let result = pagetop_user::session::set_value(&request, &query.key, 9).await;
    result.map_or_else(|err| err.to_string(), |()| "ok".to_owned())
}

// The name of an account as `UserName` shows it, with the data of `account::accounts_subquery()`.
async fn user_name(request: HttpRequest, web::Path(id): web::Path<i32>) -> String {
    let select = query::Query::select()
        .columns([
            account::Column::Id,
            account::Column::Name,
            account::Column::Status,
        ])
        .from_subquery(account::accounts_subquery(), "accounts")
        .and_where(query::Expr::col(account::Column::Id).eq(id))
        .to_owned();
    let row = fetch_one(&select).await.unwrap().unwrap();
    let mut name = UserName::of(
        row.try_get("", "id").unwrap(),
        row.try_get::<String>("", "name").unwrap(),
        account::Status::from_i16(row.try_get("", "status").unwrap()),
    );
    name.render(&mut Context::new(request)).await.into_string()
}

// Takes whoever has not chosen a site to choose one, but only in "/test/area", so that the other
// routes stay reachable.
fn require_site(request: &HttpRequest, account: &Account) -> Option<Response> {
    if request.path() != "/test/area" || account.session_value::<i32>("test.site").is_some() {
        return None;
    }
    Some(Redirect::see_other("/test/site"))
}

// **< The test client >****************************************************************************

type Status = web::http::StatusCode;

struct Reply {
    status: Status,
    headers: web::http::HeaderMap,
    body: String,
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

    async fn login(&self, username: &str, password: &str) -> String {
        let fields = format!("username={username}&password={password}");
        let reply = self.post("/user/login", &fields, None).await;
        assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
        let cookie = reply.headers["set-cookie"].to_str().unwrap();
        cookie.split(';').next().unwrap().to_owned()
    }

    // The value of `key` in the session, in JSON.
    async fn read(&self, key: &str, session: &str) -> String {
        let reply = self
            .get(&format!("/test/value?key={key}"), Some(session))
            .await;
        assert_eq!(reply.status, Status::OK);
        reply.body
    }

    // Keeps `value` (JSON, URL-encoded) with `key`, and returns "ok" or the error.
    async fn set(&self, key: &str, value: &str, session: Option<&str>) -> String {
        let fields = format!("key={key}&value={value}");
        self.post("/test/value", &fields, session).await.body
    }

    async fn remove(&self, key: &str, session: &str) -> String {
        let fields = format!("key={key}");
        self.post("/test/value", &fields, Some(session)).await.body
    }
}

async fn execute(sql: &str) {
    dbconn().execute_unprepared(sql).await.unwrap();
}

// **< Scenarios >**********************************************************************************

#[pagetop::test]
async fn session_data_and_account_queries() {
    let client = Client {
        app: Application::prepare(&TestApp).await.test(),
    };
    values_live_in_their_session(&client).await;
    values_change_only_in_unsafe_requests_within_limits(&client).await;
    unreadable_data_does_not_break_the_session(&client).await;
    account_roles_follow_the_session_rule(&client).await;
    public_account_data_reads_as_a_table().await;
    names_link_only_to_profiles_that_can_be_seen(&client).await;
}

async fn values_live_in_their_session(client: &Client) {
    // Without a session there is nowhere to keep a value.
    let reply = client.set("test.site", "3", None).await;
    assert_eq!(reply, "the request has no active session");

    let first = client.login("admin", "admin-password").await;
    assert_eq!(client.read("test.site", &first).await, "none");
    // The action sees the data of the session before the handler: no site, so to choose one.
    let reply = client.get("/test/area", Some(&first)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(reply.headers["location"], "/test/site");

    assert_eq!(client.set("test.site", "3", Some(&first)).await, "ok");
    assert_eq!(
        client.set("test.name", "%22Ana%22", Some(&first)).await,
        "ok"
    );
    assert_eq!(client.read("test.site", &first).await, "3");
    assert_eq!(client.read("test.name", &first).await, r#""Ana""#);
    let reply = client.get("/test/area", Some(&first)).await;
    assert_eq!((reply.status, reply.body.as_str()), (Status::OK, "area"));

    // A new value replaces the previous one, and a value of another type is not read as `i32`.
    assert_eq!(client.set("test.site", "4", Some(&first)).await, "ok");
    assert_eq!(client.read("test.site", &first).await, "4");
    assert_eq!(
        client.set("test.site", "%22four%22", Some(&first)).await,
        "ok"
    );
    let reply = client.get("/test/area", Some(&first)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(client.set("test.site", "4", Some(&first)).await, "ok");

    // Removing a key keeps the others; removing a missing one is not an error.
    assert_eq!(client.remove("test.name", &first).await, "ok");
    assert_eq!(client.read("test.name", &first).await, "none");
    assert_eq!(client.remove("test.name", &first).await, "ok");
    assert_eq!(client.read("test.site", &first).await, "4");

    // Each session has its own data, and a new login starts without any.
    let second = client.login("admin", "admin-password").await;
    assert_eq!(client.read("test.site", &second).await, "none");
    assert_eq!(client.read("test.site", &first).await, "4");
    let reply = client.post("/user/logout", "", Some(&first)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(client.read("test.site", &first).await, "anonymous");
    assert_eq!(
        client.set("test.site", "5", Some(&first)).await,
        "the request has no active session"
    );
    execute("DELETE FROM sessions").await;
}

async fn values_change_only_in_unsafe_requests_within_limits(client: &Client) {
    let session = client.login("admin", "admin-password").await;
    assert_eq!(client.set("test.site", "4", Some(&session)).await, "ok");

    // A GET changes nothing, so that a link from another site cannot choose for the user.
    let reply = client
        .get("/test/write?key=test.site", Some(&session))
        .await;
    assert_eq!(
        reply.body,
        "session data can only change in a request with an unsafe method, such as POST"
    );
    assert_eq!(client.read("test.site", &session).await, "4");

    // The data of a session stays small: a value that would exceed the limit is rejected and the
    // data is kept as it was.
    let large = format!("%22{}%22", "x".repeat(4100));
    let reply = client.set("test.large", &large, Some(&session)).await;
    assert_eq!(reply, "session data must be at most 4096 bytes in JSON");
    assert_eq!(client.read("test.large", &session).await, "none");
    assert_eq!(client.read("test.site", &session).await, "4");
    let fits = format!("%22{}%22", "x".repeat(4000));
    assert_eq!(client.set("test.large", &fits, Some(&session)).await, "ok");
    execute("DELETE FROM sessions").await;
}

async fn unreadable_data_does_not_break_the_session(client: &Client) {
    let session = client.login("admin", "admin-password").await;
    // Data edited by hand that is not a JSON object reads as empty, and the next value replaces it.
    for data in ["not json", "[1, 2]"] {
        execute(&format!("UPDATE sessions SET data = '{data}'")).await;
        assert_eq!(client.read("test.site", &session).await, "none");
    }
    assert_eq!(client.set("test.site", "6", Some(&session)).await, "ok");
    assert_eq!(client.read("test.site", &session).await, "6");
    execute("DELETE FROM sessions").await;
}

async fn account_roles_follow_the_session_rule(_client: &Client) {
    for sql in [
        "INSERT INTO roles (id, machine_name, label) VALUES (10, 'sales', 'Sales')",
        "INSERT INTO roles (id, machine_name, label) VALUES (11, 'sales_manager', 'Sales manager')",
        "INSERT INTO roles (id, machine_name, label) VALUES (12, 'clerk', 'Clerk')",
        "INSERT INTO users \
         (id, username, username_key, username_skeleton, email, email_key, password_hash) \
         VALUES (20, 'nora', 'nora', 'nora', 'nora@example.com', 'nora@example.com', '!'), \
                (21, 'otto', 'otto', 'otto', 'otto@example.com', 'otto@example.com', '!')",
        // "anonymous" reaches `user_roles` only by hand, and never counts for an account.
        "INSERT INTO user_roles (user_id, role_id) VALUES (20, 10), (20, 11), (20, 1), (21, 12)",
    ] {
        execute(sql).await;
    }
    let role_ids = async |user_id: i32| {
        let select = account::role_ids_subquery(user_id);
        let statement = dbconn().get_database_backend().build(&select);
        let rows = dbconn().query_all(statement).await.unwrap();
        let mut ids: Vec<i32> = rows
            .iter()
            .map(|row| row.try_get_by_index::<i32>(0).unwrap())
            .collect();
        ids.sort_unstable();
        ids
    };
    // The assigned roles and "authenticated", without those of other accounts.
    assert_eq!(role_ids(20).await, [2, 10, 11]);
    assert_eq!(role_ids(21).await, [2, 12]);
    // An account without roles still has "authenticated".
    assert_eq!(role_ids(99).await, [2]);

    // As a subquery of the application's own query, as it is meant to be used.
    execute(
        "INSERT INTO role_permissions (role_id, permission_key) \
         VALUES (10, 'test:a'), (11, 'test:b'), (12, 'test:c')",
    )
    .await;
    let select = query::Query::select()
        .column("permission_key")
        .from("role_permissions")
        .and_where(query::Expr::col("permission_key").like("test:%"))
        .and_where(query::Expr::col("role_id").in_subquery(account::role_ids_subquery(20)))
        .order_by("permission_key", query::Order::Asc)
        .to_owned();
    let statement = dbconn().get_database_backend().build(&select);
    let rows = dbconn().query_all(statement).await.unwrap();
    let keys: Vec<String> = rows
        .iter()
        .map(|row| row.try_get_by_index::<String>(0).unwrap())
        .collect();
    assert_eq!(keys, ["test:a", "test:b"]);
}

async fn public_account_data_reads_as_a_table() {
    for sql in [
        "INSERT INTO users \
         (id, username, username_key, username_skeleton, email, email_key, password_hash, \
          display_name, status) \
         VALUES (30, 'aperez', 'aperez', 'aperez', 'ana@example.com', 'ana@example.com', '!', \
                 'Ana Pérez', 1), \
                (31, 'zoe', 'zoe', 'zoe', 'zoe@example.com', 'zoe@example.com', '!', NULL, 1), \
                (32, 'lruiz', 'lruiz', 'lruiz', 'luis@example.com', 'luis@example.com', '!', \
                 'Luis Ruiz', 0)",
        "CREATE TABLE comments (id INTEGER PRIMARY KEY, user_id INTEGER, editor_id INTEGER, \
         body TEXT)",
        // The last one by an account that does not exist.
        "INSERT INTO comments (id, user_id, editor_id, body) \
         VALUES (1, 30, 31, 'first'), (2, 31, NULL, 'second'), (3, 32, 30, 'third'), \
                (4, 99, NULL, 'orphan')",
    ] {
        execute(sql).await;
    }

    // In the FROM, with the conditions and the order outside: the visible name or, without it, the
    // username, and every status, blocked included.
    let select = query::Query::select()
        .columns([
            account::Column::Id,
            account::Column::Name,
            account::Column::Status,
        ])
        .from_subquery(account::accounts_subquery(), "accounts")
        .and_where(query::Expr::col(account::Column::Id).between(30, 32))
        .order_by(account::Column::Name, query::Order::Asc)
        .to_owned();
    let accounts: Vec<(i32, String, i16)> = fetch_all(&select)
        .await
        .unwrap()
        .iter()
        .map(|row| {
            (
                row.try_get("", "id").unwrap(),
                row.try_get("", "name").unwrap(),
                row.try_get("", "status").unwrap(),
            )
        })
        .collect();
    let (active, blocked) = (
        account::Status::Active.as_i16(),
        account::Status::Blocked.as_i16(),
    );
    assert_eq!(
        accounts,
        [
            (30, "Ana Pérez".to_owned(), active),
            (32, "Luis Ruiz".to_owned(), blocked),
            (31, "zoe".to_owned(), active),
        ]
    );

    // Joined twice in the same query, each time with its own alias, as the author and the editor of
    // each comment; without an account, no name.
    const COMMENTS: &str = "comments";
    const AUTHORS: &str = "authors";
    const EDITORS: &str = "editors";
    let account_of = |alias: &'static str, column: &'static str| {
        query::Expr::col((alias, account::Column::Id)).equals((COMMENTS, column))
    };
    let select = query::Query::select()
        .column((COMMENTS, "body"))
        .expr_as(query::Expr::col((AUTHORS, account::Column::Name)), "author")
        .expr_as(query::Expr::col((EDITORS, account::Column::Name)), "editor")
        .from(COMMENTS)
        .join_subquery(
            query::JoinType::LeftJoin,
            account::accounts_subquery(),
            AUTHORS,
            account_of(AUTHORS, "user_id"),
        )
        .join_subquery(
            query::JoinType::LeftJoin,
            account::accounts_subquery(),
            EDITORS,
            account_of(EDITORS, "editor_id"),
        )
        .order_by((COMMENTS, "id"), query::Order::Asc)
        .to_owned();
    let comments: Vec<(String, Option<String>, Option<String>)> = fetch_all(&select)
        .await
        .unwrap()
        .iter()
        .map(|row| {
            (
                row.try_get("", "body").unwrap(),
                row.try_get("", "author").unwrap(),
                row.try_get("", "editor").unwrap(),
            )
        })
        .collect();
    let name = |name: &str| Some(name.to_owned());
    assert_eq!(
        comments,
        [
            ("first".to_owned(), name("Ana Pérez"), name("zoe")),
            ("second".to_owned(), name("zoe"), None),
            ("third".to_owned(), name("Luis Ruiz"), name("Ana Pérez")),
            ("orphan".to_owned(), None, None),
        ]
    );

    // Inside an IN: the comments of the accounts that are not blocked.
    let not_blocked = query::Query::select()
        .column(account::Column::Id)
        .from_subquery(account::accounts_subquery(), "accounts")
        .and_where(query::Expr::col(account::Column::Status).ne(account::Status::Blocked.as_i16()))
        .to_owned();
    let select = query::Query::select()
        .column("body")
        .from(COMMENTS)
        .and_where(query::Expr::col("user_id").in_subquery(not_blocked))
        .order_by("id", query::Order::Asc)
        .to_owned();
    let bodies: Vec<String> = fetch_all(&select)
        .await
        .unwrap()
        .iter()
        .map(|row| row.try_get("", "body").unwrap())
        .collect();
    assert_eq!(bodies, ["first", "second"]);
}

// `UserName` links an account to its profile only for whoever can open it, so a link never leads to
// an error page: the profile of an account that is not active needs `user:admin_users` as well.
// With the accounts of the previous scenario: Ana (30) is active and Luis (32) is blocked.
async fn names_link_only_to_profiles_that_can_be_seen(client: &Client) {
    let hash = pagetop_user::password::hash_password("Test-Pass-1!").unwrap();
    for sql in [
        "INSERT INTO roles (id, machine_name, label) \
         VALUES (20, 'viewers', 'Viewers'), (21, 'managers', 'Managers'), (22, 'clerks', 'Clerks')"
            .to_owned(),
        "INSERT INTO role_effective_permissions (role_id, permission_key) \
         VALUES (20, 'user:view_profiles'), (21, 'user:view_profiles'), \
                (21, 'user:admin_users'), (22, 'user:admin_users')"
            .to_owned(),
        format!(
            "INSERT INTO users \
             (id, username, username_key, username_skeleton, email, email_key, password_hash, \
              email_verified_at) \
             VALUES (40, 'vera', 'vera', 'vera', 'vera@example.com', 'vera@example.com', '{hash}', \
                     CURRENT_TIMESTAMP), \
                    (41, 'max', 'max', 'max', 'max@example.com', 'max@example.com', '{hash}', \
                     CURRENT_TIMESTAMP), \
                    (42, 'cleo', 'cleo', 'cleo', 'cleo@example.com', 'cleo@example.com', \
                     '{hash}', CURRENT_TIMESTAMP)"
        ),
        "INSERT INTO user_roles (user_id, role_id) VALUES (40, 20), (41, 21), (42, 22)".to_owned(),
    ] {
        execute(&sql).await;
    }
    // Whether the name links to the profile, and how the profile answers.
    let seen = async |id: i32, session: &str| {
        let name = client.get(&format!("/test/name/{id}"), Some(session)).await;
        assert_eq!(name.status, Status::OK, "{}", name.body);
        let profile = client.get(&format!("/user/{id}"), Some(session)).await;
        (name.body.starts_with("<a "), profile.status)
    };

    // With `user:view_profiles`, only the profiles of the active accounts.
    let viewer = client.login("vera", "Test-Pass-1!").await;
    assert_eq!(seen(30, &viewer).await, (true, Status::OK));
    assert_eq!(seen(32, &viewer).await, (false, Status::NOT_FOUND));
    // With `user:admin_users` as well, every profile.
    let manager = client.login("max", "Test-Pass-1!").await;
    assert_eq!(seen(30, &manager).await, (true, Status::OK));
    assert_eq!(seen(32, &manager).await, (true, Status::OK));
    // `user:admin_users` alone does not open any profile.
    let clerk = client.login("cleo", "Test-Pass-1!").await;
    assert_eq!(seen(30, &clerk).await, (false, Status::FORBIDDEN));
    assert_eq!(seen(32, &clerk).await, (false, Status::FORBIDDEN));
}
