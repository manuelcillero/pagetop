// Permission bundles: named sets of permissions that roles include, so that a change in a bundle
// reaches every role that includes it. `config/common.toml` gives these tests an in-memory SQLite
// database with a single connection; every scenario shares it, so they run one after another in a
// single test. An auditor keeps in memory the changes that reach it, to check what is audited.

use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use std::sync::Mutex;

struct TestApp;

impl Extension for TestApp {
    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![&pagetop_user::User]
    }

    fn actions(&self) -> Vec<ActionBox> {
        actions![
            action::auth::DeclarePermissions::new(declare_permissions),
            audit::DeclareAuditors::new(declare_auditors),
            audit::DeclareHistorySources::new(declare_history_sources),
        ]
    }

    fn configure_router(&self, routes: Routes) -> Routes {
        routes.route(
            "/test/read",
            Access::Permission(&TestPermission::Read),
            web::get(async || "read"),
        )
    }
}

#[derive(Clone, Copy, Debug)]
enum TestPermission {
    Read,
    Write,
}

impl Permission for TestPermission {
    fn key(&self) -> CowStr {
        match self {
            Self::Read => "test:read".into(),
            Self::Write => "test:write".into(),
        }
    }
}

fn declare_permissions(registry: &mut PermissionRegistry) {
    registry.register(&TestPermission::Read);
    registry.register(&TestPermission::Write);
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
    async fn send(&self, request: web::test::TestRequest, session: Option<&str>) -> Reply {
        let request = match session {
            Some(cookie) => request.header("cookie", cookie),
            None => request,
        };
        let response = web::test::send_request(&self.app, request.to_request()).await;
        let status = response.status();
        let body = web::test::read_body_text(response).await;
        Reply { status, body }
    }

    async fn get(&self, uri: &str, session: Option<&str>) -> Reply {
        self.send(web::test::TestRequest::get().uri(uri), session)
            .await
    }

    async fn post(&self, uri: &str, fields: &[(&str, &str)], session: Option<&str>) -> Reply {
        let request = web::test::TestRequest::post().uri(uri).form(form(fields));
        self.send(request, session).await
    }

    // Posts as an HTMX request, as the delete buttons of the lists do.
    async fn post_htmx(&self, uri: &str, session: &str) -> Reply {
        let request = web::test::TestRequest::post()
            .uri(uri)
            .header("hx-request", "true");
        self.send(request, Some(session)).await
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

    // Whether the session (or a visitor without one) may read `/test/read`.
    async fn can_read(&self, session: Option<&str>) -> bool {
        let reply = self.get("/test/read", session).await;
        match reply.status {
            Status::OK => true,
            // Denied: forbidden with a session, offered to sign in without one.
            Status::FORBIDDEN | Status::SEE_OTHER => false,
            status => panic!("unexpected status {status}"),
        }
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

async fn query_i64(sql: &str) -> i64 {
    let row = dbconn()
        .query_one(sea_orm::Statement::from_string(
            DbBackend::Sqlite,
            sql.to_owned(),
        ))
        .await
        .unwrap()
        .expect("a row");
    row.try_get_by_index::<i64>(0).unwrap()
}

// The effective permissions of a role, in order.
async fn effective(role: i64) -> Vec<String> {
    let sql = format!(
        "SELECT permission_key FROM role_effective_permissions WHERE role_id = {role} \
         ORDER BY permission_key"
    );
    let rows = dbconn()
        .query_all(sea_orm::Statement::from_string(DbBackend::Sqlite, sql))
        .await
        .unwrap();
    rows.iter()
        .map(|row| row.try_get_by_index::<String>(0).unwrap())
        .collect()
}

// Creates a bundle with `permissions`, and returns its id.
async fn create_bundle(client: &Client, admin: &str, name: &str, permissions: &[&str]) -> i64 {
    let label = name.to_uppercase();
    let mut fields = vec![("machine_name", name), ("label", label.as_str())];
    fields.extend(permissions.iter().map(|key| ("permission_keys", *key)));
    let reply = client
        .post("/admin/user/bundles/new", &fields, Some(admin))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    query_i64(&format!(
        "SELECT id FROM permission_bundles WHERE machine_name = '{name}'"
    ))
    .await
}

// Replaces the permissions of a bundle.
async fn edit_bundle(client: &Client, admin: &str, bundle: i64, permissions: &[&str]) {
    let label = query_label(bundle).await;
    let mut fields = vec![("label", label.as_str())];
    fields.extend(permissions.iter().map(|key| ("permission_keys", *key)));
    let uri = format!("/admin/user/bundles/{bundle}/edit");
    let reply = client.post(&uri, &fields, Some(admin)).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
}

async fn query_label(bundle: i64) -> String {
    let sql = format!("SELECT label FROM permission_bundles WHERE id = {bundle}");
    let row = dbconn()
        .query_one(sea_orm::Statement::from_string(DbBackend::Sqlite, sql))
        .await
        .unwrap()
        .unwrap();
    row.try_get_by_index::<String>(0).unwrap()
}

// Creates a role, and returns its id.
async fn create_role(client: &Client, admin: &str, name: &str) -> i64 {
    let label = name.to_uppercase();
    let fields = [("machine_name", name), ("label", label.as_str())];
    let reply = client
        .post("/admin/user/roles/new", &fields, Some(admin))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    query_i64(&format!(
        "SELECT id FROM roles WHERE machine_name = '{name}'"
    ))
    .await
}

// Replaces the own permissions and the bundles of a role, and returns the reply.
async fn set_grants(
    client: &Client,
    admin: &str,
    role: i64,
    permissions: &[&str],
    bundles: &[i64],
) -> Reply {
    let bundles: Vec<String> = bundles.iter().map(i64::to_string).collect();
    let mut fields: Vec<(&str, &str)> = permissions
        .iter()
        .map(|key| ("permission_keys", *key))
        .collect();
    fields.extend(bundles.iter().map(|id| ("bundle_ids", id.as_str())));
    let uri = format!("/admin/user/roles/{role}/permissions");
    client.post(&uri, &fields, Some(admin)).await
}

// Creates an active account with the role, and returns its session.
async fn account_with(client: &Client, admin: &str, username: &str, role: i64) -> String {
    let email = format!("{username}@example.com");
    let password = format!("{username}-password");
    let role = role.to_string();
    let fields = [
        ("username", username),
        ("email", email.as_str()),
        ("password", password.as_str()),
        ("confirm_password", password.as_str()),
        ("role_ids", role.as_str()),
    ];
    let reply = client
        .post("/admin/user/users/new", &fields, Some(admin))
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    client.login(username, &password).await
}

// **< The scenarios >******************************************************************************

#[pagetop::test]
async fn permission_bundles() {
    let client = Client {
        app: Application::prepare(&TestApp).await.test(),
    };
    the_seed_fills_the_effective_permissions().await;
    let admin = client.login("admin", "admin-password").await;
    bundles_reach_the_roles_that_include_them(&client, &admin).await;
    bundles_in_use_are_not_deleted(&client, &admin).await;
    visitors_get_the_bundles_of_anonymous(&client, &admin).await;
    forms_show_what_cannot_be_saved(&client, &admin).await;
    the_order_is_saved_as_painted(&client, &admin).await;
    bundles_require_the_permission_to_grant_permissions(&client, &admin).await;
}

async fn the_seed_fills_the_effective_permissions() {
    assert_eq!(
        effective(2).await,
        ["user:change_own_password", "user:edit_own_profile"]
    );
    // The administrator of the seed is not audited.
    assert_eq!(changes(), Vec::<String>::new());
}

async fn bundles_reach_the_roles_that_include_them(client: &Client, admin: &str) {
    let by = query_i64("SELECT id FROM users WHERE username_key = 'admin'").await;
    let readers = create_bundle(client, admin, "readers", &["test:read"]).await;
    assert_eq!(
        changes(),
        [format!(
            "{by} permission_bundles {readers} readers create machine_name=null->\"readers\" \
             label=null->\"READERS\" display_order=null->0 permissions=null->[\"test:read\"]"
        )]
    );
    let staff = create_role(client, admin, "staff").await;
    let ona = account_with(client, admin, "ona", staff).await;
    changes();
    assert!(!client.can_read(Some(&ona)).await);

    // Including the bundle in the role grants its permissions.
    let reply = set_grants(client, admin, staff, &[], &[readers]).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(
        changes(),
        [format!(
            "{by} roles {staff} staff update bundles=null->[\"readers\"]"
        )]
    );
    assert!(client.can_read(Some(&ona)).await);
    assert_eq!(effective(staff).await, ["test:read"]);

    // The record of the role shows its bundles and where each permission comes from, and its
    // permissions form marks the bundle and the permissions it already gives.
    let view = client
        .get(&format!("/admin/user/roles/{staff}/view"), Some(admin))
        .await;
    assert_eq!(view.status, Status::OK);
    assert!(
        view.body.contains("<td>Permission bundles</td>"),
        "{}",
        view.body
    );
    assert!(view.body.contains("<td>READERS</td>"), "{}", view.body);
    assert!(view.body.contains(">Origin</th>"), "{}", view.body);
    let permissions = client
        .get(
            &format!("/admin/user/roles/{staff}/permissions"),
            Some(admin),
        )
        .await;
    assert!(
        permissions.body.contains("test:read) - also in: READERS"),
        "{}",
        permissions.body
    );
    let bundle_box = format!(r#"name="bundle_ids" value="{readers}" checked"#);
    assert!(
        permissions.body.contains(&bundle_box),
        "{}",
        permissions.body
    );

    // A role with only its own permissions shows neither bundles nor where its permissions come
    // from, as before there were bundles.
    let solo = create_role(client, admin, "solo").await;
    set_grants(client, admin, solo, &["test:read"], &[]).await;
    changes();
    let view = client
        .get(&format!("/admin/user/roles/{solo}/view"), Some(admin))
        .await;
    assert!(view.body.contains("test:read"), "{}", view.body);
    assert!(
        !view.body.contains("<td>Permission bundles</td>"),
        "{}",
        view.body
    );
    assert!(!view.body.contains(">Origin</th>"), "{}", view.body);

    // The bundle says whom it reaches, and links to the roles that include it.
    let view = client
        .get(&format!("/admin/user/bundles/{readers}/view"), Some(admin))
        .await;
    assert_eq!(view.status, Status::OK);
    assert!(
        view.body.contains("Included in one role, with one user."),
        "{}",
        view.body
    );
    let role_link = format!(r#"href="/admin/user/roles/{staff}/view""#);
    assert!(view.body.contains(&role_link), "{}", view.body);
    let list = client.get("/admin/user/bundles", Some(admin)).await;
    assert!(list.body.contains("<td>readers</td>"), "{}", list.body);

    // A change in the bundle reaches the role on saving, and is audited only in the bundle.
    edit_bundle(client, admin, readers, &["test:write"]).await;
    assert_eq!(
        changes(),
        [format!(
            "{by} permission_bundles {readers} readers update \
             permissions=[\"test:read\"]->[\"test:write\"]"
        )]
    );
    assert!(!client.can_read(Some(&ona)).await);
    assert_eq!(effective(staff).await, ["test:write"]);

    // A permission can be the role's own and come from a bundle too: removing it from the bundle
    // leaves it in the role, and the other way round.
    set_grants(client, admin, staff, &["test:read"], &[readers]).await;
    edit_bundle(client, admin, readers, &["test:read", "test:write"]).await;
    assert_eq!(effective(staff).await, ["test:read", "test:write"]);
    set_grants(client, admin, staff, &[], &[readers]).await;
    assert!(client.can_read(Some(&ona)).await);
    set_grants(client, admin, staff, &["test:read"], &[readers]).await;
    edit_bundle(client, admin, readers, &["test:write"]).await;
    assert!(client.can_read(Some(&ona)).await);
    changes();

    // The history of the role shows its bundles.
    let history = client
        .get(&format!("/admin/user/roles/{staff}/history"), Some(admin))
        .await;
    assert!(
        history.body.contains("Permission bundles"),
        "{}",
        history.body
    );
    let history = client
        .get(
            &format!("/admin/user/bundles/{readers}/history"),
            Some(admin),
        )
        .await;
    assert_eq!(history.status, Status::OK);
    assert!(history.body.contains("Permissions"), "{}", history.body);
}

async fn bundles_in_use_are_not_deleted(client: &Client, admin: &str) {
    let by = query_i64("SELECT id FROM users WHERE username_key = 'admin'").await;
    let staff = query_i64("SELECT id FROM roles WHERE machine_name = 'staff'").await;
    let readers =
        query_i64("SELECT id FROM permission_bundles WHERE machine_name = 'readers'").await;

    let delete = format!("/admin/user/bundles/{readers}/delete");
    let reply = client.post_htmx(&delete, admin).await;
    assert_eq!(reply.status, Status::OK);
    assert!(
        reply
            .body
            .contains("This bundle is included in some role and cannot be deleted."),
        "{}",
        reply.body
    );
    let reply = client.post(&delete, &[], Some(admin)).await;
    assert_eq!(reply.status, Status::BAD_REQUEST);
    assert_eq!(changes(), Vec::<String>::new());

    // Once no role includes it, it is deleted with what it had.
    set_grants(client, admin, staff, &["test:read"], &[]).await;
    changes();
    let reply = client.post(&delete, &[], Some(admin)).await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(
        changes(),
        [format!(
            "{by} permission_bundles {readers} readers delete machine_name=\"readers\"->null \
             label=\"READERS\"->null display_order=0->null permissions=[\"test:write\"]->null"
        )]
    );

    // Deleting a role takes its bundles and its effective permissions with it.
    let writers = create_bundle(client, admin, "writers", &["test:write"]).await;
    let temps = create_role(client, admin, "temps").await;
    set_grants(client, admin, temps, &["test:read"], &[writers]).await;
    assert_eq!(effective(temps).await, ["test:read", "test:write"]);
    let reply = client
        .post(
            &format!("/admin/user/roles/{temps}/delete"),
            &[],
            Some(admin),
        )
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(effective(temps).await, Vec::<String>::new());
    let included = format!("SELECT COUNT(*) FROM role_bundles WHERE role_id = {temps}");
    assert_eq!(query_i64(&included).await, 0);
    // And the bundle, now unused, can be deleted.
    let reply = client
        .post(
            &format!("/admin/user/bundles/{writers}/delete"),
            &[],
            Some(admin),
        )
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    changes();
}

async fn visitors_get_the_bundles_of_anonymous(client: &Client, admin: &str) {
    assert!(!client.can_read(None).await);
    let public = create_bundle(client, admin, "public", &["test:read"]).await;
    let reply = set_grants(client, admin, 1, &[], &[public]).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    // The permissions of "anonymous" kept in memory are discarded at once.
    assert!(client.can_read(None).await);

    let view = client
        .get(&format!("/admin/user/bundles/{public}/view"), Some(admin))
        .await;
    assert!(
        view.body
            .contains("It also reaches whoever has not signed in"),
        "{}",
        view.body
    );

    // Also when the change comes from the bundle.
    edit_bundle(client, admin, public, &["test:write"]).await;
    assert!(!client.can_read(None).await);
    edit_bundle(client, admin, public, &["test:read"]).await;
    assert!(client.can_read(None).await);

    set_grants(client, admin, 1, &[], &[]).await;
    assert!(!client.can_read(None).await);

    // A bundle in "authenticated" reaches every account.
    let own = ["user:change_own_password", "user:edit_own_profile"];
    set_grants(client, admin, 2, &own, &[public]).await;
    let view = client
        .get(&format!("/admin/user/bundles/{public}/view"), Some(admin))
        .await;
    assert!(
        view.body
            .contains(r#"Included in the "Authenticated" role: it reaches every account."#),
        "{}",
        view.body
    );
    set_grants(client, admin, 2, &own, &[]).await;
    assert_eq!(effective(2).await, own);
    changes();
}

async fn forms_show_what_cannot_be_saved(client: &Client, admin: &str) {
    let staff = query_i64("SELECT id FROM roles WHERE machine_name = 'staff'").await;
    let reply = set_grants(client, admin, staff, &[], &[99_999]).await;
    assert_eq!(reply.status, Status::OK);
    assert!(
        reply.body.contains("Permission bundle not found."),
        "{}",
        reply.body
    );

    for (fields, message) in [
        (
            [("machine_name", "public"), ("label", "Other")],
            "This machine name is already taken.",
        ),
        (
            [("machine_name", "Bad Name"), ("label", "Bad")],
            "Machine name may only contain",
        ),
        (
            [("machine_name", "blank"), ("label", " ")],
            "The label must not be blank",
        ),
    ] {
        let reply = client
            .post("/admin/user/bundles/new", &fields, Some(admin))
            .await;
        assert_eq!(reply.status, Status::OK);
        assert!(reply.body.contains(message), "{message}: {}", reply.body);
    }
    let fields = [
        ("machine_name", "unknown"),
        ("label", "Unknown"),
        ("permission_keys", "test:none"),
    ];
    let reply = client
        .post("/admin/user/bundles/new", &fields, Some(admin))
        .await;
    assert!(
        reply.body.contains("Unknown permission key."),
        "{}",
        reply.body
    );

    // Editing comes back with what was sent and with whom the bundle reaches.
    let public = query_i64("SELECT id FROM permission_bundles WHERE machine_name = 'public'").await;
    let fields = [("label", " "), ("permission_keys", "test:write")];
    let reply = client
        .post(
            &format!("/admin/user/bundles/{public}/edit"),
            &fields,
            Some(admin),
        )
        .await;
    assert_eq!(reply.status, Status::OK);
    for text in [
        "The label must not be blank",
        r#"name="permission_keys" value="test:write" checked"#,
        "This bundle is not included in any role.",
    ] {
        assert!(reply.body.contains(text), "{text}: {}", reply.body);
    }
    let reply = client
        .post(
            "/admin/user/bundles/99999/edit",
            &[("label", "Ghost")],
            Some(admin),
        )
        .await;
    assert_eq!(reply.status, Status::NOT_FOUND);

    // Nothing was written.
    assert_eq!(query_label(public).await, "PUBLIC");
    assert_eq!(changes(), Vec::<String>::new());
}

// The order of a role and of a bundle is painted with the name that the server reads: with another
// one, it would be saved as 0 without any error.
async fn the_order_is_saved_as_painted(client: &Client, admin: &str) {
    let by = query_i64("SELECT id FROM users WHERE username_key = 'admin'").await;
    let role = create_role(client, admin, "ordered").await;
    let bundle = create_bundle(client, admin, "ordered", &[]).await;
    changes();
    for (path, table, id) in [
        ("roles", "roles", role),
        ("bundles", "permission_bundles", bundle),
    ] {
        let edit = format!("/admin/user/{path}/{id}/edit");
        let fields = [("label", "ORDERED"), ("display_order", "-4")];
        let reply = client.post(&edit, &fields, Some(admin)).await;
        assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
        assert_eq!(
            changes(),
            [format!(
                "{by} {table} {id} ordered update display_order=0->-4"
            )]
        );
        let page = client.get(&edit, Some(admin)).await;
        assert!(
            page.body.contains(r#"name="display_order" value="-4""#),
            "{}",
            page.body
        );
    }
}

async fn bundles_require_the_permission_to_grant_permissions(client: &Client, admin: &str) {
    let public = query_i64("SELECT id FROM permission_bundles WHERE machine_name = 'public'").await;
    let managers = create_role(client, admin, "managers").await;
    set_grants(client, admin, managers, &["user:admin_roles"], &[]).await;
    let rui = account_with(client, admin, "rui", managers).await;

    let new = [("machine_name", "mine"), ("label", "Mine")];
    let edit = format!("/admin/user/bundles/{public}/edit");
    let grants = format!("/admin/user/roles/{managers}/permissions");
    let include = [("bundle_ids", &*public.to_string())];
    let denied = [
        client.get("/admin/user/bundles", Some(&rui)).await,
        client
            .post("/admin/user/bundles/new", &new, Some(&rui))
            .await,
        client.post(&edit, &[("label", "Mine")], Some(&rui)).await,
        client.post(&grants, &include, Some(&rui)).await,
    ];
    for reply in denied {
        assert_eq!(reply.status, Status::FORBIDDEN);
    }
    // The list of roles offers to manage the permissions of a role only to who may grant them.
    let grants_link = format!(r#"href="{grants}""#);
    let reply = client.get("/admin/user/roles", Some(&rui)).await;
    assert_eq!(reply.status, Status::OK);
    assert!(!reply.body.contains(&grants_link), "{}", reply.body);

    set_grants(
        client,
        admin,
        managers,
        &["user:admin_roles", "user:admin_permissions"],
        &[],
    )
    .await;
    let reply = client.get("/admin/user/bundles", Some(&rui)).await;
    assert_eq!(reply.status, Status::OK);
    let reply = client.get("/admin/user/roles", Some(&rui)).await;
    assert!(reply.body.contains(&grants_link), "{}", reply.body);

    // The record of a bundle links to the roles that include it only for who may manage roles.
    let auditors = create_role(client, admin, "auditors").await;
    set_grants(
        client,
        admin,
        auditors,
        &["user:admin_permissions"],
        &[public],
    )
    .await;
    let eva = account_with(client, admin, "eva", auditors).await;
    let view = format!("/admin/user/bundles/{public}/view");
    let role_link = format!(r#"href="/admin/user/roles/{auditors}/view""#);
    let reply = client.get(&view, Some(&eva)).await;
    assert_eq!(reply.status, Status::OK);
    assert!(reply.body.contains("AUDITORS"), "{}", reply.body);
    assert!(!reply.body.contains(&role_link), "{}", reply.body);
    let reply = client.get(&view, Some(&rui)).await;
    assert!(reply.body.contains(&role_link), "{}", reply.body);
    changes();
}
