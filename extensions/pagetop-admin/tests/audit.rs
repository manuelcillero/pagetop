// The changes of the settings reach the auditors in the transaction that writes them, against an
// in-memory SQLite database (`config/common.toml`): a create, an update and a delete, each with
// its key, action, values and user; a write that changes nothing delivers nothing; and a failing
// auditor undoes the write.
//
// Every scenario shares the same database, so they run one after another in a single test.

use pagetop::prelude::*;
use pagetop_admin::settings;
use pagetop_seaorm::db::*;

use serde_json::json;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

// Changes delivered, as "<entity> <id> <code> <action> <column> <before> -> <after> by <user>".
static CHANGES: Mutex<Vec<String>> = Mutex::new(Vec::new());

// Whether the auditor fails, as when the audit trail cannot be written.
static FAIL: AtomicBool = AtomicBool::new(false);

struct MemoryAuditor;

#[async_trait]
impl audit::Auditor for MemoryAuditor {
    async fn audit(&self, _txn: &DatabaseTransaction, set: &audit::ChangeSet) -> Result<(), DbErr> {
        if FAIL.load(Ordering::Relaxed) {
            return Err(DbErr::Custom("audit trail unavailable".to_owned()));
        }
        for change in set.changes() {
            for field in change.fields() {
                CHANGES.lock().unwrap().push(format!(
                    "{} {} {:?} {} {} {} -> {} by {:?}",
                    change.entity(),
                    change.id(),
                    change.code(),
                    change.action().as_str(),
                    field.column(),
                    field.before(),
                    field.after(),
                    set.user_id()
                ));
            }
        }
        Ok(())
    }
}

fn declare_auditors(bag: &mut audit::AuditorBag) {
    bag.add(&MemoryAuditor);
}

struct TestApp;

#[async_trait]
impl Extension for TestApp {
    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![&pagetop_admin::Admin]
    }

    fn actions(&self) -> Vec<ActionBox> {
        actions![audit::DeclareAuditors::new(declare_auditors)]
    }
}

fn changes() -> Vec<String> {
    CHANGES.lock().unwrap().clone()
}

#[pagetop::test]
async fn the_changes_of_the_settings_are_audited() {
    Application::prepare(&TestApp).await;

    every_write_is_delivered().await;
    a_failing_auditor_undoes_the_write().await;
}

async fn every_write_is_delivered() {
    settings::set("tests.name", &"Garden", Some(1))
        .await
        .unwrap();
    settings::set("tests.name", &"Orchard", Some(2))
        .await
        .unwrap();

    // Saving the same value changes nothing, so nothing is delivered.
    let same = vec![("tests.name".to_owned(), json!("Orchard"))];
    assert_eq!(settings::set_all(same, Some(2)).await.unwrap(), 0);

    settings::delete("tests.name", None).await.unwrap();
    // Deleting a value that does not exist changes nothing either.
    settings::delete("tests.name", None).await.unwrap();

    assert_eq!(
        changes(),
        [
            r#"settings tests.name None create value null -> "Garden" by Some(1)"#,
            r#"settings tests.name None update value "Garden" -> "Orchard" by Some(2)"#,
            r#"settings tests.name None delete value "Orchard" -> null by None"#,
        ]
    );
}

async fn a_failing_auditor_undoes_the_write() {
    settings::set("tests.size", &10, None).await.unwrap();

    FAIL.store(true, Ordering::Relaxed);
    let values = vec![
        ("tests.size".to_owned(), json!(20)),
        ("tests.color".to_owned(), json!("green")),
    ];
    assert!(settings::set_all(values, Some(1)).await.is_err());
    assert!(settings::delete("tests.size", Some(1)).await.is_err());
    FAIL.store(false, Ordering::Relaxed);

    assert_eq!(settings::get_or("tests.size", 0).await, 10);
    assert_eq!(settings::get_or("tests.color", String::new()).await, "");
}
