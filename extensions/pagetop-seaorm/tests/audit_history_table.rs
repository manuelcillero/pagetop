// What a secret delivers instead of its value, the names of the actions, and how `HistoryTable`
// shows the entries of a history: the user, the action, each column with its values, the notes, the
// labels and values that the owner of the record gives instead of the plain ones, and what users
// wrote escaped.

use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use serde_json::json;

struct TestApp;

impl Extension for TestApp {}

#[pagetop::test]
async fn secrets_say_only_whether_they_exist() {
    let changed = audit::FieldChange::redacted("password", true, true);
    assert_eq!(changed.before(), "[redacted]");
    assert_eq!(changed.after(), "[redacted]");

    let set = audit::FieldChange::redacted("password", false, true);
    assert!(set.before().is_null());
    assert_eq!(set.after(), "[redacted]");

    let removed = audit::FieldChange::redacted("password", true, false);
    assert_eq!(removed.before(), "[redacted]");
    assert!(removed.after().is_null());
}

fn entry() -> audit::HistoryEntry {
    audit::HistoryEntry::new(Utc::now(), audit::AuditAction::Update)
        .with_user("Ann".to_owned())
        .with_fields(vec![
            audit::FieldChange::new("name", "North bed", "River bed"),
            audit::FieldChange::redacted("password", true, true),
            audit::FieldChange::new("roles", json!(null), json!(["editor", "viewer"])),
            audit::FieldChange::new("is_active", true, false),
            audit::FieldChange::new("status", "active", "blocked"),
            audit::FieldChange::new("weight", 1, 2),
            audit::FieldChange::new("identities", json!(null), json!({"ldap": "ann", "uid": 7})),
        ])
        .with_note(Lc::n("Signed by Ann"))
        .with_note(Lc::none())
        .with_note(Lc::n("Moved by the river"))
}

// Each action has its name in every language of the extension.
#[pagetop::test]
async fn every_action_has_a_label() {
    Application::prepare(&TestApp).await;
    let labels = [
        ("create", "Created", "Alta"),
        ("update", "Modified", "Modificación"),
        ("deactivate", "Deactivated", "Desactivación"),
        ("reactivate", "Reactivated", "Reactivación"),
        ("delete", "Deleted", "Borrado"),
        ("import", "Imported", "Importación"),
    ];
    let (en, es) = (Locale::resolve("en-US"), Locale::resolve("es-ES"));
    for (action, english, spanish) in labels {
        let label = audit::AuditAction::parse(action).unwrap().label();
        assert_eq!(label.lookup(&en).as_deref(), Some(english));
        assert_eq!(label.lookup(&es).as_deref(), Some(spanish));
    }
}

#[pagetop::test]
async fn the_history_shows_each_entry_with_plain_values() {
    Application::prepare(&TestApp).await;
    let by_the_system = audit::HistoryEntry::new(Utc::now(), audit::AuditAction::Create);
    let mut table = audit::HistoryTable::new().with_entries(vec![entry(), by_the_system]);

    let html = table.render(&mut Context::default()).await.into_string();

    assert!(html.contains("audit-history"), "{html}");
    assert!(html.contains("<td>Ann</td>"), "{html}");
    assert!(html.contains("<td>Modified</td>"), "{html}");
    // Without columns or notes, there is no empty list either.
    assert!(
        html.contains("<td>-</td><td>Created</td><td></td>"),
        "{html}"
    );
    assert!(
        html.contains("<li>name: North bed -&gt; River bed</li>"),
        "{html}"
    );
    assert!(
        html.contains("<li>password: (hidden) -&gt; (hidden)</li>"),
        "{html}"
    );
    assert!(
        html.contains("<li>roles: - -&gt; editor, viewer</li>"),
        "{html}"
    );
    assert!(html.contains("<li>is_active: Yes -&gt; No</li>"), "{html}");
    assert!(html.contains("<li>weight: 1 -&gt; 2</li>"), "{html}");
    assert!(
        html.contains("<li>identities: - -&gt; ldap: ann; uid: 7</li>"),
        "{html}"
    );
    // Each note in its own line, in order; without a text there is no note.
    let notes = "<p class=\"audit-history-note\">Signed by Ann</p>\
                 <p class=\"audit-history-note\">Moved by the river</p></td>";
    assert!(html.contains(notes), "{html}");
    assert_eq!(html.matches("audit-history-note").count(), 2, "{html}");
}

// The source writes the notes as localized texts, shown in the language of whoever reads them.
#[pagetop::test]
async fn notes_are_shown_in_the_language_of_the_page() {
    Application::prepare(&TestApp).await;
    let entry = audit::HistoryEntry::new(Utc::now(), audit::AuditAction::Update)
        .with_note(audit::AuditAction::Import.label());
    for (language, note) in [("en-US", "Imported"), ("es-ES", "Importación")] {
        let mut cx = Context::default().with_langid(&Locale::resolve(language));
        let mut table = audit::HistoryTable::new().with_entries(vec![entry.clone()]);
        let html = table.render(&mut cx).await.into_string();
        let note = format!("<p class=\"audit-history-note\">{note}</p>");
        assert!(html.contains(&note), "{note}: {html}");
    }
}

// What users wrote (values, names, notes) is shown as text, never as markup.
#[pagetop::test]
async fn the_history_escapes_what_users_wrote() {
    Application::prepare(&TestApp).await;
    let entry = audit::HistoryEntry::new(Utc::now(), audit::AuditAction::Update)
        .with_user("<b>Ann</b>".to_owned())
        .with_fields(vec![
            audit::FieldChange::new("<i>name</i>", "<em>old</em>", "<script>x()</script>"),
            audit::FieldChange::new("tags", json!(null), json!(["<u>a</u>"])),
        ])
        .with_note(Lc::n("<s>why</s>"));
    let mut table = audit::HistoryTable::new().with_entries(vec![entry]);

    let html = table.render(&mut Context::default()).await.into_string();

    for tag in ["<b>", "<i>", "<em>", "<script>", "<u>", "<s>"] {
        assert!(!html.contains(tag), "{tag} in {html}");
    }
    assert!(html.contains("&lt;b&gt;Ann&lt;/b&gt;"), "{html}");
    assert!(html.contains("&lt;script&gt;x()&lt;/script&gt;"), "{html}");
    assert!(html.contains("&lt;u&gt;a&lt;/u&gt;"), "{html}");
    assert!(html.contains("&lt;s&gt;why&lt;/s&gt;"), "{html}");
}

#[pagetop::test]
async fn the_owner_names_its_columns_and_shows_its_values() {
    Application::prepare(&TestApp).await;
    let mut table = audit::HistoryTable::new()
        .with_entries(vec![entry()])
        .with_column_label(|column| match column {
            "name" => Lc::n("Name"),
            _ => Lc::n(column.to_owned()),
        })
        .with_value(|column, value, _cx| match (column, value.as_str()) {
            ("status", Some("blocked")) => Some(Lc::n("Locked out")),
            _ => None,
        });

    let html = table.render(&mut Context::default()).await.into_string();

    assert!(
        html.contains("<li>Name: North bed -&gt; River bed</li>"),
        "{html}"
    );
    assert!(
        html.contains("<li>status: active -&gt; Locked out</li>"),
        "{html}"
    );
}

#[pagetop::test]
async fn an_empty_history_says_so() {
    Application::prepare(&TestApp).await;
    let mut table = audit::HistoryTable::new();

    let html = table.render(&mut Context::default()).await.into_string();

    assert!(html.contains("There are no recorded changes."), "{html}");
}
