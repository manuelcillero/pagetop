// The auditors receive each operation in the order of their actions, with its user; the first
// error stops the delivery; nothing is delivered without changes; and the history comes from the
// first source declared. The transaction is one of its own, on an in-memory SQLite database.

use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use std::sync::Mutex;

// Operations received, as "<auditor> <user> <ids>".
static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Recorder(&'static str);

#[async_trait]
impl audit::Auditor for Recorder {
    async fn audit(&self, _txn: &DatabaseTransaction, set: &audit::ChangeSet) -> Result<(), DbErr> {
        let ids: Vec<&str> = set.changes().iter().map(|c| c.id()).collect();
        CALLS
            .lock()
            .unwrap()
            .push(format!("{} {:?} {}", self.0, set.user_id(), ids.join(",")));
        if ids.contains(&"fail") {
            return Err(DbErr::Custom("audit trail unavailable".to_owned()));
        }
        Ok(())
    }
}

static FIRST: Recorder = Recorder("first");
static SECOND: Recorder = Recorder("second");

fn declare_first(bag: &mut audit::AuditorBag) {
    bag.add(&FIRST);
}

fn declare_second(bag: &mut audit::AuditorBag) {
    bag.add(&SECOND);
}

// A source whose entries say which source gave them.
struct Source(&'static str);

#[async_trait]
impl audit::HistorySource for Source {
    async fn history(&self, _entity: &str, _id: &str) -> Result<Vec<audit::HistoryEntry>, DbErr> {
        Ok(vec![
            audit::HistoryEntry::new(Utc::now(), audit::AuditAction::Update)
                .with_user(self.0.to_owned()),
        ])
    }
}

static EARLY: Source = Source("early");
static LATE: Source = Source("late");

fn declare_early(bag: &mut audit::HistorySourceBag) {
    bag.add(&EARLY);
}

fn declare_late(bag: &mut audit::HistorySourceBag) {
    bag.add(&LATE);
}

struct TestApp;

#[async_trait]
impl Extension for TestApp {
    fn actions(&self) -> Vec<ActionBox> {
        // Each pair is declared in the opposite order of its weights.
        actions![
            audit::DeclareAuditors::new(declare_second).with_weight(1),
            audit::DeclareAuditors::new(declare_first),
            audit::DeclareHistorySources::new(declare_late).with_weight(1),
            audit::DeclareHistorySources::new(declare_early),
        ]
    }
}

fn change(id: &str) -> audit::Change {
    audit::Change::new("plots", id, audit::AuditAction::Update)
}

#[pagetop::test]
async fn changes_reach_the_auditors_in_order() {
    Application::prepare(&TestApp).await;
    let db = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
    let txn = db.begin().await.unwrap();

    audit::deliver(&txn, Some(1), Vec::new()).await.unwrap();
    assert!(CALLS.lock().unwrap().is_empty(), "nothing without changes");

    let changes = vec![change("1"), change("2")];
    audit::deliver(&txn, Some(1), changes).await.unwrap();
    let failed = audit::deliver(&txn, None, vec![change("fail")]).await;
    assert!(failed.is_err());
    assert_eq!(
        *CALLS.lock().unwrap(),
        ["first Some(1) 1,2", "second Some(1) 1,2", "first None fail"]
    );

    let source = audit::history_source().expect("a history source is declared");
    let entries = source.history("plots", "1").await.unwrap();
    assert_eq!(entries[0].user(), Some("early"));
}
