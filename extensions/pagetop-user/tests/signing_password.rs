// Signing with the password: without `[user.signing] enabled`, the signing field asks for the
// password of the user of the session, and no signing code is offered anywhere. The other tests use
// signing codes, so this one writes its own configuration (`CONFIG_DIR`).

use pagetop::prelude::*;
use pagetop_seaorm::db::*;
use pagetop_user::component::SigningField;
use pagetop_user::permission::UserPermission;
use pagetop_user::signing::{self, SigningError, SigningInput};

use std::sync::Mutex;

struct TestApp;

impl Extension for TestApp {
    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![&pagetop_user::User]
    }

    fn configure_router(&self, routes: Routes) -> Routes {
        routes.route(
            "/note",
            Access::Authenticated,
            web::get(note_get).post(note_post),
        )
    }
}

// Notes saved: who signed them and their text.
static SIGNED: Mutex<Vec<(i32, String)>> = Mutex::new(Vec::new());

#[derive(AutoDefault, serde::Deserialize)]
struct NoteForm {
    #[serde(default)]
    text: String,
    #[serde(flatten)]
    signing: SigningInput,
}

async fn note_get(request: HttpRequest) -> Response {
    note_page(request, &NoteForm::default(), None).await
}

async fn note_post(request: HttpRequest, web::Form(form): web::Form<NoteForm>) -> Response {
    let signer = match signing::confirm(&request, &form.signing).await {
        Ok(signer) => signer,
        Err(err) => return note_page(request, &form, Some(err)).await,
    };
    if !signer.has_permission(&UserPermission::EditOwnProfile) {
        return note_page(request, &form, Some(signer.not_allowed())).await;
    }
    SIGNED
        .lock()
        .unwrap()
        .push((signer.user_id(), form.text.clone()));
    let cx = Context::new(request.clone());
    signer.respond(&request, cx.route("/")).await
}

async fn note_page(request: HttpRequest, form: &NoteForm, error: Option<SigningError>) -> Response {
    let text = form.text.clone();
    let note = Form::new()
        .with_action("/note")
        .with_method(form::Method::Post)
        .with_child(Html::with(
            move |_| html! { textarea name="text" { (text) } },
        ))
        .with_child(
            SigningField::new()
                .with_input(&form.signing)
                .with_error(error),
        );
    Page::new(request)
        .with_child(note)
        .render()
        .await
        .into_response()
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

    async fn post(&self, uri: &str, fields: &str, session: Option<&str>) -> Reply {
        let request = web::test::TestRequest::post().uri(uri).form(fields);
        self.send(request, session).await
    }

    // Signs in and returns the session cookie.
    async fn login(&self, username: &str, password: &str) -> String {
        let request = web::test::TestRequest::post()
            .uri("/user/login")
            .form(format!("username={username}&password={password}"));
        let response = web::test::send_request(&self.app, request.to_request()).await;
        assert_eq!(response.status(), Status::SEE_OTHER);
        let cookie = response.headers()["set-cookie"].to_str().unwrap();
        cookie.split(';').next().unwrap().to_owned()
    }
}

// Number in the column `column` of the first row of the query `sql`.
async fn query_i64(sql: &str, column: &str) -> i64 {
    let row = dbconn()
        .query_one(sea_orm::Statement::from_string(
            DbBackend::Sqlite,
            sql.to_owned(),
        ))
        .await
        .unwrap()
        .unwrap();
    row.try_get::<i64>("", column).unwrap()
}

#[pagetop::test]
async fn the_signing_field_asks_for_the_password() {
    let dir = std::env::temp_dir().join(format!("pagetop-user-signing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let settings = r#"
[app]
language = "en-US"

[database]
db_type       = "sqlite"
db_name       = "user-signing-tests?mode=memory"
max_pool_size = 1

[mail]
transport = "memory"
from      = "PageTop Tests <tests@example.com>"
base_url  = "https://example.com/"

[user.password]
argon2_m_cost = 64
argon2_t_cost = 1

[user.seed]
admin_username = "admin"
admin_email    = "admin@example.com"
admin_password = "admin-password"
"#;
    std::fs::write(dir.join("common.toml"), settings).unwrap();
    // SAFETY: the only test of this binary sets it before reading any setting.
    unsafe { std::env::set_var("CONFIG_DIR", &dir) };
    let client = Client {
        app: Application::prepare(&TestApp).await.test(),
    };

    let admin = client.login("admin", "admin-password").await;

    // No signing code anywhere: the profile does not offer one, and its page does not exist.
    let profile = client.get("/user", Some(&admin)).await;
    assert_eq!(profile.status, Status::OK);
    assert!(!profile.body.contains("/user/signing"));
    let page = client.get("/user/signing", Some(&admin)).await;
    assert_eq!(page.status, Status::NOT_FOUND);

    // The field asks for the password, which is not left for the browser to fill in.
    let page = client.get("/note", Some(&admin)).await;
    assert!(
        page.body
            .contains("<legend>Signature: Administrator</legend>"),
        "{}",
        page.body
    );
    assert!(page.body.contains(r#"name="signing.password""#));
    assert!(page.body.contains(r#"autocomplete="off""#));
    assert!(!page.body.contains(r#"name="signing.code""#));
    assert!(!page.body.contains(r#"name="signing.new_code""#));

    // A wrong password counts for the lock of the account, and a code is not accepted instead.
    let failed = "SELECT failed_login_count FROM users WHERE username_key = 'admin'";
    let reply = client
        .post(
            "/note",
            "text=Note&signing.password=wrong-password",
            Some(&admin),
        )
        .await;
    assert_eq!(reply.status, Status::OK);
    assert!(reply.body.contains("The password is incorrect."));
    assert!(reply.body.contains(">Note</textarea>"));
    assert_eq!(query_i64(failed, "failed_login_count").await, 1);
    let reply = client
        .post("/note", "text=Note&signing.code=AB12", Some(&admin))
        .await;
    assert!(reply.body.contains("The password is incorrect."));
    assert_eq!(SIGNED.lock().unwrap().len(), 0);

    // The right one signs.
    let reply = client
        .post(
            "/note",
            "text=Note&signing.password=admin-password",
            Some(&admin),
        )
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    let admin_id = query_i64("SELECT id FROM users WHERE username_key = 'admin'", "id").await;
    assert_eq!(
        SIGNED.lock().unwrap().last().cloned(),
        Some((admin_id as i32, "Note".to_owned()))
    );
    let rows = "SELECT COUNT(*) AS n FROM users WHERE signing_code_hash IS NOT NULL";
    assert_eq!(query_i64(rows, "n").await, 0);

    // A code kept from when they were enabled is not used, so signing in tells nothing about it.
    dbconn()
        .execute_unprepared(
            "UPDATE users SET signing_code_hash = 'hash', signing_code_failures = 2 \
             WHERE username_key = 'admin'",
        )
        .await
        .unwrap();
    let request = web::test::TestRequest::post()
        .uri("/user/login")
        .form("username=admin&password=admin-password");
    let response = web::test::send_request(&client.app, request.to_request()).await;
    assert_eq!(response.status(), Status::SEE_OTHER);
    let cookies = response.headers().get_all("set-cookie");
    assert_eq!(cookies.iter().count(), 1, "only the session cookie");
    let _ = std::fs::remove_dir_all(&dir);
}
