// Acceso a las tablas de los catálogos, construido con SeaQuery a partir de su definición, para que
// valga igual en cualquier motor.

use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use serde_json::{Map, Value as Json};

use std::collections::{HashMap, HashSet};
use std::fmt::{self, Write};
use std::hash::{DefaultHasher, Hasher};
use std::iter;

use crate::catalog::{Catalog, Field, FieldKind};
use crate::config;
use crate::csv::{self, DecodeError};
use crate::declare::{catalog as find_catalog, guard_reasons};
use crate::record::{FieldValue, Record};
use crate::schema::{
    CODE, CREATED_AT, DISPLAY_ORDER, ID, IS_ACTIVE, NAME, NAME_I18N, NAME_LANG, NAME_MAX_LEN,
    ROW_VERSION, UPDATED_AT, UPDATED_BY,
};

// **< CatalogError >*******************************************************************************

#[derive(Debug, thiserror::Error)]
pub(crate) enum CatalogError {
    #[error("database error: {0}")]
    Db(#[source] DbErr),
    #[error("record not found")]
    NotFound,
    #[error("invalid input")]
    Invalid(Vec<Lc>),
    #[error("another record already has the same values")]
    Duplicate(Vec<Lc>),
    #[error("record changed by someone else since it was read")]
    Conflict,
    // El formulario se pintó con otro idioma predeterminado, así que tiene otra forma.
    #[error("form painted with another default language")]
    LanguageChanged,
    #[error("transaction aborted by a lock conflict with another one")]
    LockConflict,
    #[error("record in use")]
    InUse(Vec<Lc>),
    // Sólo antes de confirmar un cambio: no se pide confirmar lo que no cambia nada.
    #[error("nothing to change")]
    Unchanged(Lc),
    // El control de la confirmación, listo para volver a pintarlo.
    #[error("change not confirmed")]
    NotConfirmed(Child),
}

// Una transacción abortada por un conflicto con otra simultánea (los catálogos jerárquicos bloquean
// las filas que leen, y dos cambios cruzados se esperan uno al otro) no es un fallo del sistema: se
// pide repetir la operación. A diferencia de `Conflict`, el registro no tiene por qué haber
// cambiado, así que el formulario conserva lo escrito.
impl From<DbErr> for CatalogError {
    fn from(err: DbErr) -> Self {
        if err.is_lock_conflict() {
            Self::LockConflict
        } else {
            Self::Db(err)
        }
    }
}

impl CatalogError {
    // Mensajes para el usuario.
    pub(crate) fn messages(&self) -> Vec<Lc> {
        match self {
            Self::Db(_) => vec![t!("error-internal")],
            Self::NotFound => vec![t!("error-not-found")],
            Self::Invalid(messages) | Self::InUse(messages) | Self::Duplicate(messages) => {
                messages.clone()
            }
            Self::Conflict => vec![t!("error-conflict")],
            Self::LanguageChanged => vec![t!("error-language-changed")],
            Self::LockConflict => vec![t!("error-lock-conflict")],
            Self::Unchanged(message) => vec![message.clone()],
            // El motivo lo muestra el propio control.
            Self::NotConfirmed(_) => Vec::new(),
        }
    }

    // Una escritura rechazada por una restricción única (dos altas simultáneas con el mismo código,
    // o un cambio que repite valores únicos en otra tabla) es un registro repetido, no un fallo del
    // sistema. La comprobación previa cubre el caso habitual, con un mensaje más preciso.
    //
    // Tampoco lo es una rechazada por una clave foránea: se refiere a un registro que no existe,
    // porque se acaba de borrar o porque es de una tabla que el catálogo no comprueba
    // (`Field::with_records()`).
    fn from_write(err: DbErr, catalog: &Catalog) -> Self {
        if err.is_unique_violation() {
            let message = if catalog.constraint_message().is_none() {
                t!("error-duplicate-any")
            } else {
                catalog.constraint_message().clone()
            };
            Self::Duplicate(vec![message])
        } else if err.is_foreign_key_violation() {
            Self::Invalid(vec![t!("error-missing-reference")])
        } else {
            err.into()
        }
    }

    // Un borrado rechazado por una clave foránea es un registro en uso, también si quien lo usa
    // es una extensión que el catálogo no conoce.
    fn from_delete(err: DbErr) -> Self {
        if err.is_foreign_key_violation() {
            Self::InUse(vec![t!("error-in-use")])
        } else {
            err.into()
        }
    }
}

// **< Author >*************************************************************************************

// Quién hace un cambio.
pub(crate) enum Author {
    // El usuario de la sesión, si hay alguno identificado.
    Session(Option<i32>),
    // Quien ha confirmado el cambio, en un catálogo que lo pide.
    Confirmed(audit::Confirmed),
}

impl Author {
    fn user_id(&self) -> Option<i32> {
        match self {
            Self::Session(user_id) => *user_id,
            Self::Confirmed(confirmed) => confirmed.user_id(),
        }
    }

    // Respuesta tras guardar el cambio, que lleva a `to`.
    pub(crate) async fn respond(self, request: &HttpRequest, to: RoutePath) -> Response {
        match self {
            Self::Session(_) => Redirect::see_other(to),
            Self::Confirmed(confirmed) => confirmed.respond(request, to).await,
        }
    }
}

// Entrega los cambios a los auditores. Toda escritura pasa por aquí antes de cerrar su transacción,
// así que es donde se asegura que un catálogo que pide confirmar los cambios no escribe ninguno sin
// confirmar, llegue por donde llegue.
async fn deliver(
    txn: &DatabaseTransaction,
    catalog: &Catalog,
    author: &Author,
    changes: Vec<audit::Change>,
) -> Result<(), DbErr> {
    match author {
        Author::Confirmed(confirmed) => confirmed.deliver(txn, changes).await,
        Author::Session(_) if catalog.confirmation().is_some() => Err(DbErr::Custom(format!(
            "catalog \"{}\" requires its changes to be confirmed",
            catalog.name()
        ))),
        Author::Session(user_id) => audit::deliver(txn, *user_id, changes).await,
    }
}

// **< Listado >************************************************************************************

#[derive(AutoDefault, Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum StatusFilter {
    #[default]
    Active,
    Inactive,
    All,
}

impl StatusFilter {
    pub(crate) fn from_query(value: Option<&str>) -> Self {
        match value {
            Some("inactive") => Self::Inactive,
            Some("all") => Self::All,
            _ => Self::Active,
        }
    }

    pub(crate) const fn as_str(&self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Inactive => "inactive",
            Self::All => "all",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SortField {
    DisplayOrder,
    Code,
    Name,
    // Un campo propio (`with_sort()`), por su columna.
    Field(&'static str),
}

impl SortField {
    // El orden predeterminado del catálogo.
    pub(crate) fn default_of(catalog: &Catalog) -> Self {
        if catalog.has_display_order() {
            Self::DisplayOrder
        } else {
            Self::Name
        }
    }

    // Lo que no es un orden del catálogo da el predeterminado. Sin código, `code` puede ser un
    // campo propio.
    pub(crate) fn from_query(catalog: &Catalog, value: Option<&str>) -> Self {
        match value {
            Some("code") if catalog.has_code() => Self::Code,
            Some("name") => Self::Name,
            Some(column) => catalog
                .field(column)
                .filter(|f| f.in_list() && f.sort())
                .map_or(Self::default_of(catalog), |f| Self::Field(f.column())),
            None => Self::default_of(catalog),
        }
    }

    pub(crate) const fn as_str(&self) -> &'static str {
        match self {
            Self::DisplayOrder => "display_order",
            Self::Code => "code",
            Self::Name => "name",
            Self::Field(column) => column,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ListParams {
    pub query: String,
    pub status: StatusFilter,
    // Filtros por campo (`with_filter()`): columna y valor.
    pub filters: Vec<(&'static str, String)>,
    pub sort: SortField,
    pub dir: SortDir,
    pub page: u64,
}

pub(crate) struct ListPage {
    pub items: Vec<Record>,
    pub page: u64,
    pub per_page: u64,
    pub total: u64,
}

// Patrón `LIKE` de una búsqueda, en minúsculas: `*` es el comodín; sin ninguno, busca el texto en
// cualquier posición. `%`, `_` y `!` del texto se escapan con `!`, como en
// `db::contains_pattern()`: con `\`, la consulta falla en MySQL con `NO_BACKSLASH_ESCAPES`.
pub(crate) fn search_pattern(query: &str) -> Option<query::LikeExpr> {
    let query = query.trim();
    if query.is_empty() {
        return None;
    }
    let mut pattern = String::with_capacity(query.len() + 2);
    let wildcard = query.contains('*');
    if !wildcard {
        pattern.push('%');
    }
    for c in query.chars().flat_map(char::to_lowercase) {
        match c {
            // Ningún texto guardado los tiene, y algunos motores no los admiten en una consulta.
            c if c.is_control() => {}
            '*' => pattern.push('%'),
            '%' | '_' | '!' => {
                pattern.push('!');
                pattern.push(c);
            }
            c => pattern.push(c),
        }
    }
    if !wildcard {
        pattern.push('%');
    }
    Some(query::LikeExpr::new(pattern).escape('!'))
}

// Filtro del listado: estado y búsqueda por código o nombre, sin distinguir mayúsculas.
fn filtered(catalog: &Catalog, params: &ListParams, stmt: &mut query::SelectStatement) {
    stmt.from(catalog.table());
    match params.status {
        StatusFilter::Active => {
            stmt.and_where(query::Expr::col(IS_ACTIVE).eq(true));
        }
        StatusFilter::Inactive => {
            stmt.and_where(query::Expr::col(IS_ACTIVE).eq(false));
        }
        StatusFilter::All => {}
    }
    if let Some(pattern) = search_pattern(&params.query) {
        let like = |c: &'static str| {
            query::Expr::expr(query::Func::lower(query::Expr::col(c))).like(pattern.clone())
        };
        if catalog.has_code() {
            stmt.cond_where(like(CODE).or(like(NAME)));
        } else {
            stmt.cond_where(like(NAME));
        }
    }
    for (column, value) in &params.filters {
        let Some(field) = catalog.field(column) else {
            continue;
        };
        let condition = match field.kind() {
            FieldKind::Reference(_) => value
                .parse::<i32>()
                .ok()
                .map(|v| query::Expr::col(field.column()).eq(v)),
            FieldKind::Choice(_) => Some(query::Expr::col(field.column()).eq(value.clone())),
            FieldKind::Boolean => parse_bool(value).map(|v| query::Expr::col(field.column()).eq(v)),
            _ => None,
        };
        // Un valor no válido no filtra nada, para no mostrar un listado vacío sin motivo aparente.
        if let Some(condition) = condition {
            stmt.and_where(condition);
        }
    }
}

pub(crate) async fn list(catalog: &Catalog, params: &ListParams) -> Result<ListPage, DbErr> {
    let db = dbconn();
    let backend = db.get_database_backend();
    let per_page = config::SETTINGS.list_page_size.max(1);

    let mut count = query::Query::select();
    count.expr_as(query::Expr::col(ID).count(), "total");
    filtered(catalog, params, &mut count);
    let total = match db.query_one(backend.build(&count)).await? {
        Some(row) => row.try_get::<i64>("", "total")?.max(0) as u64,
        None => 0,
    };
    let last_page = total.div_ceil(per_page).max(1);
    let page = params.page.clamp(1, last_page);

    let mut select = select_record(catalog);
    filtered(catalog, params, &mut select);
    ordered(catalog, params, &mut select);
    select.limit(per_page).offset((page - 1) * per_page);
    let items = read_records(catalog, &select).await?;
    Ok(ListPage {
        items,
        page,
        per_page,
        total,
    })
}

// Orden del listado elegido. El `id` desempata los registros con el mismo orden y nombre (posibles
// sin código), para que la paginación no repita ni salte ninguno.
fn ordered(catalog: &Catalog, params: &ListParams, stmt: &mut query::SelectStatement) {
    let order = match params.dir {
        SortDir::Asc => query::Order::Asc,
        SortDir::Desc => query::Order::Desc,
    };
    match params.sort {
        SortField::DisplayOrder => {
            stmt.order_by(DISPLAY_ORDER, order.clone())
                .order_by(NAME, query::Order::Asc)
                .order_by(ID, query::Order::Asc);
        }
        SortField::Code => {
            stmt.order_by(CODE, order);
        }
        SortField::Name => {
            stmt.order_by(NAME, order).order_by(ID, query::Order::Asc);
        }
        // Cada motor coloca los `NULL` en un extremo: aquí, siempre al final.
        SortField::Field(column) => {
            stmt.order_by_with_nulls(column, order, query::NullOrdering::Last);
            if catalog.has_display_order() {
                stmt.order_by(DISPLAY_ORDER, query::Order::Asc);
            }
            stmt.order_by(NAME, query::Order::Asc)
                .order_by(ID, query::Order::Asc);
        }
    }
}

// Sufijo del nombre con el que envía lo escrito un campo con sugerencias, si no se elige ninguna.
pub(crate) const SUGGESTION_TEXT: &str = "_text";

// Los valores de la columna de texto `column`, una vez cada uno, para ofrecerlos en su campo (ver
// `Field::with_suggestions()`): los que sólo se distinguen por las mayúsculas, las tildes o los
// espacios, con la forma que más registros tienen (a igualdad, la primera en el orden del idioma
// y, si no, en el de sus bytes); y todos, por orden alfabético en el idioma `language`. En MySQL,
// la intercalación por defecto ya junta esas formas en el `GROUP BY`, que devuelve una cualquiera.
pub(crate) async fn suggestions(
    catalog: &Catalog,
    column: &'static str,
    language: &impl LangId,
) -> Result<Vec<String>, DbErr> {
    const USES: &str = "uses";
    let select = query::Query::select()
        .column(column)
        .expr_as(query::Expr::col(column).count(), USES)
        .from(catalog.table())
        .and_where(query::Expr::col(column).is_not_null())
        .group_by_col(column)
        .to_owned();
    let values: Vec<(String, i64)> = fetch_all(&select)
        .await?
        .iter()
        .map(|row| Ok((row.try_get("", column)?, row.try_get("", USES)?)))
        .collect::<Result<_, DbErr>>()?;
    Ok(distinct_values(values, language))
}

// Los valores `(texto, registros)`, sin repetir los que son el mismo texto (ver `suggestions()`).
// Con `util::fold_key()`, la clave con la que el campo decide si lo escrito es uno de ellos: con
// una más amplia, como la de búsqueda, «-1» no se ofrecería junto a «1»; con una más estricta, el
// campo no dejaría escribir ninguno de dos valores que para él son el mismo.
fn distinct_values(values: Vec<(String, i64)>, language: &impl LangId) -> Vec<String> {
    let mut values: Vec<(String, String, i64)> = values
        .into_iter()
        .filter(|(text, _)| !text.trim().is_empty())
        .map(|(text, uses)| (language.collation_key(&text), text, uses))
        .collect();
    values.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| a.0.cmp(&b.0))
            .then_with(|| a.1.cmp(&b.1))
    });
    let mut seen = HashSet::new();
    values.retain(|(_, text, _)| seen.insert(util::fold_key(text)));
    values.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    values.into_iter().map(|(_, text, _)| text).collect()
}

// Todos los registros del catálogo, activos o no.
pub(crate) async fn all(catalog: &Catalog) -> Result<Vec<Record>, DbErr> {
    let mut select = select_record(catalog);
    select.from(catalog.table());
    read_records(catalog, &select).await
}

// Los registros del catálogo con los identificadores `ids`, en cualquier orden.
pub(crate) async fn by_id(catalog: &Catalog, ids: &[i32]) -> Result<Vec<Record>, DbErr> {
    let mut select = select_record(catalog);
    select
        .from(catalog.table())
        .and_where(query::Expr::col(ID).is_in(ids.iter().copied()));
    read_records(catalog, &select).await
}

// **< Lectura >************************************************************************************

fn select_record(catalog: &Catalog) -> query::SelectStatement {
    let mut stmt = query::Query::select();
    stmt.columns([ID, NAME, DISPLAY_ORDER, IS_ACTIVE, ROW_VERSION]);
    if catalog.has_code() {
        stmt.column(CODE);
    }
    if catalog.translations() {
        stmt.columns([NAME_LANG, NAME_I18N]);
    }
    for field in catalog.fields() {
        stmt.column(field.column());
    }
    stmt
}

async fn read_records(
    catalog: &Catalog,
    select: &query::SelectStatement,
) -> Result<Vec<Record>, DbErr> {
    let db = dbconn();
    db.query_all(db.get_database_backend().build(select))
        .await?
        .iter()
        .map(|row| read_record(catalog, row))
        .collect()
}

fn read_record(catalog: &Catalog, row: &QueryResult) -> Result<Record, DbErr> {
    // Sin los valores que no son texto ni los textos en blanco, y sin el objeto si se queda vacío:
    // el formulario no los guarda, y al guardarlo sin cambios constarían como un cambio.
    let (name_lang, translations) = if catalog.translations() {
        let translations = match row.try_get::<Option<Json>>("", NAME_I18N)? {
            Some(Json::Object(mut map)) => {
                map.retain(|_, text| text.as_str().is_some_and(|text| !text.trim().is_empty()));
                (!map.is_empty()).then_some(Json::Object(map))
            }
            _ => None,
        };
        (Some(row.try_get("", NAME_LANG)?), translations)
    } else {
        (None, None)
    };
    let mut values = Vec::with_capacity(catalog.fields().len());
    for field in catalog.fields() {
        let column = field.column();
        values.push(match field.kind() {
            FieldKind::Text | FieldKind::TextArea | FieldKind::Choice(_) => {
                FieldValue::Text(row.try_get::<Option<String>>("", column)?)
            }
            FieldKind::Boolean => {
                FieldValue::Bool(row.try_get::<Option<bool>>("", column)?.unwrap_or(false))
            }
            FieldKind::Integer { .. } | FieldKind::Reference(_) => {
                FieldValue::Int(row.try_get::<Option<i32>>("", column)?)
            }
            FieldKind::Decimal { .. } => {
                FieldValue::Decimal(row.try_get::<Option<f64>>("", column)?)
            }
            FieldKind::Choices(_) => {
                FieldValue::List(match row.try_get::<Option<Json>>("", column)? {
                    Some(Json::Array(items)) => items
                        .into_iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect(),
                    _ => Vec::new(),
                })
            }
            FieldKind::Date => FieldValue::Date(row.try_get::<Option<NaiveDate>>("", column)?),
        });
    }
    Ok(Record::new(
        row.try_get("", ID)?,
        if catalog.has_code() {
            row.try_get("", CODE)?
        } else {
            String::new()
        },
        row.try_get("", NAME)?,
        name_lang,
        translations,
        row.try_get("", DISPLAY_ORDER)?,
        row.try_get("", IS_ACTIVE)?,
        row.try_get("", ROW_VERSION)?,
        values,
    ))
}

pub(crate) async fn find(catalog: &Catalog, id: i32) -> Result<Record, CatalogError> {
    find_in(dbconn(), catalog, id).await
}

async fn find_in(
    db: &impl ConnectionTrait,
    catalog: &Catalog,
    id: i32,
) -> Result<Record, CatalogError> {
    find_with(db, catalog, id, false).await
}

// El registro `id`, bloqueado hasta el final de la transacción de `db` (`SELECT ... FOR UPDATE`;
// SQLite no bloquea filas, pero la transacción se ha abierto con `begin_write()`). Es lo que impide
// que dos cambios simultáneos de un catálogo jerárquico, válidos cada uno por separado, rompan
// juntos el árbol: el segundo espera al primero y ve lo que ha escrito.
async fn find_locked(
    db: &impl ConnectionTrait,
    catalog: &Catalog,
    id: i32,
) -> Result<Record, CatalogError> {
    find_with(db, catalog, id, true).await
}

async fn find_with(
    db: &impl ConnectionTrait,
    catalog: &Catalog,
    id: i32,
    lock: bool,
) -> Result<Record, CatalogError> {
    let mut select = select_record(catalog);
    select
        .from(catalog.table())
        .and_where(query::Expr::col(ID).eq(id));
    if lock {
        select.lock(query::LockType::Update);
    }
    match db
        .query_one(db.get_database_backend().build(&select))
        .await?
    {
        Some(row) => Ok(read_record(catalog, &row)?),
        None => Err(CatalogError::NotFound),
    }
}

// El `id` que guarda el campo `field` en el registro `record`.
pub(crate) fn id_in(catalog: &Catalog, field: &Field, record: &Record) -> Option<i32> {
    record.value(catalog, field.column())?.as_int()
}

// Los valores `values` en orden y sin repetir.
pub(crate) fn distinct<T: Ord>(values: impl Iterator<Item = T>) -> Vec<T> {
    let mut values: Vec<T> = values.collect();
    values.sort_unstable();
    values.dedup();
    values
}

// **< Entrada del formulario >*********************************************************************

// Un nombre de campo que lleva un valor (un idioma, una opción), tal como lo pintan los componentes
// de formulario, que lo normalizan (minúsculas, sin espacios). Es el que envía el navegador.
fn input_name(name: String) -> String {
    AttrName::new(name).get().unwrap_or_default()
}

// Nombre del campo del formulario con la traducción del nombre al idioma `langid`.
pub(crate) fn translation_input(langid: &str) -> String {
    input_name(util::join!("i18n-", langid))
}

// El idioma predeterminado de la aplicación (`"es-ES"`).
pub(crate) fn default_lang() -> String {
    Locale::default_langid().to_string()
}

// Idiomas a los que se puede traducir el nombre: los de la aplicación salvo el predeterminado, en
// el que se escribe el propio nombre.
pub(crate) fn translation_languages() -> Vec<(String, Lc)> {
    let default = Locale::default_langid();
    Locale::supported_languages()
        .into_iter()
        .filter(|(langid, _)| *langid != default)
        .map(|(langid, label)| (langid.to_string(), label))
        .collect()
}

// Valores de un registro, tal como los muestra el formulario y ya comprobados uno a uno. El nombre
// tiene siempre la forma del idioma predeterminado, se guarde como se guarde: `name` es el texto en
// ese idioma y `translations`, el de los demás, también los que el formulario no muestra, que así
// se conservan al guardar.
#[derive(AutoDefault, Clone, Debug)]
pub(crate) struct Input {
    pub code: String,
    // Vacío si el registro aún no tiene nombre en el idioma predeterminado (tras cambiarlo).
    pub name: String,
    pub display_order: i32,
    pub translations: Map<String, Json>,
    // Sólo sin nombre en el idioma predeterminado: el idioma en que está guardado, cuyo texto no
    // puede quedar vacío.
    pub name_lang: Option<String>,
    pub values: Vec<FieldValue>,
}

impl Input {
    // Los valores de un registro, para rellenar el formulario de edición.
    pub(crate) fn from_record(record: &Record) -> Self {
        let mut translations = match record.translations() {
            Some(Json::Object(map)) => map.clone(),
            _ => Map::new(),
        };
        let (name, name_lang) = match record.name_lang() {
            None => (record.name().to_owned(), None),
            Some(lang) => {
                translations.insert(lang.to_owned(), Json::String(record.name().to_owned()));
                match translations.remove(&default_lang()) {
                    Some(Json::String(name)) => (name, None),
                    _ => (String::new(), Some(lang.to_owned())),
                }
            }
        };
        Input {
            code: record.code().to_owned(),
            name,
            display_order: record.display_order(),
            translations,
            name_lang,
            values: record.values().to_vec(),
        }
    }

    // El nombre en el idioma `langid`, que no es el predeterminado, si lo tiene.
    pub(crate) fn translation(&self, langid: &str) -> Option<&str> {
        self.translations.get(langid).and_then(Json::as_str)
    }

    // El idioma en que se guarda el nombre si no es el predeterminado: el que ya tenía, mientras
    // no tenga texto en el predeterminado.
    fn stored_lang(&self) -> Option<&str> {
        self.name_lang.as_deref().filter(|_| self.name.is_empty())
    }

    // El nombre tal como se guarda.
    fn stored_name(&self) -> &str {
        match self.stored_lang() {
            Some(lang) => self.translation(lang).unwrap_or_default(),
            None => &self.name,
        }
    }

    // Las columnas del nombre tal como se guardan: el nombre, su idioma y las traducciones.
    fn name_columns(&self) -> (String, String, Option<Json>) {
        let mut translations = self.translations.clone();
        let lang = match self.stored_lang() {
            Some(lang) => {
                translations.remove(lang);
                lang.to_owned()
            }
            None => default_lang(),
        };
        let translations = (!translations.is_empty()).then_some(Json::Object(translations));
        (self.stored_name().to_owned(), lang, translations)
    }

    // Valores vacíos, para el formulario de alta.
    pub(crate) fn empty(catalog: &Catalog) -> Self {
        Input {
            values: catalog
                .fields()
                .iter()
                .map(|f| FieldValue::empty(f.kind()))
                .collect(),
            ..Default::default()
        }
    }

    // Lee y comprueba los valores enviados. Devuelve siempre los valores leídos (para volver a
    // mostrar el formulario) y los mensajes de los que no son válidos. Al editar, `current` es el
    // registro: el código no se comprueba, porque no cambia (se conserva el guardado), y se
    // conservan las traducciones a los idiomas que el formulario no muestra.
    pub(crate) fn parse(
        catalog: &Catalog,
        form: &HashMap<String, String>,
        current: Option<&Record>,
        cx: &Context,
    ) -> (Self, Vec<Lc>) {
        let creating = current.is_none();
        let current = current.map(Input::from_record);
        let name_lang = current.as_ref().and_then(|c| c.name_lang.clone());
        let get = |key: &str| form.get(key).map(|v| v.trim()).unwrap_or("");
        let mut errors = Vec::new();
        // Caracteres de control (salvo los saltos de línea y los tabuladores de un texto largo):
        // no los escribe un usuario y PostgreSQL rechaza el carácter nulo.
        let bad = |value: &str, multiline: bool| {
            value
                .chars()
                .any(|c| c.is_control() && !(multiline && matches!(c, '\n' | '\r' | '\t')))
        };
        let invalid = |key: &'static str, label: &Lc| t!(key).with_lc("field", label.clone());

        let code = get(CODE).to_owned();
        let code_label = t!("field-code");
        if creating && catalog.has_code() {
            if code.is_empty() {
                errors.push(invalid("error-required", &code_label));
            } else if code.chars().count() > catalog.code_max_len() {
                errors.push(
                    invalid("error-too-long", &code_label)
                        .with_number("max", catalog.code_max_len() as u32),
                );
            } else if code.chars().any(char::is_whitespace) {
                errors.push(t!("error-code-spaces"));
            }
        }

        if catalog.has_code() && bad(&code, false) {
            errors.push(invalid("error-invalid-characters", &code_label));
        }

        let name = get(NAME).to_owned();
        let name_label = t!("field-name");
        if bad(&name, false) {
            errors.push(invalid("error-invalid-characters", &name_label));
        }
        if name.is_empty() {
            // Sin nombre en el idioma predeterminado, basta el que tiene en otro (ver más abajo).
            if name_lang.is_none() {
                errors.push(invalid("error-required", &name_label));
            }
        } else if name.chars().count() > NAME_MAX_LEN {
            errors.push(
                invalid("error-too-long", &name_label).with_number("max", NAME_MAX_LEN as u32),
            );
        }

        let display_order = match get(DISPLAY_ORDER) {
            // Sin orden a mano, no llega en el formulario: se conserva el que tuviera.
            _ if !catalog.has_display_order() => current.as_ref().map_or(0, |c| c.display_order),
            "" => 0,
            value => value.parse().unwrap_or_else(|_| {
                errors.push(invalid("error-not-a-number", &t!("field-display-order")));
                0
            }),
        };

        let mut translations = current.map(|c| c.translations).unwrap_or_default();
        if catalog.translations() {
            for (langid, label) in translation_languages() {
                let text = get(&translation_input(&langid));
                if bad(text, false) {
                    errors.push(invalid("error-invalid-characters", &label));
                } else if text.chars().count() > NAME_MAX_LEN {
                    errors.push(
                        invalid("error-too-long", &label).with_number("max", NAME_MAX_LEN as u32),
                    );
                }
                // Lo escrito se conserva aunque no sea válido, para volver a mostrarlo.
                if !text.is_empty() {
                    translations.insert(langid, Json::String(text.to_owned()));
                } else if name.is_empty() && name_lang.as_ref() == Some(&langid) {
                    errors.push(invalid("error-required", &label));
                } else {
                    translations.remove(&langid);
                }
            }
        }

        let mut values = Vec::with_capacity(catalog.fields().len());
        for field in catalog.fields() {
            // Con sugerencias, el valor elegido llega con el nombre de la columna y lo escrito sin
            // elegir ninguno, con `_text` detrás (ver `form::select::Autocomplete`).
            let raw = match get(field.column()) {
                "" if field.suggestions() => get(&util::join!(field.column(), SUGGESTION_TEXT)),
                raw => raw,
            };
            let label = field.label();
            if bad(raw, matches!(field.kind(), FieldKind::TextArea)) {
                errors.push(invalid("error-invalid-characters", label));
                values.push(FieldValue::empty(field.kind()));
                continue;
            }
            let value = match field.kind() {
                FieldKind::Text | FieldKind::TextArea => {
                    if let Some(max) = field.max_len()
                        && raw.chars().count() > max
                    {
                        errors
                            .push(invalid("error-too-long", label).with_number("max", max as u32));
                    }
                    FieldValue::Text((!raw.is_empty()).then(|| raw.to_owned()))
                }
                FieldKind::Boolean => FieldValue::Bool(matches!(raw, "true" | "on" | "1")),
                FieldKind::Integer { min, max } => match raw {
                    "" => FieldValue::Int(None),
                    raw => match raw.parse::<i32>() {
                        Ok(n)
                            if min.is_some_and(|min| n < min) || max.is_some_and(|max| n > max) =>
                        {
                            errors.push(invalid("error-out-of-range", label));
                            FieldValue::Int(Some(n))
                        }
                        Ok(n) => FieldValue::Int(Some(n)),
                        Err(_) => {
                            errors.push(invalid("error-not-a-number", label));
                            FieldValue::Int(None)
                        }
                    },
                },
                FieldKind::Decimal { min, max } => match raw {
                    "" => FieldValue::Decimal(None),
                    raw => match raw.replace(',', ".").parse::<f64>() {
                        Ok(n) if !n.is_finite() => {
                            errors.push(invalid("error-not-a-decimal", label));
                            FieldValue::Decimal(None)
                        }
                        Ok(n)
                            if min.is_some_and(|min| n < min) || max.is_some_and(|max| n > max) =>
                        {
                            errors.push(invalid("error-out-of-range", label));
                            FieldValue::Decimal(Some(n))
                        }
                        Ok(n) => FieldValue::Decimal(Some(n)),
                        Err(_) => {
                            errors.push(invalid("error-not-a-decimal", label));
                            FieldValue::Decimal(None)
                        }
                    },
                },
                FieldKind::Choice(options) => {
                    if !raw.is_empty() && !options.iter().any(|(value, _)| *value == raw) {
                        errors.push(invalid("error-invalid-option", label));
                    }
                    FieldValue::Text((!raw.is_empty()).then(|| raw.to_owned()))
                }
                FieldKind::Reference(_) => match raw {
                    "" => FieldValue::Int(None),
                    raw => match raw.parse::<i32>() {
                        Ok(n) => FieldValue::Int(Some(n)),
                        Err(_) => {
                            errors.push(invalid("error-invalid-option", label));
                            FieldValue::Int(None)
                        }
                    },
                },
                // Del CSV llegan separadas por comas en la columna; del formulario, una casilla
                // por opción (`columna:opción`).
                FieldKind::Choices(options) => {
                    let mut chosen: Vec<&str> = raw
                        .split(',')
                        .map(str::trim)
                        .filter(|v| !v.is_empty())
                        .collect();
                    chosen.extend(
                        options.iter().map(|(value, _)| *value).filter(|value| {
                            form.contains_key(&choice_input(field.column(), value))
                        }),
                    );
                    if chosen
                        .iter()
                        .any(|c| !options.iter().any(|(value, _)| value == c))
                    {
                        errors.push(invalid("error-invalid-option", label));
                    }
                    FieldValue::List(
                        options
                            .iter()
                            .filter(|(value, _)| chosen.contains(value))
                            .map(|(value, _)| (*value).to_owned())
                            .collect(),
                    )
                }
                FieldKind::Date => match cx.parse_date(raw) {
                    Ok(date) => FieldValue::Date(date),
                    Err(DateInputError::InvalidDate { hint }) => {
                        errors.push(invalid("error-not-a-date", label).with_arg("format", hint));
                        FieldValue::Date(None)
                    }
                    Err(err) => {
                        errors.push(err.message());
                        FieldValue::Date(None)
                    }
                },
            };
            if field.required() && value.is_empty() {
                errors.push(invalid("error-required", label));
            }
            values.push(value);
        }

        (
            Input {
                code,
                name,
                display_order,
                translations,
                name_lang,
                values,
            },
            errors,
        )
    }

    fn to_record(&self, catalog: &Catalog, id: i32, is_active: bool, row_version: i32) -> Record {
        let (name, name_lang, translations) = self.name_columns();
        Record::new(
            id,
            self.code.clone(),
            name,
            catalog.translations().then_some(name_lang),
            translations,
            self.display_order,
            is_active,
            row_version,
            self.values.clone(),
        )
    }
}

// Nombre de la casilla de la opción `option` de un campo de varias opciones.
pub(crate) fn choice_input(column: &str, option: &str) -> String {
    input_name(util::join!(column, ":", option))
}

// Comprueba los grupos de campos, que pueden normalizar sus valores. Se llama antes de abrir la
// transacción de la escritura: un grupo puede leer la base de datos con `dbconn()`, y si esperara
// otra conexión mientras la transacción retiene una, varios cambios simultáneos agotarían el pool.
async fn check_groups(
    catalog: &Catalog,
    input: &mut Input,
    previous: Option<&Record>,
) -> Result<(), CatalogError> {
    let mut errors = Vec::new();
    for (start, len, group) in catalog.groups() {
        let previous = previous.map(|p| &p.values()[start..start + len]);
        errors.extend(
            group
                .check(&mut input.values[start..start + len], previous)
                .await?,
        );
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(CatalogError::Invalid(errors))
    }
}

// Comprueba lo que depende de la base de datos: las referencias a otros catálogos (deben existir y
// estar activas salvo que no cambien), el registro superior en un catálogo jerárquico, las columnas
// únicas y la validación propia del catálogo. Los grupos de campos ya se han comprobado
// (`check_groups()`).
async fn validate(
    db: &impl ConnectionTrait,
    catalog: &Catalog,
    input: &Input,
    previous: Option<&Record>,
) -> Result<(), CatalogError> {
    let mut errors = Vec::new();
    for (index, field) in catalog.fields().iter().enumerate() {
        let FieldKind::Reference(target) = field.kind() else {
            continue;
        };
        let Some(id) = input.values[index].as_int() else {
            continue;
        };
        let unchanged = previous.is_some_and(|p| p.values()[index].as_int() == Some(id));
        let Some(target) = find_catalog(target) else {
            continue;
        };
        let valid = match find_in(db, target, id).await {
            Ok(record) => record.is_active() || unchanged,
            Err(CatalogError::NotFound) => false,
            Err(err) => return Err(err),
        };
        if !valid {
            errors.push(t!("error-invalid-option").with_lc("field", field.label().clone()));
        }
    }
    if errors.is_empty() {
        errors.extend(check_tree(db, catalog, input, previous).await?);
    }
    if errors.is_empty() {
        check_unique(db, catalog, input, previous).await?;
    }
    if errors.is_empty()
        && let Some(validator) = catalog.validator()
    {
        let (id, is_active, version) =
            previous.map_or((0, true, 1), |p| (p.id(), p.is_active(), p.row_version()));
        if let Err(message) = validator(&input.to_record(catalog, id, is_active, version)) {
            errors.push(message);
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(CatalogError::Invalid(errors))
    }
}

// Límite de niveles al subir por los registros superiores. Sólo protege de una cadena que ya
// tuviera un ciclo (escrita sin pasar por el catálogo): una jerarquía real tiene pocos niveles.
const MAX_DEPTH: usize = 64;

// En un catálogo jerárquico, que el registro superior no sea el propio registro ni ninguno de los
// que dependen de él, que comparta la columna de `with_parent_scope()` y que, si el registro tiene
// otros por debajo, no cambie esa columna (quedarían bajo uno de otro ámbito).
async fn check_tree(
    db: &impl ConnectionTrait,
    catalog: &Catalog,
    input: &Input,
    previous: Option<&Record>,
) -> Result<Vec<Lc>, CatalogError> {
    let Some(index) = parent_index(catalog) else {
        return Ok(Vec::new());
    };
    let label = || catalog.fields()[index].label().clone();
    let scope = catalog
        .parent_scope()
        .and_then(|scope| catalog.fields().iter().position(|f| f.column() == scope));
    let mut errors = Vec::new();
    if let (Some(previous), Some(scope)) = (previous, scope)
        && previous.values()[scope] != input.values[scope]
        && count_children(db, catalog, previous.id(), false).await? > 0
    {
        errors.push(
            t!("error-scope-children").with_lc("scope", catalog.fields()[scope].label().clone()),
        );
    }
    let Some(parent_id) = input.values[index].as_int() else {
        return Ok(errors);
    };
    let parent = match find_locked(db, catalog, parent_id).await {
        Ok(parent) => parent,
        // Como en la comprobación de las referencias, que al importar se hizo en la vista previa:
        // otra petición ha podido borrarlo después.
        Err(CatalogError::NotFound) => {
            errors.push(t!("error-invalid-option").with_lc("field", label()));
            return Ok(errors);
        }
        Err(err) => return Err(err),
    };
    // La comprobación de las referencias ya lo ha visto activo, pero sin bloquearlo: otra petición
    // podía estar desactivándolo.
    let moved = previous.is_none_or(|p| p.values()[index] != input.values[index]);
    if moved && !parent.is_active() {
        errors.push(t!("error-parent-inactive").with_lc("field", label()));
    }
    if let Some(scope) = scope
        && parent.values()[scope] != input.values[scope]
    {
        errors.push(
            t!("error-parent-scope")
                .with_lc("field", label())
                .with_lc("scope", catalog.fields()[scope].label().clone()),
        );
    }
    // Un alta todavía no tiene registros por debajo: sólo puede formar un ciclo al modificarla.
    if let Some(previous) = previous {
        let mut current = Some(parent);
        let mut depth = 0;
        while let Some(record) = current {
            if record.id() == previous.id() || depth > MAX_DEPTH {
                errors.push(t!("error-parent-cycle").with_lc("field", label()));
                break;
            }
            depth += 1;
            current = match record.values()[index].as_int() {
                Some(id) => match find_locked(db, catalog, id).await {
                    Ok(record) => Some(record),
                    Err(CatalogError::NotFound) => None,
                    Err(err) => return Err(err),
                },
                None => None,
            };
        }
    }
    Ok(errors)
}

// Posición del campo con el registro superior, si el catálogo es jerárquico.
fn parent_index(catalog: &Catalog) -> Option<usize> {
    let column = catalog.parent()?;
    catalog.fields().iter().position(|f| f.column() == column)
}

// En un catálogo jerárquico, el motivo por el que el registro con los valores `values` no puede
// quedar activo: que su registro superior esté inactivo.
async fn inactive_parent(
    db: &impl ConnectionTrait,
    catalog: &Catalog,
    values: &[FieldValue],
) -> Result<Option<Lc>, CatalogError> {
    let Some(index) = parent_index(catalog) else {
        return Ok(None);
    };
    let Some(parent_id) = values[index].as_int() else {
        return Ok(None);
    };
    match find_locked(db, catalog, parent_id).await {
        Ok(parent) if !parent.is_active() => Ok(Some(
            t!("error-parent-inactive").with_lc("field", catalog.fields()[index].label().clone()),
        )),
        Ok(_) | Err(CatalogError::NotFound) => Ok(None),
        Err(err) => Err(err),
    }
}

// Los motivos por los que el registro con los valores `values` no puede reactivarse: referencias a
// registros inactivos. Un registro activo conserva una referencia que se desactiva después, pero
// uno que se reactiva la necesita activa, como uno nuevo. El registro superior de un catálogo
// jerárquico se comprueba aparte, bloqueado (`inactive_parent()`).
async fn inactive_references(
    db: &impl ConnectionTrait,
    catalog: &Catalog,
    values: &[FieldValue],
) -> Result<Vec<Lc>, CatalogError> {
    let parent = parent_index(catalog);
    let mut reasons = Vec::new();
    for (index, field) in catalog.fields().iter().enumerate() {
        let FieldKind::Reference(target) = field.kind() else {
            continue;
        };
        if Some(index) == parent {
            continue;
        }
        let (Some(id), Some(target)) = (values[index].as_int(), find_catalog(target)) else {
            continue;
        };
        match find_in(db, target, id).await {
            Ok(record) if !record.is_active() => {
                reasons.push(t!("error-reference-inactive").with_lc("field", field.label().clone()))
            }
            Ok(_) | Err(CatalogError::NotFound) => {}
            Err(err) => return Err(err),
        }
    }
    Ok(reasons)
}

// Los motivos por los que el registro con los valores `values` no puede reactivarse: su registro
// superior o alguna de sus referencias está inactivo.
async fn reactivation_reasons(
    db: &impl ConnectionTrait,
    catalog: &Catalog,
    values: &[FieldValue],
) -> Result<Vec<Lc>, CatalogError> {
    let parent = inactive_parent(db, catalog, values).await?;
    let mut reasons: Vec<Lc> = parent.into_iter().collect();
    reasons.extend(inactive_references(db, catalog, values).await?);
    Ok(reasons)
}

// Cuántos registros cuelgan directamente de `id` (sólo los activos, con `active_only`).
async fn count_children(
    db: &impl ConnectionTrait,
    catalog: &Catalog,
    id: i32,
    active_only: bool,
) -> Result<i64, DbErr> {
    let Some(column) = catalog.parent() else {
        return Ok(0);
    };
    let mut select = query::Query::select();
    select
        .expr_as(query::Expr::col(ID).count(), "total")
        .from(catalog.table())
        .and_where(query::Expr::col(column).eq(id));
    if active_only {
        select.and_where(query::Expr::col(IS_ACTIVE).eq(true));
    }
    Ok(
        match db
            .query_one(db.get_database_backend().build(&select))
            .await?
        {
            Some(row) => row.try_get::<i64>("", "total")?,
            None => 0,
        },
    )
}

// En un catálogo jerárquico, el motivo por el que no se puede desactivar ni borrar el registro
// `id`: que tenga otros activos por debajo.
pub(crate) async fn children_reason(catalog: &Catalog, id: i32) -> Result<Option<Lc>, DbErr> {
    let total = count_children(dbconn(), catalog, id, true).await?;
    Ok((total > 0).then(|| t!("error-has-children").with_number("count", total as u32)))
}

// Comprueba que el registro no repite el código (al darlo de alta) ni ninguno de los conjuntos de
// columnas únicas del catálogo.
async fn check_unique(
    db: &impl ConnectionTrait,
    catalog: &Catalog,
    input: &Input,
    previous: Option<&Record>,
) -> Result<(), CatalogError> {
    // El código, al dar de alta (después no cambia), y los conjuntos de columnas únicas.
    let code: &[&[&'static str]] = if catalog.has_code() && previous.is_none() {
        &[&[CODE]]
    } else {
        &[]
    };
    for columns in code.iter().chain(catalog.unique().iter()) {
        let mut select = query::Query::select();
        select
            .expr_as(query::Expr::col(ID).count(), "total")
            .from(catalog.table());
        for column in columns.iter() {
            select.and_where(query::Expr::col(*column).eq(input_value(catalog, input, column)));
        }
        if let Some(previous) = previous {
            select.and_where(query::Expr::col(ID).ne(previous.id()));
        }
        let taken = match db
            .query_one(db.get_database_backend().build(&select))
            .await?
        {
            Some(row) => row.try_get::<i64>("", "total")? > 0,
            None => false,
        };
        if taken {
            return Err(CatalogError::Duplicate(vec![duplicate_message(
                catalog, columns,
            )]));
        }
    }
    Ok(())
}

// Valor de una columna (común o propia) en la entrada, para compararlo en la base de datos.
fn input_value(catalog: &Catalog, input: &Input, column: &str) -> query::SimpleExpr {
    match column {
        CODE => input.code.clone().into(),
        NAME => input.stored_name().to_owned().into(),
        DISPLAY_ORDER => input.display_order.into(),
        column => catalog
            .fields()
            .iter()
            .position(|f| f.column() == column)
            .map_or(query::SimpleExpr::Keyword(query::Keyword::Null), |i| {
                sql_value(&input.values[i])
            }),
    }
}

// Prefijo de los cambios del nombre en cada idioma (`name:es-ES`), en un catálogo con traducciones.
const NAME_PREFIX: &str = "name:";

// Etiqueta de una columna (común o propia), para los mensajes y el historial.
pub(crate) fn column_label(catalog: &Catalog, column: &str) -> Lc {
    if let Some(langid) = column.strip_prefix(NAME_PREFIX) {
        if langid == default_lang() {
            return t!("field-name");
        }
        let language = Locale::supported_languages()
            .into_iter()
            .find(|(l, _)| l.to_string() == langid)
            .map_or_else(|| Lc::n(langid.to_owned()), |(_, label)| label);
        return t!("field-translation").with_lc("language", language);
    }
    match column {
        CODE => t!("field-code"),
        NAME => t!("field-name"),
        DISPLAY_ORDER => t!("field-display-order"),
        IS_ACTIVE => t!("field-active"),
        NAME_I18N => t!("field-translations"),
        column => catalog
            .field(column)
            .map_or_else(|| Lc::n(column.to_owned()), |f| f.label().clone()),
    }
}

// «Ya hay otro registro con el mismo valor en Código», o «... con la misma combinación de Sede y
// Nombre».
fn duplicate_message(catalog: &Catalog, columns: &[&str]) -> Lc {
    let mut message = t!(if columns.len() == 1 {
        "error-duplicate"
    } else {
        "error-duplicate-combination"
    });
    for (i, column) in columns.iter().take(3).enumerate() {
        message = message.with_lc(
            util::join!("field", (i + 1).to_string()),
            column_label(catalog, column),
        );
    }
    message.with_number("count", columns.len().min(3) as u32)
}

// El cambio del registro `id` para los auditores. Lo identifica en la auditoría su código o, sin
// código, su nombre.
fn record_change(
    catalog: &Catalog,
    id: i32,
    code: &str,
    name: &str,
    action: audit::AuditAction,
    fields: Vec<audit::FieldChange>,
) -> audit::Change {
    audit::Change::new(catalog.table(), id.to_string(), action)
        .with_code(if catalog.has_code() { code } else { name }.to_owned())
        .with_fields(fields)
}

// **< Comprobaciones antes de confirmar >**********************************************************

// Comprueba un alta o, con `target` (el `id` y la versión con la que se leyó), una modificación,
// sin escribir nada. Se llama antes de pedir que se confirme el cambio, para no pedirlo por algo
// que no se podrá guardar; la escritura lo vuelve a comprobar todo, en su transacción.
pub(crate) async fn check(
    catalog: &Catalog,
    input: &Input,
    target: Option<(i32, i32)>,
) -> Result<(), CatalogError> {
    let mut input = input.clone();
    let current = match target {
        Some((id, row_version)) => {
            let current = find(catalog, id).await?;
            if current.row_version() != row_version {
                return Err(CatalogError::Conflict);
            }
            input.code = current.code().to_owned();
            Some(current)
        }
        None => None,
    };
    check_groups(catalog, &mut input, current.as_ref()).await?;
    if let Some(current) = &current
        && diff(catalog, Some(&Input::from_record(current)), &input).is_empty()
    {
        return Err(CatalogError::Unchanged(t!("error-unchanged")));
    }
    validate(dbconn(), catalog, &input, current.as_ref()).await
}

// Acción sobre un registro del listado.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RowAction {
    Deactivate,
    Reactivate,
    Delete,
}

impl RowAction {
    pub(crate) const fn audit_action(&self) -> audit::AuditAction {
        match self {
            Self::Deactivate => audit::AuditAction::Deactivate,
            Self::Reactivate => audit::AuditAction::Reactivate,
            Self::Delete => audit::AuditAction::Delete,
        }
    }

    // Último tramo de su ruta.
    pub(crate) const fn as_str(&self) -> &'static str {
        self.audit_action().as_str()
    }
}

// Como `check()`, para una acción sobre el registro `id`, que devuelve. Con `row_version`, exige
// que siga en esa versión.
pub(crate) async fn check_row_action(
    catalog: &Catalog,
    action: RowAction,
    id: i32,
    row_version: Option<i32>,
) -> Result<Record, CatalogError> {
    let record = find(catalog, id).await?;
    let done = match action {
        RowAction::Deactivate if !record.is_active() => Some("error-already-inactive"),
        RowAction::Reactivate if record.is_active() => Some("error-already-active"),
        _ => None,
    };
    if let Some(key) = done {
        return Err(CatalogError::Unchanged(t!(key)));
    }
    if row_version.is_some_and(|version| version != record.row_version()) {
        return Err(CatalogError::Conflict);
    }
    let reasons = match action {
        RowAction::Deactivate | RowAction::Delete => guard_reasons(catalog, id).await?,
        RowAction::Reactivate => reactivation_reasons(dbconn(), catalog, record.values()).await?,
    };
    if reasons.is_empty() {
        Ok(record)
    } else {
        Err(CatalogError::InUse(reasons))
    }
}

// **< Escritura >**********************************************************************************

fn now() -> NaiveDateTime {
    Utc::now().naive_utc()
}

// Valor de una columna propia para la sentencia.
fn sql_value(value: &FieldValue) -> query::SimpleExpr {
    match value {
        FieldValue::Text(text) => text.clone().into(),
        FieldValue::Bool(b) => (*b).into(),
        FieldValue::Int(n) => (*n).into(),
        FieldValue::Decimal(n) => (*n).into(),
        // Ninguna opción es `NULL`, como cualquier campo vacío, no el valor JSON `null`.
        FieldValue::List(list) if list.is_empty() => Option::<Json>::None.into(),
        FieldValue::List(_) => value.to_json().into(),
        FieldValue::Date(date) => (*date).into(),
    }
}

// Columnas que cambian entre dos versiones de un registro (de `None`, un alta). Con traducciones,
// el nombre cambia idioma a idioma (`name:es-ES`), con el predeterminado delante: cómo se reparten
// los textos entre las columnas no es un cambio.
fn diff(catalog: &Catalog, old: Option<&Input>, new: &Input) -> Vec<audit::FieldChange> {
    let mut changes = Vec::new();
    let mut push = |column: &str, old: Json, new: Json| {
        if old != new {
            changes.push(audit::FieldChange::new(column, old, new));
        }
    };
    if old.is_none() && catalog.has_code() {
        push(CODE, Json::Null, Json::String(new.code.clone()));
    }
    if catalog.translations() {
        let default = default_lang();
        let text = |input: Option<&Input>, langid: &str| {
            let text = match input {
                Some(input) if langid == default => Some(input.name.as_str()),
                Some(input) => input.translation(langid),
                None => None,
            };
            text.filter(|text| !text.is_empty())
                .map_or(Json::Null, |text| Json::String(text.to_owned()))
        };
        let others = old.iter().flat_map(|o| o.translations.keys());
        let others = distinct(others.chain(new.translations.keys()).map(String::as_str));
        for langid in iter::once(default.as_str()).chain(others) {
            push(
                &util::join!(NAME_PREFIX, langid),
                text(old, langid),
                text(Some(new), langid),
            );
        }
    } else {
        push(
            NAME,
            old.map_or(Json::Null, |o| Json::String(o.name.clone())),
            Json::String(new.name.clone()),
        );
    }
    if catalog.has_display_order() {
        push(
            DISPLAY_ORDER,
            old.map_or(Json::Null, |o| Json::from(o.display_order)),
            Json::from(new.display_order),
        );
    }
    for (index, field) in catalog.fields().iter().enumerate() {
        push(
            field.column(),
            old.map_or(Json::Null, |o| o.values[index].to_json()),
            new.values[index].to_json(),
        );
    }
    changes
}

// Ante una restricción única que salta al escribir (otra petición se adelantó entre la
// comprobación y la escritura), vuelve a comprobar, ya fuera de la transacción fallida, para dar el
// mismo mensaje que habría dado la comprobación previa. Si no es una de las del catálogo, devuelve
// el error original.
async fn precise_duplicate(
    catalog: &Catalog,
    input: &Input,
    previous: Option<&Record>,
    err: CatalogError,
) -> CatalogError {
    match check_unique(dbconn(), catalog, input, previous).await {
        Err(precise @ CatalogError::Duplicate(_)) => precise,
        _ => err,
    }
}

// Inserta y devuelve el `id` nuevo: con `RETURNING` en PostgreSQL y SQLite, con el último `id`
// insertado en MySQL.
async fn insert_id(
    txn: &DatabaseTransaction,
    mut stmt: query::InsertStatement,
) -> Result<i32, DbErr> {
    let backend = txn.get_database_backend();
    if backend == DbBackend::MySql {
        let result = txn.execute(backend.build(&stmt)).await?;
        return Ok(result.last_insert_id() as i32);
    }
    stmt.returning_col(ID);
    match txn.query_one(backend.build(&stmt)).await? {
        Some(row) => row.try_get("", ID),
        None => Err(DbErr::RecordNotInserted),
    }
}

// Inserta un registro ya validado y devuelve su `id` y su cambio.
async fn insert_in(
    txn: &DatabaseTransaction,
    catalog: &Catalog,
    input: &Input,
    active: bool,
    user_id: Option<i32>,
) -> Result<(i32, audit::Change), CatalogError> {
    let now = now();
    let (name, name_lang, translations) = input.name_columns();
    let mut columns = vec![
        NAME,
        DISPLAY_ORDER,
        IS_ACTIVE,
        CREATED_AT,
        UPDATED_AT,
        UPDATED_BY,
    ];
    let mut values: Vec<query::SimpleExpr> = vec![
        name.clone().into(),
        input.display_order.into(),
        active.into(),
        now.into(),
        now.into(),
        user_id.into(),
    ];
    if catalog.has_code() {
        columns.push(CODE);
        values.push(input.code.clone().into());
    }
    if catalog.translations() {
        columns.extend([NAME_LANG, NAME_I18N]);
        values.extend([name_lang.into(), translations.into()]);
    }
    for (field, value) in catalog.fields().iter().zip(&input.values) {
        columns.push(field.column());
        values.push(sql_value(value));
    }
    let mut stmt = query::Query::insert();
    stmt.into_table(catalog.table())
        .columns(columns)
        .values_panic(values);
    let id = insert_id(txn, stmt)
        .await
        .map_err(|e| CatalogError::from_write(e, catalog))?;
    // Las columnas que tienen valor, e `is_active` sólo si no está activo, que es lo que se supone
    // de uno nuevo.
    let mut fields = diff(catalog, None, input);
    if !active {
        fields.push(audit::FieldChange::new(IS_ACTIVE, Json::Null, false));
    }
    let change = record_change(
        catalog,
        id,
        &input.code,
        &name,
        audit::AuditAction::Create,
        fields,
    );
    Ok((id, change))
}

// Modifica un registro ya validado si sigue en la versión de `current`, y devuelve su cambio, o
// `None` si no cambia nada. Con `active`, cambia también si está activo.
async fn update_in(
    txn: &DatabaseTransaction,
    catalog: &Catalog,
    current: &Record,
    input: &Input,
    active: Option<bool>,
    user_id: Option<i32>,
) -> Result<Option<audit::Change>, CatalogError> {
    let mut fields = diff(catalog, Some(&Input::from_record(current)), input);
    let active = active.filter(|a| *a != current.is_active());
    if let Some(active) = active {
        fields.push(audit::FieldChange::new(IS_ACTIVE, !active, active));
    }
    if fields.is_empty() {
        return Ok(None);
    }

    // Con un cambio real, los textos del nombre se recolocan según el idioma predeterminado.
    let (name, name_lang, translations) = input.name_columns();
    let mut stmt = query::Query::update();
    stmt.table(catalog.table())
        .value(NAME, name)
        .value(DISPLAY_ORDER, input.display_order)
        .value(UPDATED_AT, now())
        .value(UPDATED_BY, user_id)
        .value(ROW_VERSION, query::Expr::col(ROW_VERSION).add(1));
    if let Some(active) = active {
        stmt.value(IS_ACTIVE, active);
    }
    if catalog.translations() {
        stmt.value(NAME_LANG, name_lang)
            .value(NAME_I18N, translations);
    }
    for (field, value) in catalog.fields().iter().zip(&input.values) {
        stmt.value(field.column(), sql_value(value));
    }
    stmt.and_where(query::Expr::col(ID).eq(current.id()))
        .and_where(query::Expr::col(ROW_VERSION).eq(current.row_version()));
    let backend = txn.get_database_backend();
    let result = txn
        .execute(backend.build(&stmt))
        .await
        .map_err(|e| CatalogError::from_write(e, catalog))?;
    if result.rows_affected() == 0 {
        return Err(CatalogError::Conflict);
    }
    let action = match (active, fields.len()) {
        (Some(true), 1) => audit::AuditAction::Reactivate,
        (Some(false), 1) => audit::AuditAction::Deactivate,
        _ => audit::AuditAction::Update,
    };
    Ok(Some(record_change(
        catalog,
        current.id(),
        current.code(),
        current.name(),
        action,
        fields,
    )))
}

pub(crate) async fn create(
    catalog: &Catalog,
    input: &Input,
    author: &Author,
) -> Result<i32, CatalogError> {
    let mut input = input.clone();
    check_groups(catalog, &mut input, None).await?;
    let txn = begin_write().await?;
    validate(&txn, catalog, &input, None).await?;
    let (id, change) = match insert_in(&txn, catalog, &input, true, author.user_id()).await {
        Err(err @ CatalogError::Duplicate(_)) => {
            drop(txn);
            return Err(precise_duplicate(catalog, &input, None, err).await);
        }
        result => result?,
    };
    deliver(&txn, catalog, author, vec![change]).await?;
    txn.commit().await?;
    Ok(id)
}

// Modifica el registro `id` si sigue en la versión `row_version` con la que se leyó; si otro lo ha
// cambiado entretanto, no lo pisa y devuelve `CatalogError::Conflict`. El código no cambia.
pub(crate) async fn update(
    catalog: &Catalog,
    id: i32,
    row_version: i32,
    input: &Input,
    author: &Author,
) -> Result<(), CatalogError> {
    let mut input = input.clone();
    // Los grupos, fuera de la transacción (ver `check_groups()`), con los valores de la versión que
    // se editó; la transacción vuelve a comprobar después que sigue siendo ésa.
    if catalog.groups().next().is_some() {
        let before = find(catalog, id).await?;
        if before.row_version() != row_version {
            return Err(CatalogError::Conflict);
        }
        check_groups(catalog, &mut input, Some(&before)).await?;
    }
    let txn = begin_write().await?;
    let current = find_with(&txn, catalog, id, catalog.parent().is_some()).await?;
    if current.row_version() != row_version {
        return Err(CatalogError::Conflict);
    }
    input.code = current.code().to_owned();
    validate(&txn, catalog, &input, Some(&current)).await?;
    let user_id = author.user_id();
    let change = match update_in(&txn, catalog, &current, &input, None, user_id).await {
        Err(err @ CatalogError::Duplicate(_)) => {
            drop(txn);
            return Err(precise_duplicate(catalog, &input, Some(&current), err).await);
        }
        result => result?,
    };
    if let Some(change) = change {
        deliver(&txn, catalog, author, vec![change]).await?;
        txn.commit().await?;
    }
    Ok(())
}

// Aplica `action` al registro `id` (ver `set_active()` y `delete()`). Con `row_version`, sólo si
// sigue en esa versión, la que ha visto quien ha confirmado el cambio.
pub(crate) async fn apply_row_action(
    catalog: &Catalog,
    action: RowAction,
    id: i32,
    row_version: Option<i32>,
    author: &Author,
) -> Result<(), CatalogError> {
    match action {
        RowAction::Deactivate => set_active(catalog, id, row_version, false, author).await,
        RowAction::Reactivate => set_active(catalog, id, row_version, true, author).await,
        RowAction::Delete => delete(catalog, id, row_version, author).await,
    }
}

// Desactiva o reactiva el registro `id`. Desactivarlo exige que ninguna salvaguarda lo impida, y
// reactivarlo, que sus referencias y su registro superior estén activos.
async fn set_active(
    catalog: &Catalog,
    id: i32,
    row_version: Option<i32>,
    active: bool,
    author: &Author,
) -> Result<(), CatalogError> {
    if !active {
        let reasons = guard_reasons(catalog, id).await?;
        if !reasons.is_empty() {
            return Err(CatalogError::InUse(reasons));
        }
    }
    let txn = begin_write().await?;
    let hierarchical = catalog.parent().is_some();
    // Bloqueado también si se exige una versión: sigue siendo la misma hasta la escritura.
    let lock = hierarchical || row_version.is_some();
    let current = find_with(&txn, catalog, id, lock).await?;
    if row_version.is_some_and(|version| version != current.row_version()) {
        return Err(CatalogError::Conflict);
    }
    if current.is_active() == active {
        return Ok(());
    }
    if active {
        let reasons = reactivation_reasons(&txn, catalog, current.values()).await?;
        if !reasons.is_empty() {
            return Err(CatalogError::InUse(reasons));
        }
    }
    // Las salvaguardas se han consultado antes de la transacción; los registros de debajo se
    // vuelven a contar con el registro ya bloqueado, porque colgar uno nuevo también lo bloquea.
    if !active && hierarchical {
        let total = count_children(&txn, catalog, id, true).await?;
        if total > 0 {
            return Err(CatalogError::InUse(vec![
                t!("error-has-children").with_number("count", total as u32),
            ]));
        }
    }
    let mut stmt = query::Query::update();
    stmt.table(catalog.table())
        .value(IS_ACTIVE, active)
        .value(UPDATED_AT, now())
        .value(UPDATED_BY, author.user_id())
        .value(ROW_VERSION, query::Expr::col(ROW_VERSION).add(1))
        .and_where(query::Expr::col(ID).eq(id))
        .and_where(query::Expr::col(IS_ACTIVE).eq(!active));
    let backend = txn.get_database_backend();
    // Si otra petición lo cambió entretanto, ya está como se pedía: no hay nada que registrar.
    if txn.execute(backend.build(&stmt)).await?.rows_affected() == 0 {
        return Ok(());
    }

    let change = record_change(
        catalog,
        id,
        current.code(),
        current.name(),
        if active {
            audit::AuditAction::Reactivate
        } else {
            audit::AuditAction::Deactivate
        },
        vec![audit::FieldChange::new(IS_ACTIVE, !active, active)],
    );
    deliver(&txn, catalog, author, vec![change]).await?;
    txn.commit().await?;
    Ok(())
}

// Borra el registro `id` si ninguna salvaguarda lo impide y nadie lo referencia (lo garantizan las
// claves foráneas).
async fn delete(
    catalog: &Catalog,
    id: i32,
    row_version: Option<i32>,
    author: &Author,
) -> Result<(), CatalogError> {
    let reasons = guard_reasons(catalog, id).await?;
    if !reasons.is_empty() {
        return Err(CatalogError::InUse(reasons));
    }
    let txn = begin_write().await?;
    // Bloqueado: una edición simultánea espera al borrado (y después no encuentra el registro), así
    // que lo que se entrega a los auditores es lo último que tenía.
    let current = find_locked(&txn, catalog, id).await?;
    if row_version.is_some_and(|version| version != current.row_version()) {
        return Err(CatalogError::Conflict);
    }
    let mut stmt = query::Query::delete();
    stmt.from_table(catalog.table())
        .and_where(query::Expr::col(ID).eq(id));
    let backend = txn.get_database_backend();
    let result = txn
        .execute(backend.build(&stmt))
        .await
        .map_err(CatalogError::from_delete)?;
    // Otra petición lo borró entretanto.
    if result.rows_affected() == 0 {
        return Err(CatalogError::NotFound);
    }

    // Todo lo que tenía, `is_active` incluido, con el valor nuevo a `null`, para que la auditoría
    // conserve lo que se borra.
    let mut fields: Vec<audit::FieldChange> = diff(catalog, None, &Input::from_record(&current))
        .iter()
        .map(|f| audit::FieldChange::new(f.column(), f.after().clone(), Json::Null))
        .collect();
    fields.push(audit::FieldChange::new(
        IS_ACTIVE,
        current.is_active(),
        Json::Null,
    ));
    let change = record_change(
        catalog,
        id,
        current.code(),
        current.name(),
        audit::AuditAction::Delete,
        fields,
    );
    deliver(&txn, catalog, author, vec![change]).await?;
    txn.commit().await?;
    Ok(())
}

// Recoloca los nombres de los registros según el idioma predeterminado, como al guardar un cambio:
// los que tienen texto en ese idioma pasan a guardarlo en `name`. Devuelve cuántos. No cambia el
// texto de ningún idioma, así que no va al historial ni cambia la fecha; sí la versión, para que
// un formulario o un CSV preparados con el idioma anterior, que se leerían con la forma del nuevo,
// den un conflicto. Una tabla que aún no existe se salta: su migración la crea en el idioma actual.
//
// Dos registros distintos en el idioma anterior pueden tener el mismo texto en el nuevo. Si
// recolocar uno repetiría así un conjunto de `with_unique()`, ése se queda como está, con un aviso,
// sin deshacer los demás; su formulario lo señala como repetido hasta que se cambie.
pub(crate) async fn relocate_names(catalog: &Catalog) -> Result<usize, DbErr> {
    if !catalog.translations()
        || !pagetop_seaorm::migration::SchemaManager::new(dbconn())
            .has_table(catalog.table())
            .await?
    {
        return Ok(0);
    }
    let mut select = select_record(catalog);
    select
        .from(catalog.table())
        .and_where(query::Expr::col(NAME_LANG).ne(default_lang()))
        // El más antiguo primero: de dos que se repetirían, se recoloca ése.
        .order_by(ID, query::Order::Asc);
    // Casi siempre no hay ninguno: se comprueba antes de abrir una transacción que escribe.
    if !read_records(catalog, &select)
        .await?
        .iter()
        .any(|record| relocated(record).is_some())
    {
        return Ok(0);
    }
    let txn = begin_write().await?;
    let backend = txn.get_database_backend();
    select.lock(query::LockType::Update);
    let mut count = 0;
    for row in txn.query_all(backend.build(&select)).await? {
        let record = read_record(catalog, &row)?;
        let Some((name, name_lang, translations)) = relocated(&record) else {
            continue;
        };
        let mut stmt = query::Query::update();
        stmt.table(catalog.table())
            .value(NAME, name.as_str())
            .value(NAME_LANG, name_lang)
            .value(NAME_I18N, translations)
            .value(ROW_VERSION, query::Expr::col(ROW_VERSION).add(1))
            .and_where(query::Expr::col(ID).eq(record.id()));
        // En un *savepoint*: en PostgreSQL, un error deja inservible el resto de la transacción.
        let step = txn.begin().await?;
        match step.execute(backend.build(&stmt)).await {
            Ok(_) => {
                step.commit().await?;
                count += 1;
            }
            Err(err) if err.is_unique_violation() => {
                step.rollback().await?;
                trace::warn!(
                    "Cannot move the name \"{}\" of the catalog \"{}\" to the default language: \
                     as \"{name}\", it would repeat another record",
                    record.name(),
                    catalog.name()
                );
            }
            Err(err) => return Err(err),
        }
    }
    txn.commit().await?;
    Ok(count)
}

// Las columnas del nombre de `record` recolocadas según el idioma predeterminado, si cambian.
fn relocated(record: &Record) -> Option<(String, String, Option<Json>)> {
    let columns = Input::from_record(record).name_columns();
    (record.name_lang() != Some(columns.1.as_str())).then_some(columns)
}

// **< CSV >****************************************************************************************

// Prefijo de las columnas del CSV con las traducciones del nombre (`name_i18n:es-ES`).
const I18N_PREFIX: &str = "name_i18n:";

// Columnas del CSV: las comunes, las propias y una por idioma de traducción.
pub(crate) fn csv_header(catalog: &Catalog) -> Vec<String> {
    let mut header: Vec<String> = Vec::new();
    if catalog.has_code() {
        header.push(CODE.to_owned());
    }
    header.push(NAME.to_owned());
    if catalog.has_display_order() {
        header.push(DISPLAY_ORDER.to_owned());
    }
    header.push(IS_ACTIVE.to_owned());
    header.extend(catalog.fields().iter().map(|f| f.column().to_owned()));
    if catalog.translations() {
        for (langid, _) in translation_languages() {
            header.push(util::join!(I18N_PREFIX, &langid));
        }
    }
    header
}

// Lo que identifica en el CSV a cada registro de un catálogo, con su `id`: su código o, sin código,
// su nombre en el idioma predeterminado o, si aún no lo tiene, el que tenga.
async fn record_keys(catalog: &Catalog) -> Result<impl Iterator<Item = (i32, String)>, DbErr> {
    let has_code = catalog.has_code();
    let default = default_lang();
    Ok(all(catalog).await?.into_iter().map(move |r| {
        let key = if has_code {
            r.code()
        } else {
            r.name_in(&default, &default).unwrap_or(r.name())
        };
        (r.id(), key.to_owned())
    }))
}

// Las filas del CSV con los registros que cumplen el filtro del listado (sin paginar), en su
// orden, cabecera incluida. Las referencias a otros catálogos van por su código o, sin código, por
// su nombre, y las de otras tablas por la clave que da `Field::with_records()`.
pub(crate) async fn export(
    catalog: &Catalog,
    params: &ListParams,
) -> Result<Vec<Vec<String>>, DbErr> {
    let mut select = select_record(catalog);
    filtered(catalog, params, &mut select);
    ordered(catalog, params, &mut select);
    let records = read_records(catalog, &select).await?;
    // La clave de los registros a los que se refieren los campos, por columna e `id`.
    let mut keys: HashMap<&str, HashMap<i32, String>> = HashMap::new();
    for field in catalog.fields() {
        let found = if let FieldKind::Reference(target) = field.kind() {
            let Some(target) = find_catalog(target) else {
                continue;
            };
            record_keys(target).await?.collect()
        } else if let Some(source) = field.records() {
            let ids = distinct(records.iter().filter_map(|r| id_in(catalog, field, r)));
            if ids.is_empty() {
                continue;
            }
            let found = source.by_id(&ids).await?;
            found.iter().map(|r| (r.id(), r.key().to_owned())).collect()
        } else {
            continue;
        };
        keys.insert(field.column(), found);
    }

    // Con la forma del formulario: el nombre en el idioma predeterminado y el de los demás idiomas.
    let default = default_lang();
    let mut rows = vec![csv_header(catalog)];
    for record in records {
        let mut row = Vec::with_capacity(rows[0].len());
        if catalog.has_code() {
            row.push(record.code().to_owned());
        }
        row.push(
            record
                .name_in(&default, &default)
                .unwrap_or_default()
                .to_owned(),
        );
        if catalog.has_display_order() {
            row.push(record.display_order().to_string());
        }
        row.push(record.is_active().to_string());
        for (field, value) in catalog.fields().iter().zip(record.values()) {
            row.push(
                value
                    .as_int()
                    .and_then(|id| keys.get(field.column())?.get(&id).cloned())
                    .unwrap_or_else(|| value.to_form()),
            );
        }
        if catalog.translations() {
            for (langid, _) in translation_languages() {
                row.push(
                    record
                        .name_in(&langid, &default)
                        .unwrap_or_default()
                        .to_owned(),
                );
            }
        }
        rows.push(row);
    }
    Ok(rows)
}

// Resultado previsto de una fila del CSV.
#[derive(Clone, Debug)]
pub(crate) enum RowOutcome {
    Create,
    // Columnas que cambian.
    Update(Vec<String>),
    Unchanged,
    Invalid(Vec<Lc>),
}

#[derive(Clone, Debug)]
pub(crate) struct ImportRow {
    pub line: usize,
    pub code: String,
    pub outcome: RowOutcome,
}

// Lo que se haría con cada fila de un CSV: qué se da de alta, qué cambia y qué errores impiden
// importarlo. Se calcula sin escribir nada, para mostrarlo antes de confirmar.
#[derive(AutoDefault, Clone, Debug)]
pub(crate) struct ImportPlan {
    pub rows: Vec<ImportRow>,
    // Errores del archivo en su conjunto (cabecera, formato, tamaño).
    pub errors: Vec<Lc>,
    // Lo que hay que escribir, en el orden del archivo.
    steps: Vec<ImportStep>,
}

#[derive(Clone, Debug)]
enum ImportStep {
    // Con la línea del CSV, para los mensajes de la confirmación.
    Create(Input, bool, usize),
    Update(Box<Record>, Input, Option<bool>, usize),
}

impl ImportPlan {
    pub(crate) fn is_valid(&self) -> bool {
        self.errors.is_empty()
            && self
                .rows
                .iter()
                .all(|r| !matches!(r.outcome, RowOutcome::Invalid(_)))
    }

    pub(crate) fn count(&self, f: impl Fn(&RowOutcome) -> bool) -> usize {
        self.rows.iter().filter(|r| f(&r.outcome)).count()
    }

    // Si todas las filas son válidas y alguna cambia algo.
    pub(crate) fn is_importable(&self) -> bool {
        self.is_valid() && !self.steps.is_empty()
    }

    // Huella de lo que se va a escribir, con los registros que se modifican tal como están (sus
    // valores y su versión). La vista previa la envía con el CSV para que, al confirmar la
    // importación, se sepa si lo que se haría ahora es lo que se mostró. No protege de nada: quien
    // envía la petición es quien confirma.
    pub(crate) fn fingerprint(&self) -> String {
        struct HashWriter(DefaultHasher);

        impl fmt::Write for HashWriter {
            fn write_str(&mut self, s: &str) -> fmt::Result {
                self.0.write(s.as_bytes());
                Ok(())
            }
        }

        let mut writer = HashWriter(DefaultHasher::new());
        // `HashWriter` nunca falla.
        let _ = write!(writer, "{:?}", self.steps);
        format!("{:016x}", writer.0.finish())
    }
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_lowercase().as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

// Valores de las columnas clave de un registro, como los da el CSV una vez convertidas las
// referencias en `id`; el nombre, en el idioma predeterminado `default`.
fn record_key_values(catalog: &Catalog, record: &Record, default: &str) -> Vec<String> {
    catalog
        .key_columns()
        .iter()
        .map(|column| match *column {
            CODE => record.code().to_owned(),
            NAME => record
                .name_in(default, default)
                .unwrap_or_default()
                .to_owned(),
            column => record
                .value(catalog, column)
                .map(FieldValue::to_form)
                .unwrap_or_default(),
        })
        .collect()
}

// Prepara la importación de `text`: comprueba la cabecera y cada fila como lo haría el formulario,
// más las referencias (por su clave), los códigos repetidos y las salvaguardas de las filas que
// desactivan un registro.
pub(crate) async fn plan_import(
    catalog: &Catalog,
    text: &str,
    cx: &Context,
) -> Result<ImportPlan, DbErr> {
    let mut plan = ImportPlan::default();
    let max_rows = config::SETTINGS.import_max_rows;
    // Con la cabecera, que no cuenta.
    let rows = match csv::decode(text, max_rows.saturating_add(1)) {
        Ok(rows) => rows,
        Err(err) => {
            plan.errors.push(match err {
                DecodeError::UnclosedQuotes(line) => {
                    t!("import-error-quotes").with_number("line", line as u32)
                }
                DecodeError::TooManyRows => {
                    let max = u32::try_from(max_rows).unwrap_or(u32::MAX);
                    t!("import-error-too-many").with_number("max", max)
                }
            });
            return Ok(plan);
        }
    };
    let Some(((_, header), data)) = rows.split_first() else {
        plan.errors.push(t!("import-error-empty"));
        return Ok(plan);
    };
    let known = csv_header(catalog);
    let header: Vec<String> = header.iter().map(|h| h.trim().to_owned()).collect();
    for (i, column) in header.iter().enumerate() {
        let error = if !known.contains(column) {
            "import-error-unknown-column"
        } else if header[..i].contains(column) {
            // No se sabría cuál de sus valores es el bueno.
            "import-error-repeated-column"
        } else {
            continue;
        };
        plan.errors
            .push(t!(error).with_arg("column", column.clone()));
    }
    let keys = catalog.key_columns();
    let mut required: Vec<&str> = keys.to_vec();
    if !required.contains(&NAME) {
        required.push(NAME);
    }
    for required in required {
        if !header.iter().any(|h| h == required) {
            plan.errors
                .push(t!("import-error-missing-column").with_arg("column", required));
        }
    }
    if !plan.errors.is_empty() {
        return Ok(plan);
    }

    // Registros existentes por sus columnas clave. Uno sin nombre en el idioma predeterminado no se
    // puede identificar por el nombre.
    let default = default_lang();
    let name_key = keys.iter().position(|k| *k == NAME);
    let existing: HashMap<Vec<String>, Record> = all(catalog)
        .await?
        .into_iter()
        .map(|r| (record_key_values(catalog, &r, &default), r))
        .filter(|(key, _)| name_key.is_none_or(|i| !key[i].is_empty()))
        .collect();
    // El `id` de los registros a los que se refieren las columnas del archivo, por columna y clave.
    let mut references: HashMap<&str, HashMap<String, i32>> = HashMap::new();
    for field in catalog.fields() {
        let Some(i) = header.iter().position(|h| h == field.column()) else {
            continue;
        };
        let found = if let FieldKind::Reference(target) = field.kind() {
            let Some(target) = find_catalog(target) else {
                continue;
            };
            let keys = record_keys(target).await?;
            keys.map(|(id, key)| (key, id)).collect()
        } else if let Some(source) = field.records() {
            let written = data.iter().filter_map(|(_, values)| values.get(i));
            let keys = distinct(
                written
                    .map(|value| value.trim())
                    // Con caracteres de control no es la clave de nada, y algunos motores no los
                    // admiten en una consulta.
                    .filter(|value| !value.is_empty() && !value.contains(char::is_control))
                    .map(str::to_owned),
            );
            if keys.is_empty() {
                continue;
            }
            source.by_key(&keys).await?
        } else {
            continue;
        };
        references.insert(field.column(), found);
    }

    let mut seen: HashMap<String, usize> = HashMap::new();
    let cell_code = |values: &[String]| {
        header
            .iter()
            .position(|h| h == CODE)
            .and_then(|i| values.get(i))
            .map_or(String::new(), |v| v.trim().to_owned())
    };
    for (line, values) in data {
        let line = *line;
        let cell = |column: &str| {
            header
                .iter()
                .position(|h| h == column)
                .map(|i| values.get(i).map_or("", |v| v.trim()))
        };
        // La clave de la fila, con las referencias ya convertidas en `id`.
        let raw_key: Vec<String> = keys
            .iter()
            .map(|k| cell(k).unwrap_or_default().to_owned())
            .collect();
        let key: Vec<String> = keys
            .iter()
            .zip(&raw_key)
            .map(|(column, raw)| {
                references
                    .get(column)
                    .and_then(|ids| ids.get(raw))
                    .map_or_else(|| raw.clone(), |id| id.to_string())
            })
            .collect();
        let code = raw_key.join(" / ");
        let current = existing.get(&key);
        let mut errors = Vec::new();
        if let Some(first) = seen.insert(key.join("\u{1f}"), line) {
            errors.push(t!("import-error-repeated").with_number("line", first as u32));
        }

        // Los valores de partida son los actuales: una columna ausente no cambia.
        let mut form: HashMap<String, String> = HashMap::new();
        if let Some(record) = current {
            let input = Input::from_record(record);
            form.insert(NAME.to_owned(), input.name.clone());
            form.insert(DISPLAY_ORDER.to_owned(), input.display_order.to_string());
            for (field, value) in catalog.fields().iter().zip(&input.values) {
                form.insert(field.column().to_owned(), value.to_form());
            }
            for (langid, _) in translation_languages() {
                if let Some(text) = input.translation(&langid) {
                    form.insert(translation_input(&langid), text.to_owned());
                }
            }
        }
        if catalog.has_code() {
            form.insert(CODE.to_owned(), cell_code(values));
        }
        for (i, column) in header.iter().enumerate() {
            let value = values.get(i).map_or("", |v| v.trim()).to_owned();
            if let Some(langid) = column.strip_prefix(I18N_PREFIX) {
                form.insert(translation_input(langid), value);
            } else if column != IS_ACTIVE && column != CODE {
                form.insert(column.clone(), value);
            }
        }
        for field in catalog.fields() {
            let Some(value) = form.get(field.column()).cloned() else {
                continue;
            };
            let label = field.label().clone();
            match field.kind() {
                FieldKind::Boolean if cell(field.column()).is_some() => match parse_bool(&value) {
                    Some(b) => {
                        form.insert(field.column().to_owned(), b.to_string());
                    }
                    None if value.is_empty() => {}
                    None => errors.push(t!("error-invalid-option").with_lc("field", label)),
                },
                // Las referencias del CSV van por su clave; las de partida, por `id`.
                _ if field.is_reference()
                    && cell(field.column()).is_some()
                    && !value.is_empty() =>
                {
                    match references
                        .get(field.column())
                        .and_then(|ids| ids.get(&value))
                    {
                        Some(id) => {
                            form.insert(field.column().to_owned(), id.to_string());
                        }
                        None => {
                            errors.push(t!("error-invalid-option").with_lc("field", label));
                            // La fila ya no se importa. Con la clave en lugar de un número, al leer
                            // los valores daría otro error, como si el CSV pidiera el `id`.
                            form.insert(field.column().to_owned(), "0".to_owned());
                        }
                    }
                }
                _ => {}
            }
        }
        let active = match cell(IS_ACTIVE) {
            None | Some("") => None,
            Some(value) => match parse_bool(value) {
                Some(active) => Some(active),
                None => {
                    errors.push(t!("error-invalid-option").with_lc("field", t!("field-active")));
                    None
                }
            },
        };

        let (mut input, parse_errors) = Input::parse(catalog, &form, current, cx);
        errors.extend(parse_errors);
        if errors.is_empty() {
            let db = dbconn();
            if let Some(record) = current {
                input.code = record.code().to_owned();
            }
            let checked = match check_groups(catalog, &mut input, current).await {
                Ok(()) => validate(db, catalog, &input, current).await,
                err => err,
            };
            if let Err(err) = checked {
                errors.extend(err.messages());
            }
        }
        if errors.is_empty()
            && active == Some(false)
            && let Some(record) = current.filter(|r| r.is_active())
        {
            errors.extend(guard_reasons(catalog, record.id()).await?);
        }
        // El registro superior se comprueba al confirmar, con lo que hayan escrito las filas
        // anteriores (`tree_errors_in_import()`).
        if errors.is_empty() && active == Some(true) && current.is_some_and(|r| !r.is_active()) {
            match inactive_references(dbconn(), catalog, &input.values).await {
                Ok(reasons) => errors.extend(reasons),
                Err(err) => errors.extend(err.messages()),
            }
        }

        let outcome = if !errors.is_empty() {
            RowOutcome::Invalid(errors)
        } else if let Some(record) = current {
            let mut columns: Vec<String> = diff(catalog, Some(&Input::from_record(record)), &input)
                .iter()
                .map(|c| c.column().to_owned())
                .collect();
            if active.is_some_and(|a| a != record.is_active()) {
                columns.push(IS_ACTIVE.to_owned());
            }
            if columns.is_empty() {
                RowOutcome::Unchanged
            } else {
                plan.steps.push(ImportStep::Update(
                    Box::new(record.clone()),
                    input,
                    active,
                    line,
                ));
                RowOutcome::Update(columns)
            }
        } else {
            plan.steps
                .push(ImportStep::Create(input, active.unwrap_or(true), line));
            RowOutcome::Create
        };
        plan.rows.push(ImportRow {
            line,
            code,
            outcome,
        });
    }
    Ok(plan)
}

// En un catálogo jerárquico, vuelve a comprobar el árbol con lo que ya han escrito las filas
// anteriores del mismo CSV: cada fila se valida por separado contra la base de datos, y dos filas
// válidas por sí solas pueden formar juntas un ciclo, dejar un registro bajo otro de otro ámbito,
// uno activo bajo uno inactivo o uno inactivo con otros activos por debajo. Devuelve el primer
// error, con su línea.
async fn tree_errors_in_import(
    txn: &DatabaseTransaction,
    catalog: &Catalog,
    step: &ImportStep,
) -> Result<Option<Lc>, CatalogError> {
    let Some(index) = parent_index(catalog) else {
        return Ok(None);
    };
    let (input, previous, active, line) = match step {
        ImportStep::Create(input, active, line) => (input, None, *active, *line),
        ImportStep::Update(current, input, active, line) => (
            input,
            Some(current.as_ref()),
            active.unwrap_or(current.is_active()),
            *line,
        ),
    };
    // El registro, bloqueado antes de comprobar nada, como al modificarlo con el formulario: colgar
    // otro de él también lo bloquea, así que nadie puede hacerlo entre la comprobación y la
    // escritura. Si ha cambiado desde la vista previa, la escritura no lo pisaría.
    if let Some(previous) = previous {
        let current = find_locked(txn, catalog, previous.id()).await?;
        if current.row_version() != previous.row_version() {
            return Err(CatalogError::Conflict);
        }
    }
    let mut errors = check_tree(txn, catalog, input, previous).await?;
    // Uno que ya estaba activo bajo el mismo superior inactivo no cambia nada.
    let moved_or_activated = previous
        .is_none_or(|p| p.values()[index] != input.values[index] || (active && !p.is_active()));
    if active
        && moved_or_activated
        && let Some(reason) = inactive_parent(txn, catalog, &input.values).await?
    {
        errors.push(reason);
    }
    // La salvaguarda de la vista previa sólo ve los registros que había antes del CSV.
    if let Some(previous) = previous
        && previous.is_active()
        && !active
    {
        let total = count_children(txn, catalog, previous.id(), true).await?;
        if total > 0 {
            errors.push(t!("error-has-children").with_number("count", total as u32));
        }
    }
    Ok(errors.into_iter().next().map(|error| {
        t!("import-error-line")
            .with_number("line", line as u32)
            .with_lc("error", error)
    }))
}

// Escribe la importación `plan` en una sola transacción, todo o nada: si alguna fila no es válida o
// algún registro ha cambiado desde que se preparó, no escribe nada. Se prepara de nuevo con cada
// petición, también al confirmarla, porque los datos pueden haber cambiado desde que se
// previsualizó. Devuelve las altas y las modificaciones.
pub(crate) async fn import(
    catalog: &Catalog,
    plan: &ImportPlan,
    author: &Author,
) -> Result<(usize, usize), CatalogError> {
    if !plan.is_valid() {
        return Err(CatalogError::Conflict);
    }
    let user_id = author.user_id();
    let txn = begin_write().await?;
    let mut changes = Vec::new();
    let (mut created, mut updated) = (0, 0);
    for step in &plan.steps {
        if let Some(line) = tree_errors_in_import(&txn, catalog, step).await? {
            return Err(CatalogError::Invalid(vec![line]));
        }
        match step {
            ImportStep::Create(input, active, _) => {
                changes.push(insert_in(&txn, catalog, input, *active, user_id).await?.1);
                created += 1;
            }
            ImportStep::Update(current, input, active, _) => {
                if let Some(change) =
                    update_in(&txn, catalog, current, input, *active, user_id).await?
                {
                    changes.push(change);
                    updated += 1;
                }
            }
        }
    }
    for change in &mut changes {
        change.alter_action(audit::AuditAction::Import);
    }
    deliver(&txn, catalog, author, changes).await?;
    txn.commit().await?;
    Ok((created, updated))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct AskNothing;

    #[async_trait]
    impl audit::Confirmation for AskNothing {
        fn control(&self, _: &audit::PendingChange, _: &HashMap<String, String>) -> Child {
            Child::default()
        }

        async fn confirm(
            &self,
            _: &HttpRequest,
            _: &audit::PendingChange,
            _: &HashMap<String, String>,
        ) -> Result<audit::Confirmed, Child> {
            Ok(audit::Confirmed::new(None))
        }
    }

    // No page writes without a confirmation, so only a mistake in a new one would get here.
    #[pagetop::test]
    async fn a_catalog_with_a_confirmation_delivers_nothing_unconfirmed() {
        let db = sea_orm::Database::connect("sqlite::memory:").await.unwrap();
        let txn = db.begin().await.unwrap();
        let confirmed = Author::Confirmed(audit::Confirmed::new(None));

        let free = Catalog::new("free", "tests", Lc::n("Free"));
        for author in [&Author::Session(Some(1)), &confirmed] {
            assert!(deliver(&txn, &free, author, Vec::new()).await.is_ok());
        }
        let rules = Catalog::new("rules", "tests", Lc::n("Rules")).with_confirmation(AskNothing);
        assert!(deliver(&txn, &rules, &confirmed, Vec::new()).await.is_ok());
        let err = deliver(&txn, &rules, &Author::Session(Some(1)), Vec::new()).await;
        assert_eq!(
            err.unwrap_err().to_string(),
            "Custom Error: catalog \"rules\" requires its changes to be confirmed"
        );
    }

    // The suggestions of a field offer each value once, with the form most records have, sorted
    // as the language sorts them. Values that differ in a sign are not the same one.
    #[pagetop::test]
    async fn suggested_values_are_grouped_without_case_or_accents() {
        let language = Locale::resolve("es-ES");
        let values = vec![
            ("planta baja".to_owned(), 1),
            ("Ático".to_owned(), 2),
            ("Planta baja".to_owned(), 3),
            ("Sótano".to_owned(), 1),
            ("PLANTA  BAJA".to_owned(), 1),
            ("atico".to_owned(), 1),
            ("  ".to_owned(), 4),
            ("Planta 1".to_owned(), 5),
            ("Planta -1".to_owned(), 1),
            ("planta -1".to_owned(), 1),
        ];
        assert_eq!(
            distinct_values(values, &language),
            ["Ático", "Planta -1", "Planta 1", "Planta baja", "Sótano"]
        );
    }
}
