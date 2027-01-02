//! Columnas comunes de las tablas de los catálogos.
//!
//! Toda tabla de un catálogo tiene estas columnas, con estos nombres:
//!
//! | Columna         | Tipo                | Para qué                                                                                     |
//! |-----------------|---------------------|----------------------------------------------------------------------------------------------|
//! | `id`            | `INTEGER`           | Clave técnica, autoincremental.                                                              |
//! | `code`          | `VARCHAR(n)`, único | Código, visible para el usuario; no cambia una vez creado. Sólo si el catálogo tiene código. |
//! | `name`          | `VARCHAR(255)`      | Nombre; con traducciones, en el idioma de `name_lang`.                                       |
//! | `name_lang`     | `VARCHAR(35)`       | Idioma del nombre (`"es-ES"`), sólo si el catálogo admite traducciones.                      |
//! | `name_i18n`     | `JSON`, opcional    | Nombre en los demás idiomas (`{"en-US": "..."}`), sólo si el catálogo admite traducciones.   |
//! | `is_active`     | `BOOLEAN`           | Uno inactivo no se ofrece para registros nuevos, pero sigue valiendo en los que ya lo usan.  |
//! | `display_order` | `INTEGER`           | Orden de presentación (menor = antes).                                                       |
//! | `created_at`    | fecha y hora, UTC   | Alta.                                                                                        |
//! | `updated_at`    | fecha y hora, UTC   | Último cambio.                                                                               |
//! | `updated_by`    | `INTEGER`, opcional | Usuario del último cambio.                                                                   |
//! | `row_version`   | `INTEGER`           | Versión del registro: dos ediciones simultáneas no se pisan.                                 |
//!
//! [`catalog_table()`] las crea en la migración del catálogo, y las columnas propias se añaden a
//! continuación. `display_order` está también en un catálogo que no ordena sus registros a mano
//! (ver [`Catalog::with_display_order()`](crate::Catalog::with_display_order)). Las fechas son
//! `DATETIME` (sin zona horaria) en UTC, y no `TIMESTAMP`, que en MySQL termina en 2038.
//!
//! # Ejemplo
//!
//! ```rust,no_run
//! use pagetop_catalog::schema::{CommonColumns, catalog_table};
//! use pagetop_seaorm::migration::*;
//!
//! pub struct Migration;
//!
//! #[pagetop::async_trait]
//! impl MigrationTrait for Migration {
//!     async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
//!         manager
//!             .create_table(
//!                 catalog_table(Colors::Table, CommonColumns::default())
//!                     .col(string_len_null(Colors::Hex, 7))
//!                     .to_owned(),
//!             )
//!             .await
//!     }
//! }
//!
//! #[derive(DeriveIden)]
//! enum Colors {
//!     Table,
//!     Hex,
//! }
//! ```
//!
//! La columna `updated_by` no tiene clave foránea, porque no se sabe qué extensión gestiona los
//! usuarios; la aplicación puede añadirla en la misma migración.
//!
//! # El idioma del nombre
//!
//! Un registro se crea con el nombre en el idioma predeterminado de la aplicación, que queda en
//! `name_lang`, y sus traducciones a los demás idiomas en `name_i18n`:
//!
//! | `name`      | `name_lang` | `name_i18n`                 |
//! |-------------|-------------|-----------------------------|
//! | Refrigerado | `"es-ES"`   | `{"en-US": "Refrigerated"}` |
//!
//! Si el idioma predeterminado pasa a ser `"en-US"`, la extensión recoloca los textos al arrancar
//! la aplicación, sin anotarlo en el historial, porque el texto de cada idioma no cambia:
//!
//! | `name`       | `name_lang` | `name_i18n`                |
//! |--------------|-------------|----------------------------|
//! | Refrigerated | `"en-US"`   | `{"es-ES": "Refrigerado"}` |
//!
//! Así el listado ordena y busca por el nombre en el idioma predeterminado. Un registro sin texto
//! en ese idioma sigue en el suyo, y el formulario deja «Nombre» vacío, con una ayuda, hasta que lo
//! tenga; al guardarlo con él, se recoloca.
//!
//! Dos nombres distintos en un idioma pueden traducirse igual en otro («Diminuto» y «Minúsculo»,
//! los dos «Tiny»). Si recolocar un registro repetiría así un conjunto de
//! [`Catalog::with_unique()`](crate::Catalog::with_unique), ése sigue en su idioma (de dos que se
//! recolocan a la vez, el más reciente), con un aviso en las trazas, y su formulario lo señala como
//! repetido hasta que se cambie.
//!
//! Quien lee la tabla con su propia entidad muestra el nombre con
//! [`localized()`](crate::localized), que no necesita `name_lang`. Los datos iniciales de una
//! migración se escriben con [`name_values()`].

use pagetop::prelude::*;
use pagetop_seaorm::migration::{
    ColumnDef, Expr, IntoIden, SimpleExpr, Table, TableCreateStatement, boolean, date_time,
    integer, integer_null, json_binary_null, pk_auto, string_len, string_len_uniq,
};

use serde_json::{Map, Value as Json};

/// Longitud máxima del nombre de un registro.
pub const NAME_MAX_LEN: usize = 255;

// Nombres de las columnas comunes.
pub(crate) const ID: &str = "id";
pub(crate) const CODE: &str = "code";
pub(crate) const NAME: &str = "name";
pub(crate) const NAME_LANG: &str = "name_lang";
pub(crate) const NAME_I18N: &str = "name_i18n";
pub(crate) const IS_ACTIVE: &str = "is_active";
pub(crate) const DISPLAY_ORDER: &str = "display_order";
pub(crate) const CREATED_AT: &str = "created_at";
pub(crate) const UPDATED_AT: &str = "updated_at";
pub(crate) const UPDATED_BY: &str = "updated_by";
pub(crate) const ROW_VERSION: &str = "row_version";

// Longitud máxima del idioma del nombre (`"es-ES"`): la que RFC 5646 (BCP 47) recomienda admitir.
const NAME_LANG_MAX_LEN: u32 = 35;

/// Columnas comunes que varían de un catálogo a otro. Ver [`catalog_table()`].
#[derive(Clone, Copy, Debug)]
pub struct CommonColumns {
    /// Longitud máxima del código, o `None` si el catálogo no tiene código.
    pub code_max_len: Option<u32>,
    /// Si el nombre se traduce a otros idiomas (columnas `name_lang` y `name_i18n`).
    pub translations: bool,
}

impl Default for CommonColumns {
    /// Código de hasta 16 caracteres y sin traducciones.
    fn default() -> Self {
        CommonColumns {
            code_max_len: Some(16),
            translations: false,
        }
    }
}

/// Sentencia que crea la tabla `table` con las columnas comunes de un catálogo.
///
/// Se le añaden después las columnas propias (`.col(...)`) y, si hace falta, las claves foráneas y
/// los índices únicos de [`Catalog::with_unique()`](crate::Catalog::with_unique).
pub fn catalog_table(
    table: impl IntoIden + 'static,
    columns: CommonColumns,
) -> TableCreateStatement {
    let mut stmt = Table::create();
    stmt.table(table).col(pk_auto(ID));
    if let Some(len) = columns.code_max_len {
        stmt.col(string_len_uniq(CODE, len));
    }
    stmt.col(string_len(NAME, NAME_MAX_LEN as u32));
    if columns.translations {
        // Sin valor por defecto: el idioma del nombre lo escribe siempre quien lo guarda.
        stmt.col(string_len(NAME_LANG, NAME_LANG_MAX_LEN))
            .col(json_binary_null(NAME_I18N));
    }
    stmt.col(boolean(IS_ACTIVE).default(true))
        .col(integer(DISPLAY_ORDER).default(0))
        .col(date_time(CREATED_AT))
        .col(date_time(UPDATED_AT))
        .col(integer_null(UPDATED_BY))
        .col(row_version());
    stmt
}

/// Valores de las columnas `name`, `name_lang` y `name_i18n`, en ese orden, para los datos
/// iniciales de un catálogo con traducciones.
///
/// El nombre es el texto de `name` en el idioma predeterminado de la aplicación, y las
/// traducciones, el de cada uno de los demás idiomas, tal como los muestra la aplicación: un idioma
/// sin texto propio toma el del idioma de respaldo. Devuelve `None` si `name` no tiene texto ni en
/// el idioma predeterminado ni en el de respaldo.
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// use pagetop_catalog::schema::name_values;
/// use pagetop_seaorm::migration::*;
///
/// include_locales!(LOCALES_SHOP);
///
/// fn red(insert: &mut InsertStatement) -> Result<(), DbErr> {
///     let Some([name, name_lang, name_i18n]) = name_values(&t!("color-red")) else {
///         return Err(DbErr::Custom("no name for color-red".to_owned()));
///     };
///     insert.values_panic(["RED".into(), name, name_lang, name_i18n]);
///     Ok(())
/// }
/// # fn main() {}
/// ```
pub fn name_values(name: &Lc) -> Option<[SimpleExpr; 3]> {
    let default = Locale::default_langid();
    let text = name.get()?;
    let mut translations = Map::new();
    for (langid, _) in Locale::supported_languages() {
        if langid != default
            && let Some(text) = name.lookup(&Locale::Resolved(langid))
        {
            translations.insert(langid.to_string(), Json::String(text));
        }
    }
    let translations = (!translations.is_empty()).then_some(Json::Object(translations));
    Some([text.into(), default.to_string().into(), translations.into()])
}

fn row_version() -> ColumnDef {
    let mut col = integer(ROW_VERSION);
    col.default(Expr::val(1));
    col
}
