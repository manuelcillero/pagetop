// End-to-end tests of the generated administration of a catalog, against an in-memory SQLite
// database (`config/common.toml`, with 3 records per page).
//
// Five catalogs: `families`, the simplest; `colors`, with translations, a validator and two
// references to the families, `family_id`, with a foreign key, and `spare_id`; `sizes`, without
// code, with translations and identified by their family and name; `shapes`, without code and with
// a text that offers the values of its column; and `units`, a tree within each family with multiple
// choices, a date, a group of fields and a `keeper_id` that references a table that is not a
// catalog. Permissions come from the `x-role` header: `manager` has every permission, `viewer` only
// the `view_*` ones, and without it nothing is granted. An auditor keeps the changes in memory and
// offers the history, and a guard refuses to deactivate or delete the color whose id is in
// `LOCKED_ID`.
//
// Every scenario shares the same database, so they run one after another in a single test.

use pagetop::prelude::*;
use pagetop_catalog::{
    Catalog, CatalogBag, DeclareCatalogs, DeclareDeactivationGuards, Field, FieldGroup,
    FieldRecord, FieldRecords, FieldValue, Guard, GuardBag, GuardResult, import,
};
use pagetop_seaorm::db::*;
use pagetop_seaorm::install_migrations;

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

// **< Test application >***************************************************************************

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

    pub mod m20260101_000002_create_colors {
        use pagetop_catalog::schema::{CommonColumns, catalog_table};
        use pagetop_seaorm::migration::*;

        pub struct Migration;

        #[pagetop::async_trait]
        impl MigrationTrait for Migration {
            async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
                let columns = CommonColumns {
                    code_max_len: Some(8),
                    translations: true,
                };
                manager
                    .create_table(
                        catalog_table(Colors::Table, columns)
                            .col(string_len_null(Colors::Hex, 7))
                            .col(boolean(Colors::IsDark).default(false))
                            .col(integer_null(Colors::Shade))
                            .col(string_len_null(Colors::Finish, 16))
                            .col(integer_null(Colors::FamilyId))
                            .col(integer_null(Colors::SpareId))
                            .foreign_key(
                                ForeignKey::create()
                                    .from(Colors::Table, Colors::FamilyId)
                                    .to("families", "id")
                                    .on_delete(ForeignKeyAction::Restrict),
                            )
                            .to_owned(),
                    )
                    .await
            }
        }

        #[derive(DeriveIden)]
        enum Colors {
            Table,
            Hex,
            IsDark,
            Shade,
            Finish,
            FamilyId,
            SpareId,
        }
    }
}

mod sizes_migration {
    pub mod m20260101_000003_create_sizes {
        use pagetop_catalog::schema::{CommonColumns, catalog_table};
        use pagetop_seaorm::migration::*;

        pub struct Migration;

        #[pagetop::async_trait]
        impl MigrationTrait for Migration {
            async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
                let columns = CommonColumns {
                    code_max_len: None,
                    translations: true,
                };
                manager
                    .create_table(
                        catalog_table(Sizes::Table, columns)
                            .col(integer(Sizes::FamilyId))
                            .col(double_null(Sizes::Inches))
                            .index(Index::create().unique().col(Sizes::FamilyId).col("name"))
                            .to_owned(),
                    )
                    .await
            }
        }

        #[derive(DeriveIden)]
        enum Sizes {
            Table,
            FamilyId,
            Inches,
        }
    }
}

mod shapes_migration {
    pub mod m20260101_000005_create_shapes {
        use pagetop_catalog::schema::{CommonColumns, catalog_table};
        use pagetop_seaorm::migration::*;

        pub struct Migration;

        #[pagetop::async_trait]
        impl MigrationTrait for Migration {
            async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
                let columns = CommonColumns {
                    code_max_len: None,
                    translations: false,
                };
                manager
                    .create_table(
                        catalog_table(Shapes::Table, columns)
                            .col(string_len_null(Shapes::Edge, 16))
                            .index(Index::create().unique().col("name"))
                            .to_owned(),
                    )
                    .await
            }
        }

        #[derive(DeriveIden)]
        enum Shapes {
            Table,
            Edge,
        }
    }
}

mod units_migration {
    pub mod m20260101_000004_create_units {
        use pagetop_catalog::schema::{CommonColumns, catalog_table};
        use pagetop_seaorm::migration::*;

        pub struct Migration;

        #[pagetop::async_trait]
        impl MigrationTrait for Migration {
            async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
                manager
                    .create_table(
                        Table::create()
                            .table(Keepers::Table)
                            .col(pk_auto(Keepers::Id))
                            .col(string_null(Keepers::Card))
                            .col(string(Keepers::Name))
                            .to_owned(),
                    )
                    .await?;
                let columns = CommonColumns {
                    code_max_len: Some(8),
                    translations: false,
                };
                manager
                    .create_table(
                        catalog_table(Units::Table, columns)
                            .col(integer(Units::FamilyId))
                            .col(integer_null(Units::ParentId))
                            .col(json_binary_null(Units::Tags))
                            .col(date_null(Units::ValidTo))
                            .col(string_len_null(Units::Badge, 7))
                            .col(integer_null(Units::SizeId))
                            .col(integer_null(Units::KeeperId))
                            .foreign_key(
                                ForeignKey::create()
                                    .from(Units::Table, Units::ParentId)
                                    .to(Units::Table, "id")
                                    .on_delete(ForeignKeyAction::Restrict),
                            )
                            .foreign_key(
                                ForeignKey::create()
                                    .from(Units::Table, Units::KeeperId)
                                    .to(Keepers::Table, Keepers::Id),
                            )
                            .to_owned(),
                    )
                    .await
            }
        }

        #[derive(DeriveIden)]
        enum Keepers {
            Table,
            Id,
            Card,
            Name,
        }

        #[derive(DeriveIden)]
        enum Units {
            Table,
            FamilyId,
            ParentId,
            Tags,
            ValidTo,
            Badge,
            SizeId,
            KeeperId,
        }
    }
}

// A group with one column, `badge`: a color in hexadecimal, stored in lower case. A value that
// is already stored is kept even if it is no longer valid, and its control says which one is
// stored (`data-stored`) in the form that edits a record. It reads the database, like a group of
// an address with its municipality: with a pool of one connection (`config/common.toml`), a check
// made while the transaction of the write holds it would wait until the pool times out.
struct BadgeColor;

#[async_trait]
impl FieldGroup for BadgeColor {
    fn fields(&self) -> Vec<Field> {
        vec![Field::text("badge", Lc::n("Badge")).with_in_list(true)]
    }

    fn control(&self, values: &[FieldValue], previous: Option<&[FieldValue]>) -> Child {
        let value = values[0].as_text().unwrap_or_default().to_owned();
        let stored = previous.map(|p| p[0].as_text().unwrap_or_default().to_owned());
        Child::with(Html::with(move |_| {
            html! {
                input type="color" name="badge" value=(value) data-group="badge"
                    data-stored=[stored.as_deref()];
            }
        }))
    }

    async fn check(
        &self,
        values: &mut [FieldValue],
        previous: Option<&[FieldValue]>,
    ) -> Result<Vec<Lc>, DbErr> {
        if previous.is_some_and(|p| p[0] == values[0]) {
            return Ok(Vec::new());
        }
        scalar("SELECT COUNT(*) FROM families").await;
        match values[0].as_text() {
            None => Ok(Vec::new()),
            Some(hex) if hex.len() == 7 && hex.starts_with('#') => {
                values[0] = FieldValue::Text(Some(hex.to_lowercase()));
                Ok(Vec::new())
            }
            Some(_) => Ok(vec![Lc::n("The badge is not a color.")]),
        }
    }
}

// The keepers of the units, a table that is not a catalog: in the CSV, by their card in any case.
// Those without a card are left out, as if they did not exist. Like the group above, they read the
// database, so they cannot be asked for while a write holds the only connection.
struct Keepers;

// The ids and the keys asked for, to see that only those needed are, each one once.
static KEEPERS_ASKED: Mutex<Vec<String>> = Mutex::new(Vec::new());

async fn keepers() -> Result<Vec<FieldRecord>, DbErr> {
    let db = dbconn();
    let sql = "SELECT id, card, name FROM keepers WHERE card IS NOT NULL";
    db.query_all(sea_orm::Statement::from_string(
        db.get_database_backend(),
        sql,
    ))
    .await?
    .iter()
    .map(|row| {
        Ok(FieldRecord::new(
            row.try_get("", "id")?,
            row.try_get::<String>("", "card")?,
            row.try_get::<String>("", "name")?,
        ))
    })
    .collect()
}

#[async_trait]
impl FieldRecords for Keepers {
    async fn by_id(&self, ids: &[i32]) -> Result<Vec<FieldRecord>, DbErr> {
        KEEPERS_ASKED.lock().unwrap().push(format!("{ids:?}"));
        let mut found = keepers().await?;
        found.retain(|keeper| ids.contains(&keeper.id()));
        Ok(found)
    }

    async fn by_key(&self, keys: &[String]) -> Result<HashMap<String, i32>, DbErr> {
        KEEPERS_ASKED.lock().unwrap().push(format!("{keys:?}"));
        let found = keepers().await?;
        Ok(keys
            .iter()
            .filter_map(|key| {
                let keeper = found.iter().find(|k| k.key().eq_ignore_ascii_case(key))?;
                Some((key.clone(), keeper.id()))
            })
            .collect())
    }
}

fn declare_sections(bag: &mut AdminSectionBag) {
    bag.add(AdminSection::new("tests", Lc::n("Tests")));
}

fn declare_catalogs(bag: &mut CatalogBag) {
    bag.add(
        Catalog::new("sizes", "tests", Lc::n("Sizes"))
            .with_code(false)
            .with_translations(true)
            .with_unique(&["family_id", "name"])
            .with_qualifier("family_id", |name, family| format!("{name} ({family})"))
            .with_field(
                Field::reference("family_id", Lc::n("Family"), "families")
                    .with_required(true)
                    .with_filter(true)
                    .with_in_list(true),
            )
            .with_field(
                Field::decimal("inches", Lc::n("Inches"))
                    .with_decimal_range(1.0, None)
                    .with_in_list(true),
            ),
    );
    bag.add(Catalog::new("families", "tests", Lc::n("Families")).with_code_max_len(8));
    bag.add(
        Catalog::new("shapes", "tests", Lc::n("Shapes"))
            .with_code(false)
            .with_unique(&["name"])
            .with_field(
                Field::text("edge", Lc::n("Edge"))
                    .with_max_len(16)
                    .with_suggestions(true)
                    .with_in_list(true)
                    .with_sort(true),
            ),
    );
    // The shapes again, without manual order, and a catalog that refers to them (only its form).
    bag.add(
        Catalog::new("outlines", "tests", Lc::n("Outlines"))
            .with_table("shapes")
            .with_code(false)
            .with_display_order(false)
            .with_unique(&["name"])
            .with_field(
                Field::text("edge", Lc::n("Edge"))
                    .with_max_len(16)
                    .with_in_list(true)
                    .with_sort(true),
            ),
    );
    bag.add(
        Catalog::new("plates", "tests", Lc::n("Plates"))
            .with_table("units")
            .with_field(Field::reference("size_id", Lc::n("Outline"), "outlines")),
    );
    bag.add(
        Catalog::new("units", "tests", Lc::n("Units"))
            .with_code_max_len(8)
            .with_field(
                Field::reference("family_id", Lc::n("Family"), "families").with_required(true),
            )
            .with_field(Field::reference("parent_id", Lc::n("Parent"), "units").with_in_list(true))
            .with_field(
                Field::choices(
                    "tags",
                    Lc::n("Tags"),
                    vec![
                        ("red", Lc::n("Red")),
                        ("green", Lc::n("Green")),
                        ("blue", Lc::n("Blue")),
                        // Names of fields are painted in lower case and without spaces.
                        ("Pale Pink", Lc::n("Pale pink")),
                    ],
                )
                .with_in_list(true),
            )
            .with_field(Field::date("valid_to", Lc::n("Valid to")).with_in_list(true))
            .with_group(BadgeColor)
            .with_field(Field::reference("size_id", Lc::n("Size"), "sizes").with_in_list(true))
            .with_field(
                Field::integer("keeper_id", Lc::n("Keeper"))
                    .with_records(Keepers)
                    .with_in_list(true),
            )
            .with_parent("parent_id")
            .with_parent_scope("family_id"),
    );
    bag.add(
        Catalog::new("colors", "tests", Lc::n("Colors"))
            .with_permission_prefix("tests")
            .with_code_max_len(8)
            .with_translations(true)
            .with_field(
                Field::text("hex", Lc::n("Hex"))
                    .with_max_len(7)
                    .with_in_list(true),
            )
            .with_field(Field::boolean("is_dark", Lc::n("Dark")))
            // Not in the list, so it cannot be sorted by it either.
            .with_field(
                Field::integer("shade", Lc::n("Shade"))
                    .with_range(0, 100)
                    .with_sort(true),
            )
            .with_field(Field::choice(
                "finish",
                Lc::n("Finish"),
                vec![("matte", Lc::n("Matte")), ("gloss", Lc::n("Gloss"))],
            ))
            .with_field(
                Field::reference("family_id", Lc::n("Family"), "families").with_in_list(true),
            )
            .with_field(Field::reference(
                "spare_id",
                Lc::n("Spare family"),
                "families",
            ))
            .with_validator(|record| {
                if record.name().eq_ignore_ascii_case("forbidden") {
                    Err(Lc::n("That name is forbidden."))
                } else {
                    Ok(())
                }
            }),
    );
}

// Changes recorded, as "<table> <action> <code> <columns>", and the history entries by table and
// record id.
static CHANGES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static HISTORY: Mutex<Vec<(String, String, audit::HistoryEntry)>> = Mutex::new(Vec::new());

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
            let columns: Vec<&str> = change.fields().iter().map(|f| f.column()).collect();
            CHANGES.lock().unwrap().push(format!(
                "{} {} {} {}",
                change.entity(),
                change.action().as_str(),
                change.code().unwrap_or_default(),
                columns.join(",")
            ));
            HISTORY.lock().unwrap().push((
                change.entity().to_owned(),
                change.id().to_owned(),
                audit::HistoryEntry::new(Utc::now(), change.action())
                    .with_user("tester".to_owned())
                    .with_fields(change.fields().to_vec()),
            ));
        }
        Ok(())
    }
}

#[async_trait]
impl audit::HistorySource for MemoryAuditor {
    async fn history(&self, entity: &str, id: &str) -> Result<Vec<audit::HistoryEntry>, DbErr> {
        let history = HISTORY.lock().unwrap();
        let mut entries: Vec<audit::HistoryEntry> = history
            .iter()
            .filter(|(table, record, _)| table == entity && record == id)
            .map(|(_, _, entry)| entry.clone())
            .collect();
        entries.reverse();
        Ok(entries)
    }
}

fn declare_auditors(bag: &mut audit::AuditorBag) {
    bag.add(&MemoryAuditor);
}

fn declare_history_sources(bag: &mut audit::HistorySourceBag) {
    bag.add(&MemoryAuditor);
}

async fn locked_color(id: i32) -> GuardResult {
    Ok((id == *LOCKED_ID.lock().unwrap()).then(|| Lc::n("The color is locked.")))
}

static LOCKED_ID: Mutex<i32> = Mutex::new(-1);

fn declare_guards(bag: &mut GuardBag) {
    bag.add(Guard::new("colors", locked_color));
}

fn check_permission(request: &HttpRequest, perm: PermissionRef, granted: &mut bool) {
    let role = request
        .headers()
        .get("x-role")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    *granted = match role {
        "manager" => true,
        "viewer" => perm.key().contains(":view_"),
        _ => false,
    };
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
            audit::DeclareHistorySources::new(declare_history_sources),
            DeclareDeactivationGuards::new(declare_guards),
        ]
    }

    async fn initialize(&self) -> Result<(), BoxError> {
        install_migrations!(
            m20260101_000001_create_families,
            m20260101_000002_create_colors,
        )?;
        {
            use sizes_migration as migration;
            install_migrations!(m20260101_000003_create_sizes)?;
        }
        {
            use units_migration as migration;
            install_migrations!(m20260101_000004_create_units)?;
        }
        {
            use shapes_migration as migration;
            install_migrations!(m20260101_000005_create_shapes)?;
        }
        Ok(())
    }
}

// **< Client >*************************************************************************************

type Status = web::http::StatusCode;

struct Reply {
    status: Status,
    headers: web::http::HeaderMap,
    body: String,
}

impl Reply {
    fn location(&self) -> &str {
        self.headers
            .get("location")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    }
}

struct Client {
    app: Router,
}

impl Client {
    async fn send(&self, request: web::test::TestRequest) -> Reply {
        let response = web::test::send_request(&self.app, request.to_request()).await;
        let status = response.status();
        let headers = response.headers().clone();
        let body = web::test::read_body_text(response).await;
        Reply {
            status,
            headers,
            body,
        }
    }

    async fn get(&self, uri: &str, role: &str) -> Reply {
        self.send(
            web::test::TestRequest::get()
                .uri(uri)
                .header("x-role", role),
        )
        .await
    }

    async fn post(&self, uri: &str, fields: &[(&str, &str)], role: &str) -> Reply {
        let request = web::test::TestRequest::post()
            .uri(uri)
            .header("x-role", role)
            .form(form(fields));
        self.send(request).await
    }

    async fn htmx_post(&self, uri: &str, role: &str) -> Reply {
        let request = web::test::TestRequest::post()
            .uri(uri)
            .header("x-role", role)
            .header("hx-request", "true")
            .form("");
        self.send(request).await
    }
}

fn form(fields: &[(&str, &str)]) -> String {
    let mut body = String::new();
    for (name, value) in fields {
        if !body.is_empty() {
            body.push('&');
        }
        body.push_str(name);
        body.push('=');
        for byte in value.bytes() {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                body.push(char::from(byte));
            } else {
                body.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    body
}

// A multipart body with `content` in the field `name`: a file (`data.csv`) or a text field.
fn multipart(name: &str, file: bool, content: &str) -> (String, String) {
    let boundary = "----catalog-test-boundary";
    let disposition = if file {
        format!("form-data; name=\"{name}\"; filename=\"data.csv\"\r\nContent-Type: text/csv")
    } else {
        format!("form-data; name=\"{name}\"")
    };
    let body = format!(
        "--{boundary}\r\nContent-Disposition: {disposition}\r\n\r\n{content}\r\n--{boundary}--\r\n"
    );
    (format!("multipart/form-data; boundary={boundary}"), body)
}

impl Client {
    async fn send_multipart(&self, uri: &str, name: &str, file: bool, content: &str) -> Reply {
        let (content_type, body) = multipart(name, file, content);
        let request = web::test::TestRequest::post()
            .uri(uri)
            .header("x-role", "manager")
            .header("content-type", content_type)
            .body(body);
        self.send(request).await
    }

    // Uploads a CSV to preview its import.
    async fn upload(&self, uri: &str, content: &str) -> Reply {
        self.send_multipart(uri, "file", true, content).await
    }

    // Confirms an import, sending the CSV again as the preview form does.
    async fn confirm(&self, uri: &str, csv: &str) -> Reply {
        self.send_multipart(uri, "csv", false, csv).await
    }
}

fn changes() -> Vec<String> {
    CHANGES.lock().unwrap().clone()
}

// Id of the record with the code `code`, taken from the edit link of its row in the list.
async fn id_of(client: &Client, list: &str, code: &str) -> i32 {
    let reply = client
        .get(&format!("{list}?status=all&q={code}"), "manager")
        .await;
    let marker = format!("{list}/");
    reply
        .body
        .match_indices(&marker)
        .find_map(|(at, _)| {
            reply.body[at + marker.len()..]
                .split('/')
                .next()
                .and_then(|id| id.parse().ok())
        })
        .unwrap_or_else(|| panic!("no record {code} in {}", reply.body))
}

// **< Scenarios >**********************************************************************************

// The file of an import admits the smaller of its own limit and `upload.max_request_size` (256 KiB
// here); with 0, only the other one.
#[pagetop::test]
async fn the_file_of_an_import_admits_the_smaller_limit() {
    assert_eq!(import::max_size(1024), Some(1024));
    assert_eq!(import::max_size(1024 * 1024), Some(256 * 1024));
    assert_eq!(import::max_size(0), Some(256 * 1024));
}

#[pagetop::test]
async fn catalog_administration() {
    let app = Application::prepare(&TestApp).await.test();
    let client = Client { app };

    permissions_are_derived_from_the_catalog(&client).await;
    families_are_created(&client).await;
    a_record_is_created_with_its_fields(&client).await;
    invalid_input_is_reported(&client).await;
    the_list_searches_filters_and_pages(&client).await;
    an_edit_is_recorded_and_stale_edits_are_refused(&client).await;
    deactivation_hides_and_guards_refuse(&client).await;
    deletion_is_protected(&client).await;
    viewers_only_view(&client).await;
    a_csv_is_exported_and_imported(&client).await;
    a_catalog_without_code_works_by_its_unique_columns(&client).await;
    the_history_lists_the_changes(&client).await;
    an_inactive_reference_is_kept_but_not_offered(&client).await;
    choices_dates_and_groups_are_stored(&client).await;
    references_are_shown_by_name(&client).await;
    a_hierarchy_refuses_cycles_and_other_scopes(&client).await;
    random_changes_keep_the_tree_valid(&client).await;
    a_failing_auditor_undoes_every_write(&client).await;
    a_name_in_another_language_is_kept(&client).await;
    a_record_without_code_is_found_by_its_name(&client).await;
    names_move_to_the_default_language_on_start(&client).await;
    a_form_painted_with_another_default_language_is_refused(&client).await;
    only_a_new_record_opens_with_the_focus_on_its_first_field(&client).await;
    references_are_offered_in_alphabetical_order(&client).await;
    a_text_with_suggestions_offers_the_values_of_its_column(&client).await;
    the_list_is_sorted_by_the_fields_that_ask_for_it(&client).await;
    the_order_heading_returns_to_the_default_order(&client).await;
    without_display_order_the_records_go_by_name(&client).await;
}

async fn permissions_are_derived_from_the_catalog(client: &Client) {
    let registry = PermissionRegistry::global();
    let keys: Vec<String> = registry.all().map(|p| p.key().into_owned()).collect();
    for key in [
        "catalog:view_families",
        "catalog:manage_families",
        "tests:view_colors",
        "tests:manage_colors",
    ] {
        assert!(keys.iter().any(|k| k == key), "{key} not declared");
    }
    let label = pagetop_catalog::catalog("colors")
        .unwrap()
        .manage_permission()
        .label()
        .get();
    assert_eq!(label.as_deref(), Some("Manage Colors"));

    // Without permissions, nothing is reachable.
    assert_eq!(
        client.get("/admin/tests/colors", "").await.status,
        Status::FORBIDDEN
    );
}

async fn families_are_created(client: &Client) {
    for (code, name) in [("WARM", "Warm"), ("COLD", "Cold")] {
        let reply = client
            .post(
                "/admin/tests/families/new",
                &[("code", code), ("name", name)],
                "manager",
            )
            .await;
        assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
        assert!(reply.location().ends_with("/admin/tests/families"));
    }
    assert!(changes().contains(&"families create WARM code,name,display_order".to_owned()));
}

async fn a_record_is_created_with_its_fields(client: &Client) {
    let warm = id_of(client, "/admin/tests/families", "WARM")
        .await
        .to_string();
    let reply = client
        .post(
            "/admin/tests/colors/new",
            &[
                ("code", "RED"),
                ("name", "Red"),
                ("hex", "#ff0000"),
                ("is_dark", "true"),
                ("shade", "50"),
                ("finish", "gloss"),
                ("family_id", &warm),
                ("display_order", "5"),
                ("i18n-es-es", "Rojo"),
                ("save_and_new", "1"),
            ],
            "manager",
        )
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    // "Save & New" opens an empty creation form.
    assert!(reply.location().ends_with("/admin/tests/colors/new"));
    assert!(
        changes().contains(
            &"colors create RED code,name:en-US,name:es-ES,display_order,\
              hex,is_dark,shade,finish,family_id"
                .to_owned()
        )
    );

    let list = client.get("/admin/tests/colors", "manager").await;
    assert!(list.body.contains("RED"));
    assert!(list.body.contains("#ff0000"));
    assert!(list.body.contains("WARM - Warm"));

    // The translation is shown in its language.
    let list = client
        .get("/admin/tests/colors?lang=es-ES", "manager")
        .await;
    assert!(list.body.contains("Rojo"), "{}", list.body);
    a_form_sent_as_painted_changes_nothing(client, "/admin/tests/colors", "RED").await;
}

// The fields of the edit form of `body` as a browser sends them if nothing is touched. The rest of
// the tests write the names of the fields by hand, so they do not see whether the ones painted are
// those that the server reads.
fn painted_fields(body: &str) -> Vec<(String, String)> {
    let form = body
        .split("<form")
        .find(|form| form.contains(r#"name="row_version""#))
        .and_then(|form| form.split("</form>").next())
        .unwrap_or_else(|| panic!("no edit form in {body}"));
    let mut fields = Vec::new();
    let mut select = String::new();
    for element in form.split('<').skip(1) {
        let (tag, text) = element.split_once('>').unwrap_or((element, ""));
        let attr = |name: &str| {
            tag.split_once(&format!(r#" {name}=""#))
                .and_then(|(_, rest)| rest.split('"').next())
                .map(str::to_owned)
        };
        let value = || attr("value").unwrap_or_default();
        match tag.split_whitespace().next() {
            Some("input") => {
                if attr("type").as_deref() != Some("checkbox") || tag.contains(" checked") {
                    fields.extend(attr("name").map(|name| (name, value())));
                }
            }
            Some("textarea") => fields.extend(attr("name").map(|name| (name, text.to_owned()))),
            Some("select") => select = attr("name").unwrap_or_default(),
            Some("option") if tag.contains(" selected") => fields.push((select.clone(), value())),
            _ => {}
        }
    }
    fields
}

async fn a_form_sent_as_painted_changes_nothing(client: &Client, list: &str, code: &str) {
    let edit = format!("{list}/{}/edit", id_of(client, list, code).await);
    let fields = painted_fields(&client.get(&edit, "manager").await.body);
    let fields: Vec<(&str, &str)> = fields
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let before = changes();
    let reply = client.post(&edit, &fields, "manager").await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(changes(), before, "{fields:?}");
}

async fn invalid_input_is_reported(client: &Client) {
    let before = changes().len();
    let cases: [(&[(&str, &str)], &str); 8] = [
        (
            &[("code", "RED"), ("name", "Again")],
            "Another record already has the same Code.",
        ),
        (&[("code", ""), ("name", "No code")], "Code is required."),
        (
            &[("code", "A B"), ("name", "Spaces")],
            "The code cannot contain spaces.",
        ),
        (
            &[("code", "TOOLONGCODE"), ("name", "Long")],
            "Code can have at most 8 characters.",
        ),
        (&[("code", "X1"), ("name", "")], "Name is required."),
        (
            &[("code", "X2"), ("name", "Shade"), ("shade", "101")],
            "Shade is out of the allowed range.",
        ),
        (
            &[("code", "X3"), ("name", "Finish"), ("finish", "satin")],
            "Finish has a value that is not allowed.",
        ),
        (
            &[("code", "X4"), ("name", "Forbidden")],
            "That name is forbidden.",
        ),
    ];
    for (fields, message) in cases {
        let reply = client
            .post("/admin/tests/colors/new", fields, "manager")
            .await;
        assert_eq!(reply.status, Status::OK);
        assert!(reply.body.contains(message), "{message}: {}", reply.body);
    }
    // A reference to a record that does not exist.
    let reply = client
        .post(
            "/admin/tests/colors/new",
            &[("code", "X5"), ("name", "Ghost"), ("family_id", "999")],
            "manager",
        )
        .await;
    assert!(
        reply
            .body
            .contains("Family has a value that is not allowed.")
    );
    assert_eq!(changes().len(), before, "nothing invalid is recorded");
}

async fn the_list_searches_filters_and_pages(client: &Client) {
    for (code, name) in [("BLUE", "Blue"), ("NAVY", "Navy blue"), ("SKY", "Sky blue")] {
        let reply = client
            .post(
                "/admin/tests/colors/new",
                &[("code", code), ("name", name)],
                "manager",
            )
            .await;
        assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    }
    // Four colors, three per page.
    let first = client.get("/admin/tests/colors?sort=code", "manager").await;
    assert!(first.body.contains("BLUE") && first.body.contains("NAVY"));
    assert!(!first.body.contains("SKY"));
    let second = client
        .get("/admin/tests/colors?sort=code&page=2", "manager")
        .await;
    assert!(second.body.contains("SKY") && !second.body.contains("BLUE"));

    // Search in code or name, case-insensitive; `*` is a wildcard.
    let found = client.get("/admin/tests/colors?q=BLUE", "manager").await;
    assert!(found.body.contains("NAVY") && found.body.contains("SKY"));
    assert!(!found.body.contains(">RED<"));
    let found = client.get("/admin/tests/colors?q=s*", "manager").await;
    assert!(found.body.contains("SKY") && !found.body.contains("NAVY"));
    // `%`, `_` and `!` are literal characters, not wildcards nor the escape.
    let reply = client
        .post(
            "/admin/tests/colors/new",
            &[("code", "GRAY"), ("name", "Gray 50%")],
            "manager",
        )
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    let found = client.get("/admin/tests/colors?q=%25", "manager").await;
    assert!(found.body.contains("GRAY") && !found.body.contains("BLUE"));
    for q in ["_", "!b"] {
        let found = client
            .get(&format!("/admin/tests/colors?q={q}"), "manager")
            .await;
        assert!(found.body.contains("There are no records."), "found by {q}");
    }
}

async fn an_edit_is_recorded_and_stale_edits_are_refused(client: &Client) {
    let id = id_of(client, "/admin/tests/colors", "BLUE").await;
    let edit = format!("/admin/tests/colors/{id}/edit");
    let form = client.get(&edit, "manager").await;
    assert!(
        form.body.contains(r#"name="row_version" value="1""#),
        "{}",
        form.body
    );

    let reply = client
        .post(
            &edit,
            &[
                ("code", "CHANGED"),
                ("name", "Blue sea"),
                ("row_version", "1"),
            ],
            "manager",
        )
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    // The code does not change; only the name is recorded as changed.
    assert!(changes().contains(&"colors update BLUE name:en-US".to_owned()));
    let list = client.get("/admin/tests/colors?q=sea", "manager").await;
    assert!(list.body.contains("BLUE") && !list.body.contains("CHANGED"));

    // Someone else's version: the change is refused and the current values are shown.
    let before = changes().len();
    let reply = client
        .post(&edit, &[("name", "Lost"), ("row_version", "1")], "manager")
        .await;
    assert_eq!(reply.status, Status::OK);
    assert!(reply.body.contains("Someone else has changed this record"));
    assert!(reply.body.contains("Blue sea") && reply.body.contains(r#"value="2""#));
    assert_eq!(changes().len(), before);

    // Saving without changes records nothing.
    let reply = client
        .post(
            &edit,
            &[("name", "Blue sea"), ("row_version", "2")],
            "manager",
        )
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    assert_eq!(changes().len(), before);
}

async fn deactivation_hides_and_guards_refuse(client: &Client) {
    let id = id_of(client, "/admin/tests/colors", "SKY").await;
    let reply = client
        .htmx_post(&format!("/admin/tests/colors/{id}/deactivate"), "manager")
        .await;
    assert_eq!(reply.status, Status::OK);
    assert!(reply.body.contains("The record has been deactivated."));
    assert!(changes().contains(&"colors deactivate SKY is_active".to_owned()));

    let active = client.get("/admin/tests/colors?q=SKY", "manager").await;
    assert!(active.body.contains("There are no records."));
    let inactive = client
        .get("/admin/tests/colors?q=SKY&status=inactive", "manager")
        .await;
    assert!(inactive.body.contains("SKY") && inactive.body.contains("Reactivate"));

    let reply = client
        .htmx_post(&format!("/admin/tests/colors/{id}/reactivate"), "manager")
        .await;
    assert!(reply.body.contains("The record has been reactivated."));
    assert!(changes().contains(&"colors reactivate SKY is_active".to_owned()));

    // A guard refuses to deactivate it, with its reason.
    *LOCKED_ID.lock().unwrap() = id;
    let before = changes().len();
    let reply = client
        .htmx_post(&format!("/admin/tests/colors/{id}/deactivate"), "manager")
        .await;
    assert!(
        reply.body.contains("The color is locked."),
        "{}",
        reply.body
    );
    assert_eq!(changes().len(), before);
    *LOCKED_ID.lock().unwrap() = -1;

    // Without HTMX, back to the list with the message.
    let reply = client
        .post(
            &format!("/admin/tests/colors/{id}/deactivate"),
            &[],
            "manager",
        )
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
}

async fn deletion_is_protected(client: &Client) {
    // A family used by a color cannot be deleted: the foreign key refuses it.
    let warm = id_of(client, "/admin/tests/families", "WARM").await;
    let before = changes().len();
    let reply = client
        .htmx_post(&format!("/admin/tests/families/{warm}/delete"), "manager")
        .await;
    assert!(
        reply.body.contains("The record is in use"),
        "{}",
        reply.body
    );
    assert_eq!(changes().len(), before);

    // One that nobody uses is deleted.
    let cold = id_of(client, "/admin/tests/families", "COLD").await;
    let reply = client
        .htmx_post(&format!("/admin/tests/families/{cold}/delete"), "manager")
        .await;
    assert!(reply.body.contains("The record has been deleted."));
    assert!(
        changes().contains(&"families delete COLD code,name,display_order,is_active".to_owned())
    );
    // The deletion keeps what the record had, also that it was active: each value, and `null` as
    // the new one.
    let history = HISTORY.lock().unwrap();
    let (_, _, deleted) = history
        .iter()
        .rfind(|(table, _, entry)| {
            table == "families" && entry.action() == audit::AuditAction::Delete
        })
        .unwrap();
    assert_eq!(deleted.fields()[0].before(), "COLD");
    assert_eq!(deleted.fields()[3].before(), true);
    assert!(deleted.fields().iter().all(|f| f.after().is_null()));
}

async fn viewers_only_view(client: &Client) {
    let list = client.get("/admin/tests/colors", "viewer").await;
    assert_eq!(list.status, Status::OK);
    assert!(!list.body.contains("/admin/tests/colors/new"));
    assert!(!list.body.contains("Deactivate"));

    // The record of a catalog is its form, shown only to view it.
    let id = id_of(client, "/admin/tests/colors", "RED").await;
    let colors = pagetop_catalog::catalog("colors").unwrap();
    let view = client.get(&colors.record_path(id), "viewer").await;
    assert_eq!(view.status, Status::OK);
    assert!(view.body.contains("disabled"));
    assert!(!view.body.contains("row_version"));

    for uri in [
        "/admin/tests/colors/new".to_owned(),
        format!("/admin/tests/colors/{id}/edit"),
        format!("/admin/tests/colors/{id}/deactivate"),
        format!("/admin/tests/colors/{id}/delete"),
    ] {
        let reply = client.post(&uri, &[("name", "x")], "viewer").await;
        assert_eq!(reply.status, Status::FORBIDDEN, "{uri}");
    }
}

async fn the_history_lists_the_changes(client: &Client) {
    let id = id_of(client, "/admin/tests/colors", "BLUE").await;
    let record = pagetop_catalog::catalog("colors").unwrap().record_path(id);
    let link = format!(r#"href="{record}""#);
    // The row of the record in the list links to it, and its form is sent to it.
    let list = client
        .get("/admin/tests/colors?status=all&q=BLUE", "manager")
        .await;
    assert!(list.body.contains(&link), "{}", list.body);
    let reply = client.get(&record, "manager").await;
    let action = format!(r#"action="{record}""#);
    assert!(reply.body.contains(&action), "{}", reply.body);
    // With a history source declared, the form of the record links to its history.
    assert!(
        reply
            .body
            .contains(&format!("/admin/tests/colors/{id}/history")),
        "{}",
        reply.body
    );

    let reply = client
        .get(&format!("/admin/tests/colors/{id}/history"), "viewer")
        .await;
    assert_eq!(reply.status, Status::OK);
    // The history leads back to the record.
    assert!(reply.body.contains(&link), "{}", reply.body);
    assert!(reply.body.contains("Modified") && reply.body.contains("Created"));
    assert!(reply.body.contains("Blue -&gt; Blue sea"), "{}", reply.body);
    let entries: Vec<_> = HISTORY
        .lock()
        .unwrap()
        .iter()
        .filter(|(c, i, _)| c == "colors" && *i == id.to_string())
        .map(|(_, _, e)| e.action())
        .collect();
    assert_eq!(
        entries,
        [audit::AuditAction::Create, audit::AuditAction::Update]
    );

    // The values are translated into the language of the request, not the default one.
    let red = id_of(client, "/admin/tests/colors", "RED").await;
    let reply = client
        .get(
            &format!("/admin/tests/colors/{red}/history?lang=es-ES"),
            "viewer",
        )
        .await;
    assert!(reply.body.contains("Dark: - -&gt; Sí"), "{}", reply.body);
    assert!(
        reply.body.contains("Finish: - -&gt; Gloss"),
        "{}",
        reply.body
    );
}

async fn a_csv_is_exported_and_imported(client: &Client) {
    let export = client
        .get("/admin/tests/colors/export.csv?status=all", "viewer")
        .await;
    assert_eq!(export.status, Status::OK);
    assert!(
        export
            .headers
            .get("content-disposition")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("attachment; filename=\"colors-"))
    );
    // With the date and the time: `colors-YYYY-MM-DD_HH-MM-SS.csv`.
    let disposition = export.headers["content-disposition"].to_str().unwrap();
    let stamp = &disposition["attachment; filename=\"colors-".len()..disposition.len() - 5];
    assert_eq!(stamp.len(), 19, "{disposition}");
    assert!(
        stamp.chars().enumerate().all(|(i, c)| match i {
            4 | 7 | 13 | 16 => c == '-',
            10 => c == '_',
            _ => c.is_ascii_digit(),
        }),
        "{disposition}"
    );
    let text = export.body.trim_start_matches('\u{FEFF}');
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    assert_eq!(
        lines[0],
        "code,name,display_order,is_active,hex,is_dark,shade,finish,family_id,spare_id,\
         name_i18n:en-GB,name_i18n:es-ES"
    );
    // The reference goes by the code of the family.
    let red = lines.iter().position(|l| l.starts_with("RED,")).unwrap();
    assert!(lines[red].contains(",WARM,"), "{}", lines[red]);

    // The help of the file comes from the definition: its required and key columns, and the limits
    // (the size of the catalog, 64 KiB here, below the one of the server).
    let form = client.get("/admin/tests/colors/import", "manager").await;
    assert!(form.body.contains("Required: Code, Name;"), "{}", form.body);
    assert!(
        form.body.contains("identify each record: Code;"),
        "{}",
        form.body
    );
    assert!(
        form.body.contains("At most 5000 rows and 64 KiB per file."),
        "{}",
        form.body
    );
    let form = client.get("/admin/tests/sizes/import", "manager").await;
    assert!(
        form.body.contains("identify each record: Family, Name;"),
        "{}",
        form.body
    );

    // The export follows the order of the list too, not only its filter.
    let sorted = client
        .get(
            "/admin/tests/colors/export.csv?status=all&sort=code&dir=desc",
            "viewer",
        )
        .await;
    let codes: Vec<&str> = sorted
        .body
        .trim_start_matches('\u{FEFF}')
        .lines()
        .skip(1)
        .map(|l| l.split(',').next().unwrap_or_default())
        .collect();
    let mut descending = codes.clone();
    descending.sort_by(|a, b| b.cmp(a));
    assert!(codes.len() > 1 && codes == descending, "{codes:?}");

    // One change, one new record, the rest unchanged.
    lines[red] = lines[red].replacen("RED,Red,", "RED,Crimson,", 1);
    lines.push("PINK,Pink,7,true,,false,,matte,WARM,,Rosa".to_owned());
    let csv = lines.join("\n");
    let preview = client.upload("/admin/tests/colors/import", &csv).await;
    assert_eq!(preview.status, Status::OK, "{}", preview.body);
    assert!(
        preview.body.contains("1 to create, 1 to change"),
        "{}",
        preview.body
    );
    assert!(preview.body.contains("Will change: Name."));
    let before = changes().len();
    assert!(preview.body.contains("/admin/tests/colors/import/confirm"));
    // Sent again as multipart: as a urlencoded field the CSV would grow up to three times.
    assert!(preview.body.contains("multipart/form-data"));

    // A CSV is read whole in memory, so it cannot exceed `import_max_size` (64 KiB here), in either
    // step.
    let big = format!("{csv}\n{}", "x".repeat(70 * 1024));
    for reply in [
        client.upload("/admin/tests/colors/import", &big).await,
        client
            .confirm("/admin/tests/colors/import/confirm", &big)
            .await,
    ] {
        assert_eq!(reply.status, Status::OK);
        assert!(
            reply.body.contains("The file is too large: at most 64 KiB"),
            "{}",
            reply.body
        );
    }
    // Nor when the whole request exceeds `upload.max_request_size` (256 KiB here): the message is
    // the same. A test request arrives in one chunk, so here it is the request that is too large.
    let huge = format!("{csv}\n{}", "x".repeat(300 * 1024));
    let reply = client.upload("/admin/tests/colors/import", &huge).await;
    assert_eq!(reply.status, Status::OK);
    assert!(
        reply.body.contains("The file is too large: at most 64 KiB"),
        "{}",
        reply.body
    );
    // A second file is not a form of an import.
    let boundary = "----catalog-test-boundary";
    let part = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"data.csv\"\r\n\
         \r\n{csv}\r\n"
    );
    let request = web::test::TestRequest::post()
        .uri("/admin/tests/colors/import")
        .header("x-role", "manager")
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(format!("{part}{part}--{boundary}--\r\n"));
    assert_eq!(client.send(request).await.status, Status::BAD_REQUEST);
    // Each line break counts one byte, `\n` or `\r\n`, as the browser sends them back to confirm
    // (the field is not a file): this CSV of 64 KiB with only `\n` is confirmed below with `\r\n`.
    let full = format!("{csv}{}", "\n".repeat(65_536 - csv.len()));
    let crlf = full.replace('\n', "\r\n");
    assert!(crlf.len() > 65_536);
    let reply = client.upload("/admin/tests/colors/import", &full).await;
    assert!(
        reply.body.contains("1 to create, 1 to change"),
        "{}",
        reply.body
    );
    // A `\r` without a `\n` after it counts, as the `\r\n` that the browser makes of it.
    let returns = format!("{csv}\n{}", "\r".repeat(65 * 1024));
    let reply = client.upload("/admin/tests/colors/import", &returns).await;
    assert!(
        reply.body.contains("The file is too large: at most 64 KiB"),
        "{}",
        reply.body
    );

    // Errors in a row: nothing can be confirmed.
    let wrong = format!("{csv}\nGREY,Grey,0,true,,maybe,,,NOPE,,");
    let reply = client.upload("/admin/tests/colors/import", &wrong).await;
    assert!(
        reply.body.contains("Dark has a value that is not allowed."),
        "{}",
        reply.body
    );
    assert_eq!(
        reply
            .body
            .matches("Family has a value that is not allowed.")
            .count(),
        1,
        "{}",
        reply.body
    );
    assert!(!reply.body.contains("import/confirm"));
    let reply = client
        .upload("/admin/tests/colors/import", "code,name,colour\nA,B,C")
        .await;
    assert!(reply.body.contains("Unknown column"), "{}", reply.body);
    // Nor with a column twice: one of its values would be ignored.
    let reply = client
        .upload("/admin/tests/colors/import", "code,name,name\nRED,A,B")
        .await;
    assert!(
        reply.body.contains(r#"The column "name" is repeated."#),
        "{}",
        reply.body
    );
    // Each row is told by its line, also after blank lines, and the separator comes from the first
    // line that is not blank.
    let reply = client
        .upload(
            "/admin/tests/colors/import",
            "\n\ncode;name\nRED;Crimson\n\nRED;Red\n",
        )
        .await;
    assert!(
        reply.body.contains("The code is repeated in line 4."),
        "{}",
        reply.body
    );
    // At most `import_max_rows` rows (5000 here), not counting the header or the rows without
    // text. Rows with an error before reading the database, so that the preview is quick.
    let rows: String = (1..=5000).map(|i| format!("C{i},x,?\n")).collect();
    let reply = client
        .upload(
            "/admin/tests/colors/import",
            &format!("code,name,is_dark\n{rows},,\n"),
        )
        .await;
    assert!(reply.body.contains("5000 with errors"), "{}", reply.body);
    let reply = client
        .upload(
            "/admin/tests/colors/import",
            &format!("code,name,is_dark\n{rows}C0,x,?\n"),
        )
        .await;
    assert!(
        reply
            .body
            .contains("The file has too many rows: at most 5000 can be imported at once."),
        "{}",
        reply.body
    );

    // Confirmed: everything in one operation, recorded as an import.
    let reply = client
        .confirm("/admin/tests/colors/import/confirm", &crlf)
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    let recorded = changes()[before..].to_vec();
    assert!(
        recorded.contains(&"colors import RED name:en-US".to_owned()),
        "{recorded:?}"
    );
    assert!(
        recorded
            .iter()
            .any(|c| c.starts_with("colors import PINK code,")),
        "{recorded:?}"
    );
    let list = client.get("/admin/tests/colors?q=PINK", "manager").await;
    assert!(list.body.contains("Pink"));

    // Importing again changes nothing.
    let before = changes().len();
    let preview = client.upload("/admin/tests/colors/import", &csv).await;
    assert!(
        preview.body.contains("0 to create, 0 to change"),
        "{}",
        preview.body
    );
    assert_eq!(changes().len(), before);

    // A file without the columns of the translations keeps the ones each record has.
    assert!(lines[red].ends_with(",Rojo"), "{}", lines[red]);
    let preview = client
        .upload("/admin/tests/colors/import", "code,name\nRED,Crimson")
        .await;
    assert!(
        preview.body.contains("0 to create, 0 to change"),
        "{}",
        preview.body
    );

    // Translations written without text are read as none, as the form leaves them.
    let sql = r#"UPDATE colors SET name_i18n = '{"en-GB": 5, "es-ES": " "}' WHERE code = 'PINK'"#;
    dbconn().execute_unprepared(sql).await.unwrap();
    a_form_sent_as_painted_changes_nothing(client, "/admin/tests/colors", "PINK").await;
}

async fn a_catalog_without_code_works_by_its_unique_columns(client: &Client) {
    let warm = id_of(client, "/admin/tests/families", "WARM")
        .await
        .to_string();
    let post = |name: &'static str, inches: &'static str| {
        let warm = warm.clone();
        async move {
            client
                .post(
                    "/admin/tests/sizes/new",
                    &[("family_id", &warm), ("name", name), ("inches", inches)],
                    "manager",
                )
                .await
        }
    };
    // No code: the form has no code field, and the comma is a decimal separator.
    let form = client.get("/admin/tests/sizes/new", "manager").await;
    assert!(!form.body.contains(r#"name="code""#));
    let reply = post("Small", "10,5").await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert!(
        changes()
            .contains(&"sizes create Small name:en-US,display_order,family_id,inches".to_owned())
    );

    // The combination of family and name cannot repeat.
    let reply = post("Small", "11").await;
    assert!(
        reply
            .body
            .contains("Another record already has the same combination of Family and Name."),
        "{}",
        reply.body
    );
    for (inches, message) in [
        ("abc", "Inches must be a number."),
        ("0,5", "Inches is out of the allowed range."),
    ] {
        let reply = post("Big", inches).await;
        assert!(reply.body.contains(message), "{inches}: {}", reply.body);
    }

    // The list has no code column, shows the decimal, filters by family and names the record with
    // its qualifier.
    let list = client
        .get(&format!("/admin/tests/sizes?f_family_id={warm}"), "manager")
        .await;
    assert!(list.body.contains("10.5"), "{}", list.body);
    assert!(list.body.contains("Small (Warm)"), "{}", list.body);
    assert!(list.body.contains(r#"name="f_family_id""#));
    let other = client
        .get("/admin/tests/sizes?f_family_id=999", "manager")
        .await;
    assert!(other.body.contains("There are no records."));

    // The CSV identifies the record by family (its code) and name.
    let export = client.get("/admin/tests/sizes/export.csv", "manager").await;
    let text = export.body.trim_start_matches('\u{FEFF}');
    assert!(
        text.starts_with("name,display_order,is_active,family_id,inches"),
        "{text}"
    );
    assert!(text.contains("Small,0,true,WARM,10.5"), "{text}");
    let csv = "name,family_id,inches\nSmall,WARM,12\nLarge,WARM,30\n";
    let preview = client.upload("/admin/tests/sizes/import", csv).await;
    assert!(
        preview.body.contains("1 to create, 1 to change"),
        "{}",
        preview.body
    );
    let reply = client
        .confirm("/admin/tests/sizes/import/confirm", csv)
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert!(changes().contains(&"sizes import Small inches".to_owned()));
}

// A deactivated family is not offered for a new color, but the color that already has it keeps
// it, marked as inactive.
async fn an_inactive_reference_is_kept_but_not_offered(client: &Client) {
    let warm = id_of(client, "/admin/tests/families", "WARM").await;
    let red = id_of(client, "/admin/tests/colors", "RED").await;
    let reply = client
        .htmx_post(
            &format!("/admin/tests/families/{warm}/deactivate"),
            "manager",
        )
        .await;
    assert!(reply.body.contains("The record has been deactivated."));
    let option = format!(r#"<option value="{warm}""#);

    let new = client.get("/admin/tests/colors/new", "manager").await;
    assert!(!new.body.contains(&option), "{}", new.body);

    // Only in the field that has it: the other one that refers to the families does not offer it.
    let edit = client
        .get(&format!("/admin/tests/colors/{red}/edit"), "manager")
        .await;
    assert_eq!(edit.body.matches(&option).count(), 1, "{}", edit.body);
    assert!(edit.body.contains("Warm (inactive)"), "{}", edit.body);
    // With a warning below that field, which can be saved as it is.
    assert_eq!(
        edit.body.matches("form-field-warning").count(),
        1,
        "{}",
        edit.body
    );
    assert!(
        edit.body.contains(
            "&quot;WARM - Warm&quot; is inactive. You can save the record with it; if you change \
             it, choose an active one."
        ),
        "{}",
        edit.body
    );
    // Only where that is true. Not for who can only view the record.
    let colors = pagetop_catalog::catalog("colors").unwrap();
    let view = client.get(&colors.record_path(red), "viewer").await;
    assert!(view.body.contains("Warm (inactive)"), "{}", view.body);
    assert!(!view.body.contains("form-field-warning"), "{}", view.body);
    // Nor in a field that did not have it: taking it there is refused, and the form comes back
    // with the warning only in the field that already had it.
    let warm_id = warm.to_string();
    let edit_uri = format!("/admin/tests/colors/{red}/edit");
    let reply = post_painted(client, &edit_uri, &[("spare_id", &warm_id)]).await;
    let refused = "Spare family has a value that is not allowed.";
    assert!(reply.body.contains(refused), "{}", reply.body);
    assert_eq!(reply.body.matches(&option).count(), 2, "{}", reply.body);
    assert_eq!(
        reply.body.matches("form-field-warning").count(),
        1,
        "{}",
        reply.body
    );
    // Nor in a new record, which cannot be saved with it.
    let reply = client
        .post(
            "/admin/tests/colors/new",
            &[("code", "X6"), ("name", "Dusk"), ("family_id", &warm_id)],
            "manager",
        )
        .await;
    let refused = "Family has a value that is not allowed.";
    assert!(reply.body.contains(refused), "{}", reply.body);
    assert_eq!(reply.body.matches(&option).count(), 1, "{}", reply.body);
    assert!(!reply.body.contains("form-field-warning"), "{}", reply.body);

    // But a color cannot be reactivated with an inactive family, from its page or from a CSV,
    // until the family is reactivated.
    let set_active = |id: i32, catalog: &'static str, action: &'static str| async move {
        client
            .htmx_post(&format!("/admin/tests/{catalog}/{id}/{action}"), "manager")
            .await
    };
    let reply = set_active(red, "colors", "deactivate").await;
    assert!(reply.body.contains("The record has been deactivated."));
    let refused = "Family: the chosen record is inactive";
    let reply = set_active(red, "colors", "reactivate").await;
    assert!(reply.body.contains(refused), "{}", reply.body);
    let csv = "code,name,is_active\nRED,Crimson,true\n";
    let preview = client.upload("/admin/tests/colors/import", csv).await;
    assert!(preview.body.contains(refused), "{}", preview.body);
    let reply = client
        .confirm("/admin/tests/colors/import/confirm", csv)
        .await;
    assert_eq!(reply.status, Status::OK, "{}", reply.body);
    assert!(
        reply
            .body
            .contains("The data have changed since the preview."),
        "{}",
        reply.body
    );

    let reply = set_active(warm, "families", "reactivate").await;
    assert!(reply.body.contains("The record has been reactivated."));
    let reply = set_active(red, "colors", "reactivate").await;
    assert!(
        reply.body.contains("The record has been reactivated."),
        "{}",
        reply.body
    );
}

async fn choices_dates_and_groups_are_stored(client: &Client) {
    let units = "/admin/tests/units";
    let reply = client
        .post(
            "/admin/tests/families/new",
            &[("code", "TEAL"), ("name", "Teal")],
            "manager",
        )
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    let family = id_of(client, "/admin/tests/families", "TEAL")
        .await
        .to_string();

    // The form has one box per option, a date field and the control of the group instead of a
    // field for its column.
    let reply = client.get(&format!("{units}/new"), "manager").await;
    assert!(reply.body.contains("name=\"tags:green\""), "{}", reply.body);
    assert!(reply.body.contains("name=\"valid_to\""), "{}", reply.body);
    assert_eq!(
        reply.body.matches("name=\"badge\"").count(),
        1,
        "{}",
        reply.body
    );
    assert!(
        reply.body.contains("data-group=\"badge\""),
        "{}",
        reply.body
    );

    let fields = |code: &'static str, badge: &'static str| {
        vec![
            ("code", code),
            ("name", "Unit"),
            ("family_id", family.as_str()),
            ("tags:blue", "on"),
            ("tags:red", "on"),
            ("valid_to", "2030-06-30"),
            ("badge", badge),
        ]
    };

    // The group checks its values and normalizes them.
    let reply = client
        .post(&format!("{units}/new"), &fields("U1", "red"), "manager")
        .await;
    assert_eq!(reply.status, Status::OK);
    assert!(
        reply.body.contains("The badge is not a color."),
        "{}",
        reply.body
    );
    let reply = client
        .post(&format!("{units}/new"), &fields("U1", "#AABBCC"), "manager")
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);

    // A wrong date and an option that does not exist are refused.
    let mut wrong = fields("U2", "");
    wrong[5].1 = "30/02/2030";
    let reply = client
        .post(&format!("{units}/new"), &wrong, "manager")
        .await;
    assert_eq!(reply.status, Status::OK);
    assert!(
        reply.body.contains("Valid to is not a valid date"),
        "{}",
        reply.body
    );
    let csv = "code;name;family_id;tags\nU2;Unit;TEAL;red,purple\n";
    let reply = client.upload(&format!("{units}/import"), csv).await;
    assert!(
        reply.body.contains("Tags has a value that is not allowed"),
        "{}",
        reply.body
    );

    // The group knows the stored values only in the form that edits the record, also when it comes
    // back with what was typed: not in a new one, nor in the read-only view.
    let reply = client.get(&format!("{units}/new"), "manager").await;
    assert!(!reply.body.contains("data-stored"), "{}", reply.body);
    let unit = id_of(client, units, "U1").await;
    let edit = format!("{units}/{unit}/edit");
    let reply = client.get(&edit, "viewer").await;
    assert!(
        reply
            .body
            .contains(r##"value="#aabbcc" data-group="badge""##)
            && !reply.body.contains("data-stored"),
        "{}",
        reply.body
    );
    let stored = r##"data-group="badge" data-stored="#aabbcc""##;
    let reply = client.get(&edit, "manager").await;
    assert!(
        reply
            .body
            .contains(&format!(r##"value="#aabbcc" {stored}"##)),
        "{}",
        reply.body
    );
    let mut wrong = fields("U1", "red");
    wrong.push(("row_version", "1"));
    let reply = client.post(&edit, &wrong, "manager").await;
    assert!(
        reply.body.contains("The badge is not a color.")
            && reply.body.contains(&format!(r#"value="red" {stored}"#)),
        "{}",
        reply.body
    );

    // Stored in the order of the options, normalized, and shown with their labels.
    let reply = client.get(&format!("{units}?q=U1"), "manager").await;
    assert!(reply.body.contains("Red, Blue"), "{}", reply.body);
    assert!(reply.body.contains("#aabbcc"), "{}", reply.body);
    assert!(
        changes().iter().any(|c| c.starts_with("units create U1 ")),
        "{:?}",
        changes()
    );

    // In the CSV, the options go separated by commas and the date in ISO 8601.
    let reply = client.get(&format!("{units}/export.csv"), "manager").await;
    assert!(reply.body.contains("red,blue"), "{}", reply.body);
    assert!(reply.body.contains("2030-06-30"), "{}", reply.body);
    let csv = "code;name;family_id;tags;valid_to;badge\nU1;Unit;TEAL;green;2031-01-15;#AABBCC\n";
    let reply = client
        .confirm(&format!("{units}/import/confirm"), csv)
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    let reply = client.get(&format!("{units}?q=U1"), "manager").await;
    assert!(reply.body.contains("Green"), "{}", reply.body);
    assert!(!reply.body.contains("Red, Blue"), "{}", reply.body);

    // The history shows the options with their labels and the dates in the format of the language.
    let id = id_of(client, units, "U1").await;
    let reply = client.get(&format!("{units}/{id}/history"), "viewer").await;
    assert!(
        reply.body.contains("Tags: Red, Blue -&gt; Green"),
        "{}",
        reply.body
    );
    assert!(
        reply.body.contains("Valid to: 06/30/2030 -&gt; 01/15/2031"),
        "{}",
        reply.body
    );

    // No option chosen is `NULL`, like any empty field, not the JSON value `null`.
    let reply = client
        .post(
            &format!("{units}/new"),
            &[("code", "U2"), ("name", "Unit"), ("family_id", &family)],
            "manager",
        )
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(
        scalar("SELECT COUNT(*) FROM units WHERE code = 'U2' AND tags IS NULL").await,
        1
    );

    let csv =
        "code;name;family_id;tags;valid_to;badge\nPINK;Unit;TEAL;green,Pale Pink;2031-01-15;\n";
    let reply = client
        .confirm(&format!("{units}/import/confirm"), csv)
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    a_form_sent_as_painted_changes_nothing(client, units, "PINK").await;
}

async fn references_are_shown_by_name(client: &Client) {
    dbconn()
        .execute_unprepared(
            "INSERT INTO keepers (id, card, name) VALUES \
             (70, 'K-ANA', 'Ana <i>A</i>'), (80, 'K-BEA', 'Bea'), (90, NULL, 'Eva')",
        )
        .await
        .unwrap();
    let units = "/admin/tests/units";
    let family = id_of(client, "/admin/tests/families", "TEAL")
        .await
        .to_string();
    let size = scalar("SELECT id FROM sizes WHERE name = 'Small'")
        .await
        .to_string();
    let asked = || std::mem::take(&mut *KEEPERS_ASKED.lock().unwrap());
    let fields = |code: &'static str, keeper: &'static str| {
        vec![
            ("code", code),
            ("name", "Kept"),
            ("family_id", family.as_str()),
            ("size_id", size.as_str()),
            ("keeper_id", keeper),
        ]
    };
    for (code, keeper) in [("K1", "70"), ("K2", "70"), ("K3", "90")] {
        let reply = client
            .post(&format!("{units}/new"), &fields(code, keeper), "manager")
            .await;
        assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    }
    // One that does not exist is refused by the database, which is not a failure of the system: the
    // form comes back with what was written.
    let id = id_of(client, units, "K1").await;
    let mut changed = fields("K1", "99");
    changed.push(("row_version", "1"));
    for (path, sent) in [
        ("new".to_owned(), fields("K4", "99")),
        (format!("{id}/edit"), changed),
    ] {
        let reply = client
            .post(&format!("{units}/{path}"), &sent, "manager")
            .await;
        assert_eq!(reply.status, Status::OK, "{path}: {}", reply.body);
        assert!(
            reply
                .body
                .contains("The record refers to another one that does not exist."),
            "{path}: {}",
            reply.body
        );
        assert!(reply.body.contains(r#"value="99""#), "{}", reply.body);
    }

    // The list shows the name, or the number without one, and asks once for those of its page. The
    // name of a record of another catalog includes its qualifier.
    asked();
    let reply = client.get(&format!("{units}?q=Kept"), "manager").await;
    assert_eq!(
        reply.body.matches(">Ana &lt;i&gt;A&lt;/i&gt;<").count(),
        2,
        "{}",
        reply.body
    );
    assert!(reply.body.contains(">90<"), "{}", reply.body);
    assert!(reply.body.contains(">Small (Warm)<"), "{}", reply.body);
    assert_eq!(asked(), ["[70, 90]"]);
    // Nothing to ask for if no record of the page has one.
    let reply = client.get(&format!("{units}?q=U2"), "manager").await;
    assert_eq!(reply.status, Status::OK);
    assert!(asked().is_empty());

    // In the CSV, its key, both ways. Each key is asked for once, as it is written.
    let reply = client
        .get(&format!("{units}/export.csv?q=Kept"), "manager")
        .await;
    assert_eq!(reply.body.matches(",K-ANA").count(), 2, "{}", reply.body);
    assert!(reply.body.contains(",90"), "{}", reply.body);
    assert_eq!(asked(), ["[70, 90]"]);
    let csv = "code;name;keeper_id\nK1;Kept; K-BEA \nK2;Kept;k-bea\nK3;Kept;K-BEA\n";
    let reply = client
        .confirm(&format!("{units}/import/confirm"), csv)
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(asked(), [r#"["K-BEA", "k-bea"]"#]);
    assert_eq!(
        scalar("SELECT COUNT(*) FROM units WHERE name = 'Kept' AND keeper_id = 80").await,
        3
    );
    // A key of nobody is refused, and so is an id, which is not the key. One with control
    // characters is not even asked for: some engines fail with them.
    for (wrong, keys) in [
        ("K-EVA", vec![r#"["K-EVA"]"#]),
        ("70", vec![r#"["70"]"#]),
        ("K\u{0}ANA", vec![]),
    ] {
        let csv = format!("code;name;keeper_id\nK1;Kept;{wrong}\n");
        let reply = client.upload(&format!("{units}/import"), &csv).await;
        assert!(
            reply
                .body
                .contains("Keeper has a value that is not allowed."),
            "{wrong:?}: {}",
            reply.body
        );
        // And only that: it must not seem that the file takes a number.
        assert_eq!(
            reply.body.matches("<div>Keeper ").count(),
            1,
            "{wrong:?}: {}",
            reply.body
        );
        assert_eq!(asked(), keys);
    }
    // Empty, it is cleared; without its column, it does not change.
    for csv in [
        "code;name;keeper_id\nK2;Kept;\n",
        "code;name\nK1;Kept too\n",
    ] {
        let reply = client
            .confirm(&format!("{units}/import/confirm"), csv)
            .await;
        assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
        assert!(asked().is_empty());
        assert_eq!(
            scalar("SELECT COUNT(*) FROM units WHERE keeper_id = 80").await,
            2
        );
    }

    // The history shows the names too, and those of the records of other catalogs.
    let reply = client.get(&format!("{units}/{id}/history"), "viewer").await;
    for change in [
        "Keeper: - -&gt; Ana &lt;i&gt;A&lt;/i&gt;",
        "Keeper: Ana &lt;i&gt;A&lt;/i&gt; -&gt; Bea",
        "Family: - -&gt; TEAL - Teal",
        "Size: - -&gt; Small (Warm)",
    ] {
        assert!(reply.body.contains(change), "{change}: {}", reply.body);
    }
    assert_eq!(asked(), ["[70, 80]"]);
}

// A single number of a query.
async fn scalar(sql: &str) -> i64 {
    let db = dbconn();
    db.query_one(sea_orm::Statement::from_string(
        db.get_database_backend(),
        sql,
    ))
    .await
    .expect("query")
    .expect("row")
    .try_get_by_index::<i64>(0)
    .expect("value")
}

// A single text of a query.
async fn text(sql: &str) -> String {
    let db = dbconn();
    db.query_one(sea_orm::Statement::from_string(
        db.get_database_backend(),
        sql,
    ))
    .await
    .expect("query")
    .expect("row")
    .try_get_by_index::<String>(0)
    .expect("value")
}

// The version of the record in its edit form.
async fn version_of(client: &Client, edit: &str) -> String {
    let page = client.get(edit, "manager").await;
    page.body
        .split("name=\"row_version\" value=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_else(|| panic!("no row_version in {}", page.body))
        .to_owned()
}

async fn a_hierarchy_refuses_cycles_and_other_scopes(client: &Client) {
    let units = "/admin/tests/units";
    let teal = id_of(client, "/admin/tests/families", "TEAL")
        .await
        .to_string();
    let parent = id_of(client, units, "U1").await.to_string();
    let create = |code: &'static str, family: String, parent: String| async move {
        let fields = [
            ("code", code),
            ("name", code),
            ("family_id", family.as_str()),
            ("parent_id", parent.as_str()),
        ];
        client
            .post(&format!("{units}/new"), &fields, "manager")
            .await
    };
    assert_eq!(
        create("U3", teal.clone(), parent.clone()).await.status,
        Status::SEE_OTHER
    );
    let child = id_of(client, units, "U3").await.to_string();

    // The parent must share the family.
    let reply = client
        .post(
            "/admin/tests/families/new",
            &[("code", "HOT"), ("name", "Hot")],
            "manager",
        )
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER);
    let hot = id_of(client, "/admin/tests/families", "HOT")
        .await
        .to_string();
    let reply = create("U4", hot.clone(), parent.clone()).await;
    assert_eq!(reply.status, Status::OK);
    assert!(
        reply
            .body
            .contains("Parent must have the same Family as this record."),
        "{}",
        reply.body
    );

    // A record cannot hang from itself or from one below it, nor change its family while others
    // hang from it.
    let edit = format!("{units}/{parent}/edit");
    let version = version_of(client, &edit).await;
    let post = |family: &str, own: &str| {
        let fields = [
            ("name", "Unit".to_owned()),
            ("family_id", family.to_owned()),
            ("parent_id", own.to_owned()),
            ("row_version", version.clone()),
        ];
        let edit = edit.clone();
        async move {
            let fields: Vec<(&str, &str)> = fields.iter().map(|(k, v)| (*k, v.as_str())).collect();
            client.post(&edit, &fields, "manager").await
        }
    };
    for own in [&parent, &child] {
        let reply = post(&teal, own).await;
        assert_eq!(reply.status, Status::OK, "{}", reply.body);
        assert!(
            reply
                .body
                .contains("Parent cannot be the record itself nor one below it."),
            "{}",
            reply.body
        );
    }
    let reply = post(&hot, "").await;
    assert_eq!(reply.status, Status::OK, "{}", reply.body);
    assert!(
        reply
            .body
            .contains("Family cannot change while other records depend on this one"),
        "{}",
        reply.body
    );

    // Two rows of a CSV, valid one by one, cannot form a cycle together: the import is refused
    // when it is confirmed, with nothing written.
    for code in ["U5", "U6"] {
        assert_eq!(
            create(code, teal.clone(), String::new()).await.status,
            Status::SEE_OTHER
        );
    }
    let csv = "code;name;family_id;parent_id\nU5;U5;TEAL;U6\nU6;U6;TEAL;U5\n";
    let preview = client.upload(&format!("{units}/import"), csv).await;
    // Each row is valid on its own, so the preview offers to import them.
    assert!(
        preview.body.contains(">Import CSV</button>"),
        "{}",
        preview.body
    );
    let reply = client
        .confirm(&format!("{units}/import/confirm"), csv)
        .await;
    assert_eq!(reply.status, Status::OK, "{}", reply.body);
    assert!(
        reply
            .body
            .contains("Line 3: Parent cannot be the record itself nor one below it."),
        "{}",
        reply.body
    );
    assert_eq!(
        scalar("SELECT COUNT(*) FROM units WHERE code IN ('U5', 'U6') AND parent_id IS NULL").await,
        2
    );

    // Nor can a row deactivate a record that an earlier row of the same CSV put an active record
    // below.
    let csv = "code;name;family_id;parent_id;is_active\nU6;U6;TEAL;U5;true\nU5;U5;TEAL;;false\n";
    let preview = client.upload(&format!("{units}/import"), csv).await;
    assert!(
        preview.body.contains(">Import CSV</button>"),
        "{}",
        preview.body
    );
    let reply = client
        .confirm(&format!("{units}/import/confirm"), csv)
        .await;
    assert!(
        reply
            .body
            .contains("Line 3: One active record depends on this one"),
        "{}",
        reply.body
    );
    assert_eq!(
        scalar("SELECT COUNT(*) FROM units WHERE code = 'U5' AND is_active").await,
        1
    );

    // A record with active records below it cannot be deactivated, and one cannot be reactivated
    // below an inactive one.
    let deactivate = |id: String| async move {
        client
            .htmx_post(&format!("{units}/{id}/deactivate"), "manager")
            .await
    };
    let reply = deactivate(parent.clone()).await;
    assert!(
        reply.body.contains("One active record depends on this one"),
        "{}",
        reply.body
    );
    for id in [&child, &parent] {
        let reply = deactivate(id.clone()).await;
        assert!(
            reply.body.contains("The record has been deactivated."),
            "{}",
            reply.body
        );
    }
    let reply = client
        .htmx_post(&format!("{units}/{child}/reactivate"), "manager")
        .await;
    assert!(
        reply
            .body
            .contains("Parent: the chosen record is inactive; reactivate it first."),
        "{}",
        reply.body
    );
}

// **< Random changes to a hierarchy >**************************************************************

// A unit as it is stored, to check the tree in the database itself, not through the pages.
#[derive(Clone, Debug)]
struct Node {
    id: i32,
    code: String,
    family_id: i32,
    parent_id: Option<i32>,
    is_active: bool,
    row_version: i32,
}

async fn nodes() -> Vec<Node> {
    let db = dbconn();
    db.query_all(sea_orm::Statement::from_string(
        db.get_database_backend(),
        "SELECT id, code, family_id, parent_id, is_active, row_version FROM units \
         WHERE code LIKE 'R%' ORDER BY id",
    ))
    .await
    .expect("units")
    .iter()
    .map(|row| Node {
        id: row.try_get("", "id").unwrap(),
        code: row.try_get("", "code").unwrap(),
        family_id: row.try_get("", "family_id").unwrap(),
        parent_id: row.try_get("", "parent_id").unwrap(),
        is_active: row.try_get("", "is_active").unwrap(),
        row_version: row.try_get("", "row_version").unwrap(),
    })
    .collect()
}

// The rules of the tree, checked on the rows: no cycles, the parent in the same family, and no
// active unit below an inactive one.
fn broken_rules(nodes: &[Node]) -> Vec<String> {
    let by_id = |id: i32| nodes.iter().find(|n| n.id == id);
    let mut broken = Vec::new();
    for node in nodes {
        let Some(parent) = node.parent_id.and_then(by_id) else {
            continue;
        };
        if parent.family_id != node.family_id {
            broken.push(format!(
                "{} is in another family than {}",
                node.code, parent.code
            ));
        }
        if node.is_active && !parent.is_active {
            broken.push(format!(
                "{} is active below inactive {}",
                node.code, parent.code
            ));
        }
        let mut current = Some(parent);
        let mut steps = 0;
        while let Some(up) = current {
            if up.id == node.id || steps > nodes.len() {
                broken.push(format!("{} is in a cycle", node.code));
                break;
            }
            steps += 1;
            current = up.parent_id.and_then(by_id);
        }
    }
    broken
}

// A small deterministic generator (xorshift), so that a failure can be repeated.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

// Hundreds of random changes through the pages (create, move, change family, deactivate,
// reactivate, delete, and imports of several rows that depend on each other), checking the rules
// of the tree in the database after each one. Refusals are expected; a broken rule or a server
// error is a failure.
async fn random_changes_keep_the_tree_valid(client: &Client) {
    let units = "/admin/tests/units";
    let mut families = Vec::new();
    for code in ["RA", "RB"] {
        let reply = client
            .post(
                "/admin/tests/families/new",
                &[("code", code), ("name", code)],
                "manager",
            )
            .await;
        assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
        families.push((
            code,
            id_of(client, "/admin/tests/families", code)
                .await
                .to_string(),
        ));
    }
    let mut random = Random(0x5eed_cafe_f00d_1234);
    let mut created = 0;
    let mut accepted = [0usize; 6];
    for step in 0..400 {
        let tree = nodes().await;
        let pick = |random: &mut Random| -> Option<Node> {
            (!tree.is_empty()).then(|| tree[random.below(tree.len())].clone())
        };
        let (family_code, family) = families[random.below(2)].clone();
        // Half of the time without parent, so that there are several roots.
        let parent = if random.below(2) == 0 {
            None
        } else {
            pick(&mut random)
        };
        let parent_id = parent.as_ref().map_or(String::new(), |p| p.id.to_string());
        let operation = if tree.len() < 4 { 0 } else { random.below(6) };
        let (reply, done) = match operation {
            0 => {
                created += 1;
                let code = format!("R{created}");
                let fields = [
                    ("code", code.as_str()),
                    ("name", code.as_str()),
                    ("family_id", family.as_str()),
                    ("parent_id", parent_id.as_str()),
                ];
                let reply = client
                    .post(&format!("{units}/new"), &fields, "manager")
                    .await;
                let done = reply.status == Status::SEE_OTHER;
                (reply, done)
            }
            1 => {
                let node = pick(&mut random).unwrap();
                let version = node.row_version.to_string();
                let fields = [
                    ("name", node.code.as_str()),
                    ("family_id", family.as_str()),
                    ("parent_id", parent_id.as_str()),
                    ("row_version", version.as_str()),
                ];
                let edit = format!("{units}/{}/edit", node.id);
                let reply = client.post(&edit, &fields, "manager").await;
                let done = reply.status == Status::SEE_OTHER;
                (reply, done)
            }
            2..=4 => {
                let node = pick(&mut random).unwrap();
                let action = ["deactivate", "reactivate", "delete"][operation - 2];
                let reply = client
                    .htmx_post(&format!("{units}/{}/{action}", node.id), "manager")
                    .await;
                let done = reply.body.contains("The record has been");
                (reply, done)
            }
            _ => {
                // Two to four rows that change existing units, in a random order.
                let mut csv = String::from("code;name;family_id;parent_id;is_active\n");
                for _ in 0..2 + random.below(3) {
                    let node = pick(&mut random).unwrap();
                    let (family_code, _) = families[random.below(2)];
                    let parent = match random.below(3) {
                        0 => String::new(),
                        _ => pick(&mut random).unwrap().code,
                    };
                    let active = ["", "true", "false"][random.below(3)];
                    csv.push_str(&format!(
                        "{0};{0};{family_code};{parent};{active}\n",
                        node.code
                    ));
                }
                let reply = client
                    .confirm(&format!("{units}/import/confirm"), &csv)
                    .await;
                let done = reply.status == Status::SEE_OTHER;
                (reply, done)
            }
        };
        let _ = family_code;
        assert!(
            !reply.status.is_server_error() && !reply.body.contains("could not be completed"),
            "step {step}, operation {operation}: {} {}",
            reply.status,
            reply.body
        );
        if done {
            accepted[operation] += 1;
        }
        let broken = broken_rules(&nodes().await);
        assert!(
            broken.is_empty(),
            "step {step}, operation {operation}: {broken:?}"
        );
    }
    // Every kind of change was accepted at least once, so the run checked something.
    assert!(accepted.iter().all(|n| *n > 0), "accepted: {accepted:?}");
}

// A failing auditor undoes every write (create, edit, deactivation, deletion and import), and its
// error does not reach the page.
async fn a_failing_auditor_undoes_every_write(client: &Client) {
    let families = "/admin/tests/families";
    let reply = client
        .post(
            &format!("{families}/new"),
            &[("code", "SPARE"), ("name", "Spare")],
            "manager",
        )
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    let spare = id_of(client, families, "SPARE").await;
    let edit = format!("{families}/{spare}/edit");
    let version = version_of(client, &edit).await;
    let before = changes().len();

    FAIL.store(true, Ordering::Relaxed);
    let replies = [
        client
            .post(
                &format!("{families}/new"),
                &[("code", "LOST"), ("name", "Lost")],
                "manager",
            )
            .await,
        client
            .post(
                &edit,
                &[("name", "Lost"), ("row_version", version.as_str())],
                "manager",
            )
            .await,
        client
            .htmx_post(&format!("{families}/{spare}/deactivate"), "manager")
            .await,
        client
            .htmx_post(&format!("{families}/{spare}/delete"), "manager")
            .await,
        client
            .confirm(
                &format!("{families}/import/confirm"),
                "code,name\nSPARE,Lost\nLOST,Lost\n",
            )
            .await,
    ];
    FAIL.store(false, Ordering::Relaxed);

    for reply in &replies {
        assert_eq!(
            reply.status,
            Status::INTERNAL_SERVER_ERROR,
            "{}",
            reply.body
        );
        assert!(!reply.body.contains("unavailable"), "{}", reply.body);
    }
    assert_eq!(changes().len(), before);
    // Nothing was written: the record is still active, with its name and version, and there is
    // no new one.
    let active = client.get(&format!("{families}?q=SPARE"), "manager").await;
    assert!(active.body.contains("Spare"), "{}", active.body);
    assert_eq!(version_of(client, &edit).await, version);
    let lost = client
        .get(&format!("{families}?status=all&q=LOST"), "manager")
        .await;
    assert!(lost.body.contains("There are no records."), "{}", lost.body);
}

// The name columns of the color `code`: the name, its language and the other languages.
async fn stored_name(code: &str) -> String {
    let db = dbconn();
    let sql = format!(
        "SELECT name || ' | ' || name_lang || ' | ' || COALESCE(name_i18n, '-') \
         FROM colors WHERE code = '{code}'"
    );
    db.query_one(sea_orm::Statement::from_string(
        db.get_database_backend(),
        sql,
    ))
    .await
    .expect("query")
    .expect("row")
    .try_get_by_index::<String>(0)
    .expect("value")
}

// Sends the edit form `edit` as painted, with the values `changed` instead.
async fn post_painted(client: &Client, edit: &str, changed: &[(&str, &str)]) -> Reply {
    let mut fields = painted_fields(&client.get(edit, "manager").await.body);
    for (name, value) in changed {
        match fields.iter_mut().find(|(n, _)| n == name) {
            Some(field) => field.1 = (*value).to_owned(),
            None => fields.push(((*name).to_owned(), (*value).to_owned())),
        }
    }
    let fields: Vec<(&str, &str)> = fields
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    client.post(edit, &fields, "manager").await
}

// Whether the field `name` of the form in `body` is marked as required.
fn required(body: &str, name: &str) -> bool {
    body.split("<input")
        .find(|input| input.contains(&format!(r#" name="{name}""#)))
        .and_then(|input| input.split('>').next())
        .unwrap_or_else(|| panic!("no field {name} in {body}"))
        .contains(" required")
}

// Records written while the default language was another one, simulated in Spanish because the
// tests use English: TEAL has its English name among the translations, and a French one that the
// form does not show; OCHRE and UMBER have no English name at all.
async fn a_name_in_another_language_is_kept(client: &Client) {
    let at = "'2026-01-01 00:00:00'";
    let teal = r#"'{"en-US": "Teal", "fr-FR": "Sarcelle"}'"#;
    let sql = format!(
        "INSERT INTO colors (code, name, name_lang, name_i18n, created_at, updated_at) VALUES
         ('TEAL', 'Verde azulado', 'es-ES', {teal}, {at}, {at}),
         ('OCHRE', 'Ocre', 'es-ES', NULL, {at}, {at}),
         ('UMBER', 'Sombra', 'es-ES', NULL, {at}, {at})"
    );
    dbconn().execute_unprepared(&sql).await.unwrap();
    let colors = "/admin/tests/colors";
    let teal = format!("{colors}/{}/edit", id_of(client, colors, "TEAL").await);
    let ochre = format!("{colors}/{}/edit", id_of(client, colors, "OCHRE").await);

    // Readers see the name in their language or, without it, the one it has.
    let list = client.get(&format!("{colors}?q=TEAL"), "viewer").await;
    assert!(list.body.contains(">Teal<"), "{}", list.body);
    let list = client
        .get(&format!("{colors}?q=TEAL&lang=es-ES"), "viewer")
        .await;
    assert!(list.body.contains(">Verde azulado<"), "{}", list.body);
    let list = client.get(&format!("{colors}?q=OCHRE"), "viewer").await;
    assert!(list.body.contains(">Ocre<"), "{}", list.body);

    // The form shows TEAL as if it had been created in English, and saving it untouched changes
    // nothing, not even where each text is kept.
    let form = client.get(&teal, "manager").await;
    let fields = painted_fields(&form.body);
    assert!(
        fields.contains(&("name".into(), "Teal".into())),
        "{fields:?}"
    );
    assert!(fields.contains(&("i18n-es-es".into(), "Verde azulado".into())));
    assert!(required(&form.body, "name") && !required(&form.body, "i18n-es-es"));
    a_form_sent_as_painted_changes_nothing(client, colors, "TEAL").await;
    assert!(
        stored_name("TEAL")
            .await
            .starts_with("Verde azulado | es-ES | ")
    );

    // A real change moves the texts to the default language without recording it, and keeps the
    // language that the form does not show.
    let reply = post_painted(client, &teal, &[("display_order", "7")]).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(
        changes().last().unwrap(),
        "colors update TEAL display_order"
    );
    assert_eq!(
        stored_name("TEAL").await,
        r#"Teal | en-US | {"es-ES":"Verde azulado","fr-FR":"Sarcelle"}"#
    );

    // OCHRE has no English name: the form leaves it empty and says which one is shown meanwhile,
    // and the Spanish one, in which it is kept, becomes required.
    let form = client.get(&ochre, "manager").await;
    let fields = painted_fields(&form.body);
    assert!(
        fields.contains(&("name".into(), String::new())),
        "{fields:?}"
    );
    assert!(fields.contains(&("i18n-es-es".into(), "Ocre".into())));
    assert!(!required(&form.body, "name") && required(&form.body, "i18n-es-es"));
    assert!(
        form.body
            .contains("It has no name in the default language yet; meanwhile &quot;Ocre&quot;"),
        "{}",
        form.body
    );
    a_form_sent_as_painted_changes_nothing(client, colors, "OCHRE").await;
    let reply = post_painted(client, &ochre, &[("i18n-es-es", "")]).await;
    assert!(
        reply.body.contains("Spanish (Spain) is required."),
        "{}",
        reply.body
    );

    // Without an English name, it is still kept in Spanish.
    let reply = post_painted(client, &ochre, &[("display_order", "8")]).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(
        changes().last().unwrap(),
        "colors update OCHRE display_order"
    );
    assert_eq!(stored_name("OCHRE").await, "Ocre | es-ES | -");

    // The CSV has the shape of the form, and importing it again changes nothing.
    let export = client
        .get(&format!("{colors}/export.csv?q=OCHRE"), "viewer")
        .await;
    let line = export.body.lines().nth(1).unwrap_or_default().to_owned();
    assert!(
        line.starts_with("OCHRE,,8,") && line.ends_with(",Ocre"),
        "{line}"
    );
    let csv = "code,name,name_i18n:es-ES\nOCHRE,,Ocre\nTEAL,Teal,Verde azulado";
    let preview = client.upload(&format!("{colors}/import"), csv).await;
    assert!(
        preview.body.contains("0 to create, 0 to change"),
        "{}",
        preview.body
    );

    // The Spanish name is required only while there is no English one.
    let csv = "code,name,name_i18n:es-ES\nUMBER,Umber,";
    let preview = client.upload(&format!("{colors}/import"), csv).await;
    assert!(
        preview.body.contains("0 to create, 1 to change"),
        "{}",
        preview.body
    );
    let reply = client
        .confirm(&format!("{colors}/import/confirm"), csv)
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(stored_name("UMBER").await, "Umber | en-US | -");

    // Once it has an English name, it is kept in English, and the history says only what changed.
    let reply = post_painted(client, &ochre, &[("name", "Ochre")]).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(changes().last().unwrap(), "colors update OCHRE name:en-US");
    assert_eq!(
        stored_name("OCHRE").await,
        r#"Ochre | en-US | {"es-ES":"Ocre"}"#
    );
    let history = format!("{colors}/{}/history", id_of(client, colors, "OCHRE").await);
    let reply = client.get(&history, "viewer").await;
    assert!(reply.body.contains("Name: - -&gt; Ochre"), "{}", reply.body);

    // The other languages are named in the history.
    let red = format!("{colors}/{}/history", id_of(client, colors, "RED").await);
    let reply = client.get(&red, "viewer").await;
    assert!(
        reply
            .body
            .contains("Translation: Spanish (Spain): - -&gt; Rojo"),
        "{}",
        reply.body
    );
    let reply = client.get(&format!("{red}?lang=es-ES"), "viewer").await;
    assert!(
        reply
            .body
            .contains("Traducción: Español (España): - -&gt; Rojo"),
        "{}",
        reply.body
    );

    // A translation that is not valid comes back as written.
    let long = "x".repeat(256);
    let reply = post_painted(client, &teal, &[("i18n-es-es", &long)]).await;
    assert!(
        reply
            .body
            .contains("Spanish (Spain) can have at most 255 characters."),
        "{}",
        reply.body
    );
    assert!(painted_fields(&reply.body).contains(&("i18n-es-es".into(), long)));
}

// Sizes kept in Spanish, as in `a_name_in_another_language_is_kept`, in a catalog without code: the
// CSV finds them by their English name, and the units refer to them by it or, without it, by the
// one they have.
async fn a_record_without_code_is_found_by_its_name(client: &Client) {
    let warm = id_of(client, "/admin/tests/families", "WARM").await;
    let at = "'2026-01-01 00:00:00'";
    let tiny = r#"'{"en-US": "Tiny"}'"#;
    let sql = format!(
        "INSERT INTO sizes (name, name_lang, name_i18n, family_id, created_at, updated_at) VALUES
         ('Diminuto', 'es-ES', {tiny}, {warm}, {at}, {at}),
         ('Mediano', 'es-ES', NULL, {warm}, {at}, {at})"
    );
    dbconn().execute_unprepared(&sql).await.unwrap();
    let sizes = "/admin/tests/sizes";

    // The CSV names each size as the form does, and importing it again changes nothing.
    let export = client.get(&format!("{sizes}/export.csv"), "manager").await;
    let line = export.body.lines().find(|l| l.starts_with("Tiny,"));
    assert!(
        line.is_some_and(|l| l.starts_with("Tiny,0,true,WARM,") && l.ends_with(",Diminuto")),
        "{}",
        export.body
    );
    let preview = client
        .upload(&format!("{sizes}/import"), "name,family_id\nTiny,WARM\n")
        .await;
    assert!(
        preview.body.contains("0 to create, 0 to change"),
        "{}",
        preview.body
    );

    // A size without an English name cannot be found by it: an empty name is a new size.
    let preview = client
        .upload(
            &format!("{sizes}/import"),
            "name,family_id,inches\n,WARM,3\n",
        )
        .await;
    assert!(
        preview.body.contains("Name is required."),
        "{}",
        preview.body
    );

    // The units refer to the sizes by the same name, or by the stored one meanwhile.
    let csv = "code,name,size_id\nK1,Kept,Tiny\nK2,Kept,Mediano\n";
    let preview = client.upload("/admin/tests/units/import", csv).await;
    assert!(
        preview.body.contains("0 to create, 2 to change"),
        "{}",
        preview.body
    );
}

// Starting the application again moves to the default language the names of the records kept in
// another one, as `a_name_in_another_language_is_kept` writes them, without recording a change:
// the list then finds them by their English name. The one without it stays as it was. The version
// changes, so that a form painted before, perhaps with the previous language, is refused.
async fn names_move_to_the_default_language_on_start(client: &Client) {
    let at = "'2026-01-01 00:00:00'";
    let sage = r#"'{"en-US": "Sage"}'"#;
    let sql = format!(
        "INSERT INTO colors (code, name, name_lang, name_i18n, created_at, updated_at) VALUES
         ('SLV', 'Salvia', 'es-ES', {sage}, {at}, {at}),
         ('MLV', 'Malva', 'es-ES', NULL, {at}, {at})"
    );
    dbconn().execute_unprepared(&sql).await.unwrap();
    let colors = "/admin/tests/colors";
    let edit = format!("{colors}/{}/edit", id_of(client, colors, "SLV").await);
    let painted = painted_fields(&client.get(&edit, "manager").await.body);
    let list = client.get(&format!("{colors}?q=sage"), "viewer").await;
    assert!(!list.body.contains(">Sage<"), "{}", list.body);

    // "Minúsculo" has the same English name as "Diminuto", kept in Spanish in the same family by
    // `a_record_without_code_is_found_by_its_name`: the newer one cannot move without repeating
    // the family and the name, so it stays, without undoing the others ("Enorme").
    let warm = id_of(client, "/admin/tests/families", "WARM").await;
    let tiny = r#"'{"en-US": "Tiny"}'"#;
    let huge = r#"'{"en-US": "Huge"}'"#;
    let sql = format!(
        "INSERT INTO sizes (name, name_lang, name_i18n, family_id, created_at, updated_at) VALUES
         ('Minúsculo', 'es-ES', {tiny}, {warm}, {at}, {at}),
         ('Enorme', 'es-ES', {huge}, {warm}, {at}, {at})"
    );
    dbconn().execute_unprepared(&sql).await.unwrap();
    let size = |name: &str| format!("SELECT id FROM sizes WHERE name = '{name}'");
    let sizes = [
        scalar(&size("Diminuto")).await,
        scalar(&size("Minúsculo")).await,
        scalar(&size("Enorme")).await,
    ];

    let recorded = changes().len();
    Application::prepare(&TestApp).await;
    assert_eq!(
        stored_name("SLV").await,
        r#"Sage | en-US | {"es-ES":"Salvia"}"#
    );
    assert_eq!(stored_name("MLV").await, "Malva | es-ES | -");
    assert_eq!(changes().len(), recorded);
    let version = "SELECT row_version || ' | ' || updated_at FROM colors WHERE code = 'SLV'";
    assert_eq!(text(version).await, "2 | 2026-01-01 00:00:00");
    let list = client.get(&format!("{colors}?q=sage"), "viewer").await;
    assert!(list.body.contains(">Sage<"), "{}", list.body);
    let mut stored = Vec::new();
    for id in sizes {
        stored.push(
            text(&format!(
                "SELECT name || ' | ' || name_lang FROM sizes WHERE id = {id}"
            ))
            .await,
        );
    }
    assert_eq!(
        stored,
        ["Tiny | en-US", "Minúsculo | es-ES", "Huge | en-US"]
    );

    let painted: Vec<(&str, &str)> = painted
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let reply = client.post(&edit, &painted, "manager").await;
    assert!(
        reply.body.contains("Someone else has changed this record"),
        "{}",
        reply.body
    );

    // The form of the size left in Spanish tells why, until its English name changes.
    let edit = format!("/admin/tests/sizes/{}/edit", sizes[1]);
    let painted = painted_fields(&client.get(&edit, "manager").await.body);
    let painted: Vec<(&str, &str)> = painted
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let reply = client.post(&edit, &painted, "manager").await;
    assert!(
        reply
            .body
            .contains("Another record already has the same combination of Family and Name."),
        "{}",
        reply.body
    );
}

// A form painted while the default language was another one (simulated in Spanish, as above) has
// its name in that language and a box for the English translation. It is refused, instead of
// storing the Spanish name as the English one and dropping the English box. MLV did not move on
// start, as it has no English name, so its version does not tell.
async fn a_form_painted_with_another_default_language_is_refused(client: &Client) {
    let refused = "The default language has changed since you opened the form";
    let colors = "/admin/tests/colors";
    let edit = format!("{colors}/{}/edit", id_of(client, colors, "MLV").await);
    let painted = painted_fields(&client.get(&edit, "manager").await.body);
    assert!(
        painted.contains(&("name_lang".to_owned(), "en-US".to_owned())),
        "{painted:?}"
    );
    let spanish = [
        ("name_lang", "es-ES"),
        ("name", "Malva"),
        ("i18n-en-us", "Mauve"),
        ("i18n-es-es", ""),
    ];
    let reply = post_painted(client, &edit, &spanish).await;
    assert!(reply.body.contains(refused), "{}", reply.body);
    assert_eq!(stored_name("MLV").await, "Malva | es-ES | -");

    // A new record has no version at all.
    let painted = client.get(&format!("{colors}/new"), "manager").await.body;
    assert!(
        painted.contains(r#"<input type="hidden" name="name_lang" value="en-US">"#),
        "{painted}"
    );
    let new = [
        ("name_lang", "es-ES"),
        ("code", "MVC"),
        ("name", "Malva clara"),
        ("i18n-en-us", "Light mauve"),
    ];
    let reply = client.post(&format!("{colors}/new"), &new, "manager").await;
    assert!(reply.body.contains(refused), "{}", reply.body);
    let created = "SELECT COUNT(*) FROM colors WHERE code = 'MVC'";
    assert_eq!(scalar(created).await, 0);
}

// The names of the fields of `body` that take the focus when the page opens.
fn focused(body: &str) -> Vec<String> {
    body.split('<')
        .filter_map(|element| element.split('>').next())
        .filter(|tag| tag.split_whitespace().any(|attr| attr == "autofocus"))
        .map(|tag| {
            tag.split_once(r#" name=""#)
                .and_then(|(_, rest)| rest.split('"').next())
                .unwrap_or_default()
                .to_owned()
        })
        .collect()
}

// The form of a new record opens with the focus on its first field: the code or, if the catalog has
// no code, the name. Not when editing, where usually only one field changes, nor when it comes back
// with an error, whose messages are read first.
async fn only_a_new_record_opens_with_the_focus_on_its_first_field(client: &Client) {
    let families = "/admin/tests/families";
    let new = client.get(&format!("{families}/new"), "manager").await;
    assert_eq!(focused(&new.body), ["code"], "{}", new.body);
    let sizes = client.get("/admin/tests/sizes/new", "manager").await;
    assert_eq!(focused(&sizes.body), ["name"], "{}", sizes.body);

    let fields = [("code", "FOCUS"), ("name", "Focus")];
    let reply = client
        .post(&format!("{families}/new"), &fields, "manager")
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    let edit = format!("{families}/{}/edit", id_of(client, families, "FOCUS").await);
    let reply = client.get(&edit, "manager").await;
    assert!(reply.body.contains(r#"name="name""#), "{}", reply.body);
    assert!(focused(&reply.body).is_empty(), "{}", reply.body);
    let reply = client.get(&edit, "viewer").await;
    assert!(focused(&reply.body).is_empty(), "{}", reply.body);

    let reply = client
        .post(&format!("{families}/new"), &fields, "manager")
        .await;
    assert!(
        reply
            .body
            .contains("Another record already has the same Code."),
        "{}",
        reply.body
    );
    assert!(focused(&reply.body).is_empty(), "{}", reply.body);
}

// The records of a reference are offered by display order and then by the name shown, without
// telling upper from lower case or accents, in the form and in the filter of the list: with the
// bytes of the names, "Abeto" and "Bison" would come before "aardvark" and "Ábaco".
async fn references_are_offered_in_alphabetical_order(client: &Client) {
    let families = [
        ("ORD1", "Bison"),
        ("ORD2", "aardvark"),
        ("ORD3", "Abeto"),
        ("ORD4", "Ábaco"),
    ];
    for (code, name) in families {
        let reply = client
            .post(
                "/admin/tests/families/new",
                &[("code", code), ("name", name)],
                "manager",
            )
            .await;
        assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    }
    let order = |body: &str| {
        let mut found: Vec<(usize, &str)> = families
            .iter()
            .map(|(code, name)| {
                let label = format!("{code} - {name}");
                let at = body
                    .find(&label)
                    .unwrap_or_else(|| panic!("no {label} in {body}"));
                (at, *name)
            })
            .collect();
        found.sort();
        found.into_iter().map(|(_, name)| name).collect::<Vec<_>>()
    };
    let expected = ["aardvark", "Ábaco", "Abeto", "Bison"];
    let form = client.get("/admin/tests/colors/new", "manager").await;
    assert_eq!(order(&form.body), expected);
    let list = client.get("/admin/tests/sizes", "manager").await;
    assert_eq!(order(&list.body), expected);
}

// A text field with suggestions offers the values its column already has, once each and with the
// form most records have, and keeps a new one typed without choosing any.
async fn a_text_with_suggestions_offers_the_values_of_its_column(client: &Client) {
    let create = |fields: &'static [(&'static str, &'static str)]| async move {
        let reply = client
            .post("/admin/tests/shapes/new", fields, "manager")
            .await;
        assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    };
    // A chosen value arrives with the name of the column; a typed one, with `_text` after it.
    create(&[
        ("name", "Square"),
        ("edge", "Straight"),
        ("edge_text", "Straight"),
    ])
    .await;
    create(&[("name", "Circle"), ("edge", ""), ("edge_text", "curved")]).await;
    create(&[
        ("name", "Oval"),
        ("edge", "Curved"),
        ("edge_text", "Curved"),
    ])
    .await;
    create(&[("name", "Ellipse"), ("edge_text", "Curved")]).await;
    create(&[("name", "Dot"), ("edge", ""), ("edge_text", "")]).await;
    let edge = |name: &str| {
        let sql = format!("SELECT COALESCE(edge, 'NULL') FROM shapes WHERE name = '{name}'");
        async move { text(&sql).await }
    };
    assert_eq!(edge("Circle").await, "curved");
    assert_eq!(edge("Ellipse").await, "Curved");
    assert_eq!(edge("Dot").await, "NULL");

    // "Curved" twice and "curved" once: only the first form is offered, in alphabetical order.
    let form = client.get("/admin/tests/shapes/new", "manager").await;
    assert!(
        form.body.contains("form-field-autocomplete"),
        "{}",
        form.body
    );
    assert!(form.body.contains(r#"data-match="word-prefix""#));
    assert!(form.body.contains("data-free-text"));
    assert!(form.body.contains("data-open-on-focus"));
    let marker = r#"<option value=""#;
    let offered = |body: &str| -> Vec<String> {
        body.match_indices(marker)
            .filter_map(|(at, _)| body[at + marker.len()..].split('"').next())
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(offered(&form.body), ["Curved", "Straight"]);

    // The record keeps its own form, shown in the field, and sending it unchanged keeps it.
    let id = id_of(client, "/admin/tests/shapes", "Circle").await;
    let edit = format!("/admin/tests/shapes/{id}/edit");
    let form = client.get(&edit, "manager").await;
    assert!(
        form.body.contains(r#"name="edge_text" value="curved""#),
        "{}",
        form.body
    );
    let reply = post_painted(client, &edit, &[]).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(edge("Circle").await, "curved");

    // The list shows the column as text.
    let list = client.get("/admin/tests/shapes?q=Square", "manager").await;
    assert!(list.body.contains("<td>Straight</td>"), "{}", list.body);

    // Who can only read the record gets its value, but not the values of the other records.
    let view = client.get(&edit, "viewer").await;
    assert_eq!(view.status, Status::OK);
    assert!(
        view.body.contains(r#"name="edge_text" value="curved""#),
        "{}",
        view.body
    );
    assert!(offered(&view.body).is_empty(), "{}", view.body);

    // What is typed is checked as any other text, whichever of the two names brings it.
    let rejected: [&[(&str, &str)]; 3] = [
        &[("name", "Long"), ("edge_text", "12345678901234567")],
        &[
            ("name", "Long"),
            ("edge", "12345678901234567"),
            ("edge_text", "x"),
        ],
        &[("name", "Long"), ("edge_text", "a\u{7}b")],
    ];
    for fields in rejected {
        let reply = client
            .post("/admin/tests/shapes/new", fields, "manager")
            .await;
        assert_eq!(reply.status, Status::OK, "{fields:?}");
    }
    let long = scalar("SELECT COUNT(*) FROM shapes WHERE name = 'Long'").await;
    assert_eq!(long, 0);

    // Values that differ in a sign are not the same one, and all of them are painted escaped.
    create(&[("name", "Ground"), ("edge_text", "1")]).await;
    create(&[("name", "Basement"), ("edge_text", "-1")]).await;
    create(&[("name", "Tag"), ("edge_text", r#"<b>"x"</b>"#)]).await;
    let form = client.get("/admin/tests/shapes/new", "manager").await;
    assert_eq!(
        offered(&form.body),
        [
            "-1",
            "1",
            "&lt;b&gt;&quot;x&quot;&lt;/b&gt;",
            "Curved",
            "Straight"
        ]
    );
    assert!(!form.body.contains(r#"<b>"x"</b>"#), "{}", form.body);

    // The only record with a value can change how it is written, and the new form is offered.
    let id = id_of(client, "/admin/tests/shapes", "Square").await;
    let edit = format!("/admin/tests/shapes/{id}/edit");
    let changed = [("edge", ""), ("edge_text", "STRAIGHT")];
    let reply = post_painted(client, &edit, &changed).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(edge("Square").await, "STRAIGHT");
    let form = client.get("/admin/tests/shapes/new", "manager").await;
    assert_eq!(
        offered(&form.body).last().map(String::as_str),
        Some("STRAIGHT")
    );
}

// With the shapes of the previous scenario, one of them without edge, and one more: three share the
// edge, each one placed by its display order or by its name, not by the order in which they were
// created.
async fn the_list_is_sorted_by_the_fields_that_ask_for_it(client: &Client) {
    // The export follows the order of the list, without its pages.
    let names = |query: &'static str| async move {
        let url = format!("/admin/tests/shapes/export.csv?{query}");
        let csv = client.get(&url, "viewer").await;
        assert_eq!(csv.status, Status::OK, "{}", csv.body);
        csv.body
            .lines()
            .skip(1)
            .map(|line| line.split(',').next().unwrap_or_default().to_owned())
            .collect::<Vec<_>>()
    };
    let id = id_of(client, "/admin/tests/shapes", "Oval").await;
    let edit = format!("/admin/tests/shapes/{id}/edit");
    let reply = post_painted(client, &edit, &[("display_order", "-1")]).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    let fields = [("name", "Crescent"), ("edge_text", "Curved")];
    let reply = client
        .post("/admin/tests/shapes/new", &fields, "manager")
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);

    // The same edge, by display order and name in both directions; without edge, always the last
    // one.
    assert_eq!(
        names("sort=edge").await,
        [
            "Basement", "Ground", "Tag", "Oval", "Crescent", "Ellipse", "Square", "Circle", "Dot"
        ]
    );
    assert_eq!(
        names("sort=edge&dir=desc").await,
        [
            "Circle", "Square", "Oval", "Crescent", "Ellipse", "Tag", "Ground", "Basement", "Dot"
        ]
    );
    // What is not an order of the catalog (it has no code) leaves the default one.
    let default = names("").await;
    assert_eq!(default[..2], ["Oval", "Basement"]);
    assert_eq!(default.last().map(String::as_str), Some("Tag"));
    for query in ["sort=code", "sort=notes", "sort=edge%3B--"] {
        assert_eq!(names(query).await, default, "{query}");
    }

    // The heading of the column sorts the list, and the pages keep the order.
    let list = client.get("/admin/tests/shapes", "viewer").await;
    assert!(list.body.contains("sort=edge"), "{}", list.body);
    assert!(list.body.contains("sort=name"), "{}", list.body);
    let last = client
        .get("/admin/tests/shapes?sort=edge&dir=desc&page=3", "viewer")
        .await;
    assert!(last.body.contains("Basement") && last.body.contains("Dot"));
    assert!(!last.body.contains("Circle"), "{}", last.body);
    // A field that does not ask for it (`hex`), or that is not in the list (`shade`), has no link,
    // and its name does not sort.
    let colors = client.get("/admin/tests/colors", "viewer").await;
    assert!(colors.body.contains("sort=code"), "{}", colors.body);
    let plain = client.get("/admin/tests/colors/export.csv", "viewer").await;
    for field in ["hex", "shade"] {
        assert!(!colors.body.contains(&format!("sort={field}")), "{field}");
        let url = format!("/admin/tests/colors/export.csv?sort={field}");
        assert_eq!(client.get(&url, "viewer").await.body, plain.body, "{field}");
    }
}

// The list remembers its state, so the link of the heading has to say that it asks for the default
// order: without parameters, it would bring back the one it leaves.
async fn the_order_heading_returns_to_the_default_order(client: &Client) {
    let list = "/admin/tests/shapes";
    let get = async |uri: &str, cookie: &str| {
        let request = web::test::TestRequest::get()
            .uri(uri)
            .header("x-role", "viewer")
            .header("cookie", cookie);
        client.send(request).await
    };
    let cookie = |reply: &Reply| {
        let header = reply.headers.get("set-cookie").unwrap().to_str().unwrap();
        header.split(';').next().unwrap().to_owned()
    };
    let link = |body: &str, heading: &str| -> Option<String> {
        let end = body.find(&format!("{heading}</a></th>"))?;
        let start = body[..end].rfind("href=\"")? + "href=\"".len();
        let href = body[start..].split('"').next()?;
        Some(href.replace("&amp;", "&"))
    };

    let sorted = get(&format!("{list}?sort=edge&dir=desc"), "").await;
    let remembered = cookie(&sorted);
    let back = get(list, &remembered).await;
    assert!(back.location().ends_with("sort=edge&dir=desc"));
    let order = link(&sorted.body, "Order").expect("link to the default order");
    let default = get(&order, &remembered).await;
    assert_eq!(
        default.status,
        Status::OK,
        "{order}: {}",
        default.location()
    );
    let (first, second) = (default.body.find("Oval"), default.body.find("Basement"));
    assert!(first.is_some() && first < second, "{}", default.body);

    // Once the list has that order, the heading says so but is not a link: it cannot be reversed.
    let heading = r#"aria-sort="ascending"><span class="table-sort table-sort-asc">Order</span>"#;
    assert!(default.body.contains(heading), "{}", default.body);
    assert_eq!(link(&default.body, "Order"), None);
    assert!(link(&default.body, "Edge").is_some());
    let reversed = get(&format!("{list}?sort=display_order&dir=desc"), "").await;
    assert!(!reversed.body.contains("dir=desc"), "{}", reversed.body);
    let first = reversed.body.find("Oval");
    assert!(first.is_some() && first < reversed.body.find("Basement"));
}

// With the shapes of the previous scenarios: "Oval" has a display order, which puts it before the
// others in the catalog that has it.
async fn without_display_order_the_records_go_by_name(client: &Client) {
    let export = |query: &'static str| async move {
        let url = format!("/admin/tests/outlines/export.csv?{query}");
        client.get(&url, "viewer").await.body
    };
    let names = |csv: &str| -> Vec<String> {
        csv.lines()
            .skip(1)
            .map(|line| line.split(',').next().unwrap_or_default().to_owned())
            .collect()
    };
    let csv = export("").await;
    assert!(
        csv.trim_start_matches('\u{FEFF}')
            .starts_with("name,is_active,edge"),
        "{csv}"
    );
    // Each value goes under its column.
    assert!(csv.contains("\nOval,true,Curved"), "{csv}");
    let by_name = [
        "Basement", "Circle", "Crescent", "Dot", "Ellipse", "Ground", "Oval", "Square", "Tag",
    ];
    assert_eq!(names(&csv), by_name);
    assert_eq!(names(&export("sort=display_order").await), by_name);
    let mut reversed = names(&export("dir=desc").await);
    reversed.reverse();
    assert_eq!(reversed, by_name);
    // The display order does not decide between those with the same edge either.
    assert_eq!(
        names(&export("sort=edge").await)[3..6],
        ["Crescent", "Ellipse", "Oval"]
    );

    // The list says that it goes by name, and nothing asks for the order.
    let list = client.get("/admin/tests/outlines", "viewer").await;
    assert_eq!(list.body.matches("ascending").count(), 1, "{}", list.body);
    assert!(!list.body.contains("Order") && !list.body.contains("display_order"));
    let form = client.get("/admin/tests/outlines/new", "manager").await;
    assert!(
        !form.body.contains(r#"name="display_order""#),
        "{}",
        form.body
    );
    // Other catalogs offer them by name too.
    let form = client.get("/admin/tests/plates/new", "manager").await;
    let found: Vec<usize> = by_name
        .iter()
        .map(|name| form.body.find(&format!(">{name}</option>")).unwrap())
        .collect();
    assert!(found.is_sorted(), "{found:?}");

    // A new record has no order to speak of, and the one of an old record is kept, even if the form
    // sends another one.
    let fields = [("name", "Wave"), ("edge", "Curved"), ("display_order", "9")];
    let reply = client
        .post("/admin/tests/outlines/new", &fields, "manager")
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(changes().last().unwrap(), "shapes create Wave name,edge");
    let display_order = |name: &str| {
        let sql = format!("SELECT display_order FROM shapes WHERE name = '{name}'");
        async move { scalar(&sql).await }
    };
    assert_eq!(display_order("Wave").await, 0);
    let id = id_of(client, "/admin/tests/outlines", "Oval").await;
    let edit = format!("/admin/tests/outlines/{id}/edit");
    let reply = post_painted(client, &edit, &[("edge", "Round"), ("display_order", "9")]).await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(changes().last().unwrap(), "shapes update Oval edge");
    assert_eq!(display_order("Oval").await, -1);

    // Nor does a CSV change it: its column is not one of the catalog.
    let csv = "name,edge\nOval,Curved\n";
    let preview = client.upload("/admin/tests/outlines/import", csv).await;
    assert!(preview.body.contains("1 to change"), "{}", preview.body);
    let reply = client
        .confirm("/admin/tests/outlines/import/confirm", csv)
        .await;
    assert_eq!(reply.status, Status::SEE_OTHER, "{}", reply.body);
    assert_eq!(display_order("Oval").await, -1);
    let csv = "name,display_order\nOval,9\n";
    let preview = client.upload("/admin/tests/outlines/import", csv).await;
    assert!(!preview.body.contains("1 to change"), "{}", preview.body);
    assert!(preview.body.contains("display_order"), "{}", preview.body);
}
