use pagetop::prelude::*;

use serde_json::Value as Json;

use std::fmt;
use std::sync::Arc;

use super::{HistoryEntry, REDACTED};
use crate::LOCALES_SEAORM;

type FnColumnLabel = Arc<dyn Fn(&str) -> Lc + Send + Sync>;
type FnValue = Arc<dyn Fn(&str, &Json, &Context) -> Option<Lc> + Send + Sync>;

/// Tabla con el historial de un registro: cuándo, quién, qué le pasó y qué columnas cambiaron, con
/// sus valores anterior y nuevo.
///
/// Pinta las entradas que da la fuente del historial ([`HistorySource::history()`]) en el orden en
/// que llegan. Por defecto, cada columna se muestra con su nombre, y cada valor como texto: `-` si
/// no lo hay, «Sí» o «No», los elementos de una lista separados por comas, las claves de un objeto
/// con sus valores y un secreto como oculto (ver [`FieldChange::redacted()`]). La extensión dueña
/// del registro puede nombrar sus columnas con [`with_column_label()`](Self::with_column_label) y
/// mostrar sus valores a su manera con [`with_value()`](Self::with_value).
///
/// Los valores, los nombres de quien hizo cada cambio y los comentarios se escapan: lo que escribió
/// un usuario nunca se pinta como marcado.
///
/// [`HistorySource::history()`]: super::HistorySource::history
/// [`FieldChange::redacted()`]: super::FieldChange::redacted
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
/// use pagetop_seaorm::db::*;
///
/// async fn plot_history(request: HttpRequest, id: i32) -> Result<Markup, ErrorPage> {
///     let Some(source) = audit::history_source() else {
///         return Err(ErrorPage::NotFound(request));
///     };
///     let Ok(entries) = source.history("plots", &id.to_string()).await else {
///         return Err(ErrorPage::InternalError(request));
///     };
///     let table = audit::HistoryTable::new()
///         .with_entries(entries)
///         .with_column_label(|column| match column {
///             "name" => Lc::n("Name"),
///             _ => Lc::n(column.to_owned()),
///         });
///     Page::admin(request).with_child(table).render().await
/// }
/// ```
#[derive(AutoDefault, Clone, Getters)]
pub struct HistoryTable {
    /// Devuelve las entradas del historial, en el orden en que se muestran.
    entries: Vec<HistoryEntry>,
    #[getters(skip)]
    column_label: Option<FnColumnLabel>,
    #[getters(skip)]
    value: Option<FnValue>,
}

impl fmt::Debug for HistoryTable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HistoryTable")
            .field("entries", &self.entries)
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl Component for HistoryTable {
    fn new() -> Self {
        Self::default()
    }

    async fn prepare(&self, cx: &mut Context) -> Result<Markup, ComponentError> {
        let mut table = Table::new()
            .with_prop(PropsOp::add_classes("audit-history"))
            .with_column(t("history-when"))
            .with_column(t("history-who"))
            .with_column(t("history-action"))
            .with_column(t("history-changes"))
            .with_empty(t("history-empty"));
        for entry in self.entries() {
            let when = cx.format_datetime(entry.at(), DateFormat::Medium, TimeFormat::Short);
            let changes: Vec<(Lc, Lc, Lc)> = entry
                .fields()
                .iter()
                .map(|change| {
                    (
                        self.column_label_of(change.column()),
                        self.value_of(change.column(), change.before(), cx),
                        self.value_of(change.column(), change.after(), cx),
                    )
                })
                .collect();
            let comment = entry.comment().map(str::to_owned);
            let changes = Html::with(move |cx| {
                html! {
                    @if !changes.is_empty() {
                        ul class="audit-history-changes" {
                            @for (label, before, after) in &changes {
                                li {
                                    (label.using(cx)) ": " (before.using(cx)) " -> "
                                    (after.using(cx))
                                }
                            }
                        }
                    }
                    @if let Some(comment) = &comment {
                        p class="audit-history-comment" { (comment) }
                    }
                }
            });
            table = table.with_row(
                table::Row::new()
                    .with_cell(when)
                    .with_cell(entry.user().unwrap_or("-").to_owned())
                    .with_cell(entry.action().label())
                    .with_cell(table::Cell::new(changes)),
            );
        }
        Ok(table.render(cx).await)
    }
}

#[builder_impl]
impl HistoryTable {
    /// Establece las entradas del historial que se muestran, normalmente las que da la fuente del
    /// historial, de la más reciente a la más antigua.
    pub fn with_entries(mut self, entries: Vec<HistoryEntry>) -> Self {
        self.entries = entries;
        self
    }

    /// Establece el nombre visible de cada columna (por defecto, el nombre de la columna).
    pub fn with_column_label<F>(mut self, f: F) -> Self
    where
        F: Fn(&str) -> Lc + Send + Sync + 'static,
    {
        self.column_label = Some(Arc::new(f));
        self
    }

    /// Establece cómo se muestra el valor de una columna, con el contexto del renderizado (p. ej.
    /// para traducir una opción o dar formato a una fecha). Si devuelve `None`, el valor se
    /// muestra como por defecto.
    pub fn with_value<F>(mut self, f: F) -> Self
    where
        F: Fn(&str, &Json, &Context) -> Option<Lc> + Send + Sync + 'static,
    {
        self.value = Some(Arc::new(f));
        self
    }

    // Nombre visible de la columna `column`.
    fn column_label_of(&self, column: &str) -> Lc {
        match &self.column_label {
            Some(f) => f(column),
            None => Lc::n(column.to_owned()),
        }
    }

    // Valor visible de la columna `column`.
    fn value_of(&self, column: &str, value: &Json, cx: &Context) -> Lc {
        self.value
            .as_ref()
            .and_then(|f| f(column, value, cx))
            .unwrap_or_else(|| display_value(value))
    }
}

fn t(key: &'static str) -> Lc {
    Lc::t(key, &LOCALES_SEAORM)
}

/// Un valor de una columna como texto, tal como lo muestra el historial ([`HistoryTable`]) cuando
/// la extensión no da el suyo: `-` si no lo hay, sí o no, un secreto como oculto, los elementos de
/// una lista separados por comas y las claves de un objeto con sus valores.
///
/// Sirve para mostrar en otra pantalla un valor que también se audita, con el mismo aspecto que en
/// su historial (p. ej. `["north", "south"]` como «north, south»).
pub fn display_value(value: &Json) -> Lc {
    match value {
        Json::Null => Lc::n("-"),
        Json::Bool(yes) => t(if *yes { "value-yes" } else { "value-no" }),
        Json::String(text) if text == REDACTED => t("value-redacted"),
        Json::String(text) => Lc::n(text.clone()),
        Json::Array(items) => {
            let mut text = String::new();
            for item in items {
                if !text.is_empty() {
                    text.push_str(", ");
                }
                push_text(&mut text, item);
            }
            Lc::n(text)
        }
        Json::Object(map) => {
            let mut text = String::new();
            for (key, item) in map {
                if !text.is_empty() {
                    text.push_str("; ");
                }
                text.push_str(key);
                text.push_str(": ");
                push_text(&mut text, item);
            }
            Lc::n(text)
        }
        Json::Number(number) => Lc::n(number.to_string()),
    }
}

// Añade un valor anidado como texto: una cadena sin comillas y cualquier otro como JSON.
fn push_text(text: &mut String, value: &Json) {
    match value {
        Json::String(s) => text.push_str(s),
        other => text.push_str(&other.to_string()),
    }
}
