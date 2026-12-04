// With an auditor but no history source, the changes still reach the auditor, but no record offers
// its history: no "History" button in its form and a 404 for its history page. A test binary of
// its own, because the auditors and the history source are collected once per process.
//
// The catalog is not named like its table, so the changes name the table, not the catalog.

use pagetop::prelude::*;
use pagetop_catalog::{Catalog, CatalogBag, DeclareCatalogs};
use pagetop_seaorm::db::*;
use pagetop_seaorm::install_migrations;

use std::sync::Mutex;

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
                    .create_table(catalog_table(Families::Table, columns))
                    .await
            }
        }

        #[derive(DeriveIden)]
        enum Families {
            Table,
        }
    }
}

// Changes recorded, as "<table> <action> <id>".
static CHANGES: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct MemoryAuditor;

#[async_trait]
impl audit::Auditor for MemoryAuditor {
    async fn audit(&self, _txn: &DatabaseTransaction, set: &audit::ChangeSet) -> Result<(), DbErr> {
        for change in set.changes() {
            CHANGES.lock().unwrap().push(format!(
                "{} {} {}",
                change.entity(),
                change.action().as_str(),
                change.id()
            ));
        }
        Ok(())
    }
}

fn declare_auditors(bag: &mut audit::AuditorBag) {
    bag.add(&MemoryAuditor);
}

fn declare_sections(bag: &mut AdminSectionBag) {
    bag.add(AdminSection::new("tests", Lc::n("Tests")));
}

fn declare_catalogs(bag: &mut CatalogBag) {
    bag.add(
        Catalog::new("kinds", "tests", Lc::n("Kinds"))
            .with_table("families")
            .with_code_max_len(8),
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
            audit::DeclareAuditors::new(declare_auditors),
        ]
    }

    async fn initialize(&self) -> Result<(), BoxError> {
        install_migrations!(m20260101_000001_create_families)?;
        Ok(())
    }
}

type Status = web::http::StatusCode;

async fn send(app: &Router, request: web::test::TestRequest) -> (Status, String) {
    let response = web::test::send_request(app, request.to_request()).await;
    let status = response.status();
    (status, web::test::read_body_text(response).await)
}

#[pagetop::test]
async fn without_a_history_source_no_history_is_offered() {
    let app = Application::prepare(&TestApp).await.test();

    let request = web::test::TestRequest::post()
        .uri("/admin/tests/kinds/new")
        .form("code=WARM&name=Warm");
    let (status, body) = send(&app, request).await;
    assert_eq!(status, Status::SEE_OTHER, "{body}");
    assert_eq!(*CHANGES.lock().unwrap(), ["families create 1"]);

    let request = web::test::TestRequest::get().uri("/admin/tests/kinds/1/edit");
    let (status, body) = send(&app, request).await;
    assert_eq!(status, Status::OK, "{body}");
    assert!(body.contains("Warm"), "{body}");
    assert!(!body.contains("/admin/tests/kinds/1/history"), "{body}");

    let request = web::test::TestRequest::get().uri("/admin/tests/kinds/1/history");
    let (status, _) = send(&app, request).await;
    assert_eq!(status, Status::NOT_FOUND);
}
