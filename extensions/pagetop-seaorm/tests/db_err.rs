use pagetop_seaorm::db::sea_orm::{ConnectionTrait, Database, DatabaseConnection};
use pagetop_seaorm::db::*;

// A database with a parent table with a unique column, and two child tables that reference it:
// one with `ON DELETE RESTRICT` (SQLite reports it with another error code) and one without.
async fn database() -> DatabaseConnection {
    let db = Database::connect("sqlite::memory:").await.unwrap();
    for sql in [
        "PRAGMA foreign_keys = ON",
        "CREATE TABLE parent (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE)",
        "CREATE TABLE child (id INTEGER PRIMARY KEY, \
         parent_id INTEGER NOT NULL REFERENCES parent (id) ON DELETE RESTRICT ON UPDATE RESTRICT)",
        "CREATE TABLE other (id INTEGER PRIMARY KEY, \
         parent_id INTEGER NOT NULL REFERENCES parent (id))",
        "INSERT INTO parent (id, name) VALUES (1, 'a'), (2, 'b')",
        "INSERT INTO child (id, parent_id) VALUES (1, 1)",
        "INSERT INTO other (id, parent_id) VALUES (1, 2)",
    ] {
        db.execute_unprepared(sql).await.unwrap();
    }
    db
}

#[tokio::test]
async fn a_duplicate_value_is_a_unique_violation() {
    let db = database().await;
    for sql in [
        "INSERT INTO parent (id, name) VALUES (3, 'a')",
        "INSERT INTO parent (id, name) VALUES (1, 'c')",
    ] {
        let err = db.execute_unprepared(sql).await.unwrap_err();
        assert!(err.is_unique_violation(), "{sql}: {err}");
        assert!(!err.is_foreign_key_violation(), "{sql}: {err}");
        assert!(!err.is_lock_conflict(), "{sql}: {err}");
    }
}

#[tokio::test]
async fn a_broken_reference_is_a_foreign_key_violation() {
    let db = database().await;
    for sql in [
        "DELETE FROM parent WHERE id = 1",
        "UPDATE parent SET id = 10 WHERE id = 1",
        "DELETE FROM parent WHERE id = 2",
        "INSERT INTO child (id, parent_id) VALUES (2, 99)",
    ] {
        let err = db.execute_unprepared(sql).await.unwrap_err();
        assert!(err.is_foreign_key_violation(), "{sql}: {err}");
        assert!(!err.is_unique_violation(), "{sql}: {err}");
        assert!(!err.is_lock_conflict(), "{sql}: {err}");
    }
}

#[tokio::test]
async fn other_errors_are_no_violation() {
    let db = database().await;
    let syntax = db.execute_unprepared("NOT SQL").await.unwrap_err();
    let not_null = db
        .execute_unprepared("INSERT INTO parent (id) VALUES (3)")
        .await
        .unwrap_err();
    // Same SQLite error code as a `RESTRICT` foreign key, but raised by a trigger.
    db.execute_unprepared(
        "CREATE TRIGGER no_names BEFORE INSERT ON parent \
         BEGIN SELECT RAISE(ABORT, 'no names'); END",
    )
    .await
    .unwrap();
    let trigger = db
        .execute_unprepared("INSERT INTO parent (id, name) VALUES (4, 'd')")
        .await
        .unwrap_err();
    for err in [syntax, not_null, trigger, DbErr::RecordNotFound("x".into())] {
        assert!(!err.is_unique_violation(), "{err}");
        assert!(!err.is_foreign_key_violation(), "{err}");
        assert!(!err.is_lock_conflict(), "{err}");
    }
}

#[tokio::test]
async fn a_database_held_by_another_connection_is_a_lock_conflict() {
    use pagetop_seaorm::db::sea_orm::ConnectOptions;
    // A file, so that two connections share it (each in-memory database is its own).
    let path = std::env::temp_dir().join(format!("pagetop-db-err-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let url = format!("sqlite://{}?mode=rwc", path.display());
    let first = Database::connect(&url).await.unwrap();
    first
        .execute_unprepared("CREATE TABLE items (id INTEGER PRIMARY KEY)")
        .await
        .unwrap();
    let held = first.begin().await.unwrap();
    held.execute_unprepared("INSERT INTO items (id) VALUES (1)")
        .await
        .unwrap();

    // One connection, so that the pragma applies to the one that writes: no wait for the lock.
    let mut options = ConnectOptions::new(&url);
    options.max_connections(1);
    let second = Database::connect(options).await.unwrap();
    second
        .execute_unprepared("PRAGMA busy_timeout = 0")
        .await
        .unwrap();
    let err = second
        .execute_unprepared("INSERT INTO items (id) VALUES (2)")
        .await
        .unwrap_err();
    assert!(err.is_lock_conflict(), "{err}");
    assert!(!err.is_unique_violation(), "{err}");

    held.rollback().await.unwrap();
    drop((first, second));
    let _ = std::fs::remove_file(&path);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_deadlock_in_an_in_memory_database_is_a_lock_conflict() {
    use pagetop_seaorm::db::sea_orm::ConnectOptions;
    use std::time::Duration;
    // The connections to an in-memory database share their cache, and sqlx waits for a locked
    // table without limit (`sqlite3_unlock_notify`, not `busy_timeout`); it fails only when the
    // wait would be a deadlock, with `SQLITE_LOCKED` ("database is deadlocked"). The second reads
    // `a` and then waits to write, because only one transaction of a shared cache writes at a
    // time; the first one, which is writing, then needs `a`.
    let mut options = ConnectOptions::new("sqlite::memory:");
    options.max_connections(2).min_connections(2);
    let db = Database::connect(options).await.unwrap();
    for sql in ["CREATE TABLE a (id INTEGER)", "CREATE TABLE b (id INTEGER)"] {
        db.execute_unprepared(sql).await.unwrap();
    }
    // Whichever of the two SQLite refuses, the other one goes on once it is undone: no order
    // between them is assumed.
    let test = async {
        let first = db.begin().await.unwrap();
        first
            .execute_unprepared("INSERT INTO b VALUES (1)")
            .await
            .unwrap();
        let second = db.begin().await.unwrap();
        second.execute_unprepared("SELECT * FROM a").await.unwrap();
        let waiting = tokio::spawn(async move {
            let result = second.execute_unprepared("INSERT INTO b VALUES (2)").await;
            second.rollback().await.unwrap();
            result
        });
        let own = first.execute_unprepared("INSERT INTO a VALUES (1)").await;
        first.rollback().await.unwrap();
        [own, waiting.await.unwrap()]
    };
    let results = tokio::time::timeout(Duration::from_secs(10), test)
        .await
        .expect("the deadlock was not detected");
    let errors: Vec<_> = results.into_iter().filter_map(Result::err).collect();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].is_lock_conflict(), "{}", errors[0]);
}
