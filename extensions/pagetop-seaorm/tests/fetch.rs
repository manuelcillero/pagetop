// `fetch_all()` and `fetch_one()` send the values apart from the SQL, as parameters, so a value
// arrives whole whatever it holds. As literals, SeaQuery escapes each value for the default mode of
// each engine (in MySQL with `NO_BACKSLASH_ESCAPES`, each `\` would arrive twice), and in SQLite a
// NUL ends the SQL text.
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
async fn values_go_apart_from_the_sql() {
    let dir = std::env::temp_dir().join(format!("pagetop-seaorm-fetch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let settings = r#"
[database]
db_type       = "sqlite"
db_name       = "fetch?mode=memory"
max_pool_size = 1
"#;
    std::fs::write(dir.join("common.toml"), settings).unwrap();
    // SAFETY: the only test of this binary sets it before reading any setting.
    unsafe { std::env::set_var("CONFIG_DIR", &dir) };
    Application::prepare(&TestApp).await;

    let value = "O'Neil\\Orchard\0end";
    let stmt = query::Query::select()
        .expr_as(query::Expr::val(value), "value")
        .to_owned();
    let row = fetch_one(&stmt).await.unwrap().expect("one row");
    assert_eq!(row.try_get::<String>("", "value").unwrap(), value);
    let rows = fetch_all(&stmt).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].try_get::<String>("", "value").unwrap(), value);

    let _ = std::fs::remove_dir_all(&dir);
}
