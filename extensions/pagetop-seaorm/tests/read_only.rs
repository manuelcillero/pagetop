// An application starts with an SQLite database that it can only read, even without the migrations
// table: `pagetop-seaorm` creates that table on startup for `begin_write()`, but where nobody can
// write it is not needed.
//
// A test binary of its own, because it writes its own configuration (`CONFIG_DIR`).

use pagetop::prelude::*;
use pagetop_seaorm::db::*;

struct TestApp;

impl Extension for TestApp {
    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![&pagetop_seaorm::SeaORM]
    }
}

#[pagetop::test]
async fn starts_with_a_read_only_database() {
    let dir = std::env::temp_dir().join(format!("pagetop-seaorm-read-only-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let database = dir.join("plots.sqlite");
    let setup = sea_orm::Database::connect(format!("sqlite://{}?mode=rwc", database.display()))
        .await
        .unwrap();
    for sql in [
        "CREATE TABLE plots (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
        "INSERT INTO plots (id, name) VALUES (1, 'Orchard')",
    ] {
        setup.execute_unprepared(sql).await.unwrap();
    }
    setup.close().await.unwrap();
    let settings = format!(
        r#"
[database]
db_type = "sqlite"
db_name = '{}?mode=ro'
"#,
        database.display()
    );
    std::fs::write(dir.join("common.toml"), settings).unwrap();
    // SAFETY: the only test of this binary sets it before reading any setting.
    unsafe { std::env::set_var("CONFIG_DIR", &dir) };
    Application::prepare(&TestApp).await;

    let read =
        sea_orm::Statement::from_string(DbBackend::Sqlite, "SELECT name FROM plots WHERE id = 1");
    let row = dbconn().query_one(read).await.unwrap().expect("one row");
    assert_eq!(row.try_get_by_index::<String>(0).unwrap(), "Orchard");

    let _ = std::fs::remove_dir_all(&dir);
}
