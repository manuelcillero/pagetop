use pagetop_seaorm::db::*;

// Values with the wildcards of `LIKE`, the escape character and a backslash, each next to another
// that the wildcard or the escape would also find. SQLite has no escape character by default, so a
// pattern that did not declare its own would not find most of them.
async fn database() -> DatabaseConnection {
    let db = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
    for sql in [
        "CREATE TABLE plots (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
        "INSERT INTO plots (id, name) VALUES (1, '100%'), (2, '1000'), (3, 'a_b'), (4, 'axb'), \
         (5, 'back\\slash'), (6, 'backslash'), (7, 'wow!'), (8, 'wow'), (9, 'Orchard')",
    ] {
        db.execute_unprepared(sql).await.unwrap();
    }
    db
}

async fn names(db: &DatabaseConnection, pattern: query::LikeExpr) -> Vec<String> {
    let stmt = query::Query::select()
        .column("name")
        .from("plots")
        .and_where(query::Expr::col("name").like(pattern))
        .order_by("id", query::Order::Asc)
        .to_owned();
    let rows = db
        .query_all(db.get_database_backend().build(&stmt))
        .await
        .unwrap();
    rows.iter()
        .map(|row| row.try_get_by_index::<String>(0).unwrap())
        .collect()
}

#[tokio::test]
async fn the_wildcards_of_the_text_are_searched_as_they_are() {
    let db = database().await;
    assert_eq!(names(&db, contains_pattern("0%")).await, ["100%"]);
    assert_eq!(names(&db, contains_pattern("a_b")).await, ["a_b"]);
    assert_eq!(names(&db, contains_pattern("!")).await, ["wow!"]);
    assert_eq!(names(&db, contains_pattern("\\")).await, ["back\\slash"]);
    assert_eq!(names(&db, contains_pattern("rch")).await, ["Orchard"]);
}

#[tokio::test]
async fn a_start_pattern_only_finds_the_beginning() {
    let db = database().await;
    assert_eq!(names(&db, starts_pattern("10")).await, ["100%", "1000"]);
    assert_eq!(names(&db, starts_pattern("100%")).await, ["100%"]);
    assert!(names(&db, starts_pattern("00")).await.is_empty());
    assert!(names(&db, starts_pattern("_")).await.is_empty());
}

// A search field does not send them, and PostgreSQL rejects a NUL in a text.
#[tokio::test]
async fn control_characters_are_removed() {
    let db = database().await;
    assert_eq!(
        names(&db, contains_pattern("Orch\0ard\n")).await,
        ["Orchard"]
    );
    assert_eq!(names(&db, contains_pattern("\0")).await.len(), 9);
    assert_eq!(names(&db, contains_pattern("")).await.len(), 9);
}
