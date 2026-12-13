// The auditors receive each operation in the order of their actions, with its user; the first
// error stops the delivery; nothing is delivered without changes; changes that were confirmed carry
// what was confirmed, and give their response; and the history comes from the first source
// declared. The transaction is one of its own, on an in-memory SQLite database.

use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use std::sync::Mutex;

// What an application asks for to confirm a change.
struct Reason(&'static str);

// Operations received, as "<auditor> <user> <ids>" and the reason, if the changes were confirmed.
static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Recorder(&'static str);

#[async_trait]
impl audit::Auditor for Recorder {
    async fn audit(&self, _txn: &DatabaseTransaction, set: &audit::ChangeSet) -> Result<(), DbErr> {
        let ids: Vec<&str> = set.changes().iter().map(|c| c.id()).collect();
        let mut call = format!("{} {:?} {}", self.0, set.user_id(), ids.join(","));
        if let Some(reason) = set.confirmation_data::<Reason>() {
            call.push_str(&format!(" ({})", reason.0));
        }
        // It is only found with its own type.
        assert!(set.confirmation_data::<&'static str>().is_none());
        CALLS.lock().unwrap().push(call);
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

    // Every auditor receives what was confirmed, and the changes belong to whoever confirmed them.
    CALLS.lock().unwrap().clear();
    let confirmed = audit::Confirmed::new(2).with_data(Reason("flood"));
    confirmed.deliver(&txn, Vec::new()).await.unwrap();
    assert!(CALLS.lock().unwrap().is_empty(), "nothing without changes");
    confirmed.deliver(&txn, vec![change("3")]).await.unwrap();
    let without_data = audit::Confirmed::new(None);
    without_data.deliver(&txn, vec![change("4")]).await.unwrap();
    assert_eq!(
        *CALLS.lock().unwrap(),
        [
            "first Some(2) 3 (flood)",
            "second Some(2) 3 (flood)",
            "first None 4",
            "second None 4"
        ]
    );

    let source = audit::history_source().expect("a history source is declared");
    let entries = source.history("plots", "1").await.unwrap();
    assert_eq!(entries[0].user(), Some("early"));
}

// Once the changes are saved, the user is taken where the extension says, unless whoever confirmed
// them gives the response.
#[pagetop::test]
async fn a_confirmed_change_gives_its_response() {
    let request = web::test::TestRequest::get()
        .uri("/plots/1")
        .to_http_request();

    let response = audit::Confirmed::new(1).respond(&request, "/plots").await;
    assert_eq!(response.status(), web::http::StatusCode::SEE_OTHER);
    assert_eq!(response.headers()["location"], "/plots");

    let response = audit::Confirmed::new(1)
        .with_response(|request, to| async move {
            let from = request.path().to_owned();
            format!("{from} -> {to}").into_response()
        })
        .respond(&request, "/plots")
        .await;
    let body = web::test::read_body_text(response).await;
    assert_eq!(body, "/plots/1 -> /plots");
}
