// Writes of a catalog while another connection is writing. SQLite locks the whole database to
// write, and a transaction that has already read cannot wait for the lock: it fails at once with
// `SQLITE_BUSY`. The writes of a catalog read before writing (what the record had, its unique
// columns, its parent), so they take the lock before reading and wait for the other connection as
// any other write does.
//
// The other tests use an in-memory database with a single connection, where nothing runs at the
// same time: with more, each one would have its own database. This one writes its own configuration
// (`CONFIG_DIR`) with several connections to a database file, as an application has. The catalog is
// a tree, so that the writes also read the parent of the record.

use pagetop::prelude::*;
use pagetop_catalog::{Catalog, CatalogBag, DeclareCatalogs, Field};
use pagetop_seaorm::db::*;
use pagetop_seaorm::install_migrations;

use std::time::Duration;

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
                    .create_table(
                        catalog_table(Families::Table, columns)
                            .col(integer_null(Families::ParentId))
                            .foreign_key(
                                ForeignKey::create()
                                    .from(Families::Table, Families::ParentId)
                                    .to(Families::Table, Alias::new("id"))
                                    .on_delete(ForeignKeyAction::Restrict),
                            )
                            .to_owned(),
                    )
                    .await
            }
        }

        #[derive(DeriveIden)]
        enum Families {
            Table,
            ParentId,
        }
    }
}

fn declare_sections(bag: &mut AdminSectionBag) {
    bag.add(AdminSection::new("tests", Lc::n("Tests")));
}

fn declare_catalogs(bag: &mut CatalogBag) {
    bag.add(
        Catalog::new("families", "tests", Lc::n("Families"))
            .with_code_max_len(8)
            .with_field(Field::reference("parent_id", Lc::n("Parent"), "families"))
            .with_parent("parent_id"),
    );
}

fn check_permission(_request: &HttpRequest, _perm: PermissionRef, granted: &mut bool) {
    *granted = true;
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
        ]
    }

    async fn initialize(&self) -> Result<(), BoxError> {
        install_migrations!(m20260101_000001_create_families)?;
        Ok(())
    }
}

type Status = web::http::StatusCode;

async fn post(app: &Router, uri: String, form: &str) -> (Status, String) {
    let request = web::test::TestRequest::post().uri(&uri).form(form);
    let response = web::test::send_request(app, request.to_request()).await;
    let status = response.status();
    (status, web::test::read_body_text(response).await)
}

// Confirms the import of `csv`, sent as the preview form does.
async fn import(app: &Router, uri: String, csv: &str) -> (Status, String) {
    let boundary = "----catalog-test-boundary";
    let body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"csv\"\r\n\r\n{csv}\r\n\
         --{boundary}--\r\n"
    );
    let request = web::test::TestRequest::post()
        .uri(&uri)
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body);
    let response = web::test::send_request(app, request.to_request()).await;
    let status = response.status();
    (status, web::test::read_body_text(response).await)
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

async fn id_of(code: &str) -> i64 {
    query_i64(&format!("SELECT id FROM families WHERE code = '{code}'")).await
}

// Runs `operation` while `other` is writing, and ends that write a moment later: the operation has
// to wait for it, not fail.
async fn while_another_writes<T>(
    other: &DatabaseConnection,
    operation: impl Future<Output = T>,
) -> T {
    let writing = other.begin().await.unwrap();
    writing
        .execute_unprepared("UPDATE families SET id = id WHERE 0")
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
    let dir = std::env::temp_dir().join(format!("pagetop-catalog-writes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let database = dir.join("catalogs.sqlite");
    let settings = format!(
        r#"
[app]
language = "en-US"

[database]
db_type       = "sqlite"
db_name       = '{}?mode=rwc'
max_pool_size = 4
"#,
        database.display()
    );
    std::fs::write(dir.join("common.toml"), settings).unwrap();
    // SAFETY: the only test of this binary sets it before reading any setting.
    unsafe { std::env::set_var("CONFIG_DIR", &dir) };
    let app = Application::prepare(&TestApp).await.test();
    let other = sea_orm::Database::connect(format!("sqlite://{}?mode=rwc", database.display()))
        .await
        .unwrap();
    let families = "/admin/tests/families";

    // A record, and another one below it.
    let created = post(&app, format!("{families}/new"), "code=WARM&name=Warm");
    let (status, body) = while_another_writes(&other, created).await;
    assert_eq!(status, Status::SEE_OTHER, "{body}");
    let warm = id_of("WARM").await;
    let fields = format!("code=RED&name=Red&parent_id={warm}");
    let created = post(&app, format!("{families}/new"), &fields);
    let (status, body) = while_another_writes(&other, created).await;
    assert_eq!(status, Status::SEE_OTHER, "{body}");
    let red = id_of("RED").await;
    let below = format!("SELECT COUNT(*) FROM families WHERE parent_id = {warm}");
    assert_eq!(query_i64(&below).await, 1);

    // An edit.
    let fields = format!("name=Scarlet&parent_id={warm}&row_version=1");
    let edited = post(&app, format!("{families}/{red}/edit"), &fields);
    let (status, body) = while_another_writes(&other, edited).await;
    assert_eq!(status, Status::SEE_OTHER, "{body}");
    let version = format!("SELECT row_version FROM families WHERE id = {red}");
    assert_eq!(query_i64(&version).await, 2);

    // A deactivation and a reactivation.
    let active = format!("SELECT is_active FROM families WHERE id = {red}");
    for (action, expected) in [("deactivate", 0), ("reactivate", 1)] {
        let changed = post(&app, format!("{families}/{red}/{action}"), "");
        let (status, body) = while_another_writes(&other, changed).await;
        assert_eq!(status, Status::SEE_OTHER, "{body}");
        assert_eq!(query_i64(&active).await, expected, "{action}");
    }

    // An import that changes a record and adds another one below the first.
    let csv = "code;name;parent_id\nRED;Red;WARM\nBLUE;Blue;WARM\n";
    let imported = import(&app, format!("{families}/import/confirm"), csv);
    let (status, body) = while_another_writes(&other, imported).await;
    assert_eq!(status, Status::SEE_OTHER, "{body}");
    assert_eq!(query_i64(&below).await, 2);
    assert_eq!(query_i64(&version).await, 5);

    // A deletion.
    let blue = id_of("BLUE").await;
    let deleted = post(&app, format!("{families}/{blue}/delete"), "");
    let (status, body) = while_another_writes(&other, deleted).await;
    assert_eq!(status, Status::SEE_OTHER, "{body}");
    assert_eq!(query_i64(&below).await, 1);

    drop(other);
    let _ = std::fs::remove_dir_all(&dir);
}
