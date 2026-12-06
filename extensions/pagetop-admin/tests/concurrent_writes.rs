// Writes of the settings while another connection is writing. SQLite locks the whole database to
// write, and a transaction that has already read cannot wait for the lock: it fails at once with
// `SQLITE_BUSY`. Each write reads the value it changes, so it takes the lock before reading and
// waits for the other connection as any other write does.
//
// The other tests use an in-memory database with a single connection, where nothing runs at the
// same time: with more, each one would have its own database. This one writes its own configuration
// (`CONFIG_DIR`) with several connections to a database file, as an application has.

use pagetop::prelude::*;
use pagetop_admin::settings;
use pagetop_seaorm::db::*;

use serde_json::json;

use std::time::Duration;

struct TestApp;

impl Extension for TestApp {
    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![&pagetop_admin::Admin]
    }
}

// Runs `operation` while `other` is writing, and ends that write a moment later: the operation has
// to wait for it, not fail.
async fn while_another_writes<T>(
    other: &DatabaseConnection,
    operation: impl Future<Output = T>,
) -> T {
    let writing = other.begin().await.unwrap();
    writing
        .execute_unprepared("UPDATE settings SET key = key WHERE 0")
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
    let dir = std::env::temp_dir().join(format!("pagetop-admin-writes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let database = dir.join("settings.sqlite");
    let settings = format!(
        r#"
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
    Application::prepare(&TestApp).await;
    let other = sea_orm::Database::connect(format!("sqlite://{}?mode=rwc", database.display()))
        .await
        .unwrap();

    // A new value, a change of it with another new one, and a deletion.
    let saved = settings::set("tests.name", &"Garden", Some(1));
    while_another_writes(&other, saved).await.unwrap();
    let values = vec![
        ("tests.name".to_owned(), json!("Orchard")),
        ("tests.plots".to_owned(), json!(12)),
    ];
    let changed = while_another_writes(&other, settings::set_all(values, Some(1))).await;
    assert_eq!(changed.unwrap(), 2);
    assert_eq!(settings::get::<String>("tests.name").await, "Orchard");
    assert_eq!(settings::get::<i64>("tests.plots").await, 12);
    let deleted = settings::delete("tests.name", Some(1));
    while_another_writes(&other, deleted).await.unwrap();
    assert_eq!(settings::get::<String>("tests.name").await, "");

    drop(other);
    let _ = std::fs::remove_dir_all(&dir);
}
