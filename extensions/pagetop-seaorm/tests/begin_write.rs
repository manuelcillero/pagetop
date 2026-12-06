// Transactions that read a value and then write it, while another connection is writing. SQLite
// locks the whole database to write, and a transaction that has already read cannot wait for the
// lock: it fails at once with `SQLITE_BUSY`. Opened with `begin_write()` or `transaction_write()`,
// they wait for the other connection, and then read what that one wrote. One opened with
// `begin_read()` doesn't take the lock.
//
// A test binary of its own, because it writes its own configuration (`CONFIG_DIR`): SQLite in a
// file, so that two connections share it (each in-memory database is its own). The application has
// no migrations: the table in which these functions take the lock is created at startup, and the
// row of a migration applied before has to stay there.

use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use std::time::Duration;

struct TestApp;

impl Extension for TestApp {
    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![&pagetop_seaorm::SeaORM]
    }
}

const READ: &str = "SELECT value FROM counters WHERE id = 1";

async fn value(db: &impl ConnectionTrait) -> Result<i64, DbErr> {
    let statement = sea_orm::Statement::from_string(DbBackend::Sqlite, READ);
    let row = db.query_one(statement).await?.expect("one row");
    row.try_get_by_index(0)
}

// Reads the counter and writes it back plus one, as two statements.
async fn increment(txn: &DatabaseTransaction) -> Result<(), DbErr> {
    let next = value(txn).await? + 1;
    txn.execute_unprepared(&format!("UPDATE counters SET value = {next} WHERE id = 1"))
        .await?;
    Ok(())
}

// Runs `operation` while `other` increments the counter, and ends that write a moment later: the
// operation has to wait for it, not fail.
async fn while_another_writes<T>(
    other: &DatabaseConnection,
    operation: impl Future<Output = T>,
) -> T {
    let writing = other.begin().await.unwrap();
    writing
        .execute_unprepared("UPDATE counters SET value = value + 1 WHERE id = 1")
        .await
        .unwrap();
    let (result, ()) = tokio::join!(operation, async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        writing.commit().await.unwrap();
    });
    result
}

#[pagetop::test]
async fn write_transactions_wait_for_another_writer() {
    let dir = std::env::temp_dir().join(format!("pagetop-seaorm-writes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let database = dir.join("counters.sqlite");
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
    for sql in [
        "CREATE TABLE counters (id INTEGER PRIMARY KEY, value INTEGER NOT NULL)",
        "INSERT INTO counters (id, value) VALUES (1, 0)",
        "INSERT INTO seaql_migrations (version, applied_at) VALUES ('m20261206_000001_plots', 0)",
    ] {
        dbconn().execute_unprepared(sql).await.unwrap();
    }
    let other = sea_orm::Database::connect(format!("sqlite://{}?mode=rwc", database.display()))
        .await
        .unwrap();

    // Each increment reads the value after the one of the other connection, so none is lost.
    let opened = async {
        let txn = begin_write().await?;
        increment(&txn).await?;
        txn.commit().await
    };
    while_another_writes(&other, opened).await.unwrap();
    assert_eq!(value(dbconn()).await.unwrap(), 2);

    let run = transaction_write::<_, _, DbErr>(|txn| Box::pin(increment(txn)));
    while_another_writes(&other, run).await.unwrap();
    assert_eq!(value(dbconn()).await.unwrap(), 4);

    // An error of the closure undoes the transaction.
    let failed = transaction_write::<_, (), DbErr>(|txn| {
        Box::pin(async move {
            increment(txn).await?;
            Err(DbErr::Custom("stop".to_owned()))
        })
    })
    .await;
    assert!(matches!(failed, Err(TransactionError::Transaction(_))));
    assert_eq!(value(dbconn()).await.unwrap(), 4);

    // A transaction that only reads doesn't take the lock: a writer opens while it lasts, and with
    // the default journal waits for it to end to commit.
    let reading = begin_read().await.unwrap();
    assert_eq!(value(&reading).await.unwrap(), 4);
    let writing = begin_write().await.unwrap();
    increment(&writing).await.unwrap();
    assert_eq!(value(&reading).await.unwrap(), 4);
    let (committed, ()) = tokio::join!(writing.commit(), async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        reading.commit().await.unwrap();
    });
    committed.unwrap();
    assert_eq!(value(dbconn()).await.unwrap(), 5);

    // Taking the lock changes nothing in the migrations table.
    let applied = sea_orm::Statement::from_string(
        DbBackend::Sqlite,
        "SELECT COUNT(*) FROM seaql_migrations WHERE version = 'm20261206_000001_plots'",
    );
    let row = dbconn().query_one(applied).await.unwrap().expect("one row");
    assert_eq!(row.try_get_by_index::<i64>(0).unwrap(), 1);

    drop(other);
    let _ = std::fs::remove_dir_all(&dir);
}
