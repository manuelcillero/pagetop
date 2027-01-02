use pagetop::prelude::*;

use serde_json::Value as Json;

use crate::catalog::{Catalog, FieldKind};

// **< FieldValue >*********************************************************************************

/// Valor de una columna propia de un registro (ver [`Field`](crate::Field)).
#[derive(Clone, Debug, PartialEq)]
pub enum FieldValue {
    /// Texto, opción o texto de varias líneas; `None` si está vacío.
    Text(Option<String>),
    /// Sí o no.
    Bool(bool),
    /// Número entero o referencia a otro catálogo; `None` si está vacío.
    Int(Option<i32>),
    /// Número con decimales; `None` si está vacío.
    Decimal(Option<f64>),
    /// Opciones elegidas de un campo de varias opciones, en el orden de las opciones; vacía si no
    /// hay ninguna.
    List(Vec<String>),
    /// Fecha; `None` si está vacía.
    Date(Option<NaiveDate>),
}

impl FieldValue {
    /// El valor vacío de un campo del tipo `kind`.
    pub(crate) fn empty(kind: &FieldKind) -> Self {
        match kind {
            FieldKind::Text | FieldKind::TextArea | FieldKind::Choice(_) => Self::Text(None),
            FieldKind::Boolean => Self::Bool(false),
            FieldKind::Integer { .. } | FieldKind::Reference(_) => Self::Int(None),
            FieldKind::Decimal { .. } => Self::Decimal(None),
            FieldKind::Choices(_) => Self::List(Vec::new()),
            FieldKind::Date => Self::Date(None),
        }
    }

    /// Si está vacío.
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Text(None) | Self::Int(None) | Self::Decimal(None) | Self::Date(None) => true,
            Self::List(list) => list.is_empty(),
            _ => false,
        }
    }

    /// El texto, si es un texto con valor.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => text.as_deref(),
            _ => None,
        }
    }

    /// El número, si es un número o una referencia con valor.
    pub fn as_int(&self) -> Option<i32> {
        match self {
            Self::Int(n) => *n,
            _ => None,
        }
    }

    /// Las opciones elegidas, si es un campo de varias opciones (vacía si no lo es).
    pub fn as_list(&self) -> &[String] {
        match self {
            Self::List(list) => list,
            _ => &[],
        }
    }

    /// La fecha, si es una fecha con valor.
    pub fn as_date(&self) -> Option<NaiveDate> {
        match self {
            Self::Date(date) => *date,
            _ => None,
        }
    }

    /// El valor booleano; `false` si no es un campo booleano.
    pub fn as_bool(&self) -> bool {
        matches!(self, Self::Bool(true))
    }

    /// El valor en JSON, como se entrega a los auditores en un
    /// [`FieldChange`](pagetop_seaorm::db::audit::FieldChange).
    pub fn to_json(&self) -> Json {
        match self {
            Self::Text(text) => text.clone().map_or(Json::Null, Json::String),
            Self::Bool(b) => Json::Bool(*b),
            Self::Int(n) => n.map_or(Json::Null, |n| Json::Number(n.into())),
            Self::Decimal(n) => n
                .and_then(serde_json::Number::from_f64)
                .map_or(Json::Null, Json::Number),
            Self::List(list) if list.is_empty() => Json::Null,
            Self::List(list) => Json::Array(list.iter().cloned().map(Json::String).collect()),
            Self::Date(date) => date.map_or(Json::Null, |d| Json::String(d.to_string())),
        }
    }

    // Texto con el que se compara en el formulario y en el listado.
    pub(crate) fn to_form(&self) -> String {
        match self {
            Self::Text(text) => text.clone().unwrap_or_default(),
            Self::Bool(b) => b.to_string(),
            Self::Int(n) => n.map(|n| n.to_string()).unwrap_or_default(),
            Self::Decimal(n) => n.map(|n| n.to_string()).unwrap_or_default(),
            Self::List(list) => list.join(","),
            Self::Date(date) => date.map(|d| d.to_string()).unwrap_or_default(),
        }
    }
}

// **< Record >*************************************************************************************

/// Registro de un catálogo.
///
/// Reúne sus columnas comunes y los valores de sus columnas propias, en el orden de
/// [`Catalog::fields()`].
#[derive(AutoDefault, Clone, Debug, Getters)]
pub struct Record {
    /// Devuelve la clave técnica.
    #[getters(copy)]
    id: i32,
    /// Devuelve el código, único en el catálogo.
    code: String,
    /// Devuelve el nombre tal como está guardado; con traducciones, puede no estar en el idioma
    /// predeterminado (ver [`schema`](crate::schema)). Para mostrarlo, [`localized_name()`].
    ///
    /// [`localized_name()`]: Self::localized_name
    name: String,
    // Idioma del nombre, sólo si el catálogo admite traducciones; sin ellas, el nombre está en el
    // idioma predeterminado.
    #[getters(skip)]
    name_lang: Option<String>,
    /// Devuelve el nombre en los demás idiomas (`{"en-US": "Red"}`), si tiene.
    translations: Option<Json>,
    /// Devuelve el orden de presentación (menor = antes).
    #[getters(copy)]
    display_order: i32,
    /// Devuelve si está activo: uno inactivo no se ofrece para registros nuevos.
    #[getters(copy)]
    is_active: bool,
    /// Devuelve la versión del registro, que aumenta con cada cambio.
    #[getters(copy)]
    row_version: i32,
    /// Devuelve los valores de las columnas propias.
    values: Vec<FieldValue>,
}

impl Record {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        id: i32,
        code: String,
        name: String,
        name_lang: Option<String>,
        translations: Option<Json>,
        display_order: i32,
        is_active: bool,
        row_version: i32,
        values: Vec<FieldValue>,
    ) -> Self {
        Record {
            id,
            code,
            name,
            name_lang,
            translations,
            display_order,
            is_active,
            row_version,
            values,
        }
    }

    /// El valor de la columna propia `column` del catálogo `catalog`.
    pub fn value(&self, catalog: &Catalog, column: &str) -> Option<&FieldValue> {
        let index = catalog.fields().iter().position(|f| f.column() == column)?;
        self.values.get(index)
    }

    /// Si la columna propia `column`, de varias opciones, tiene elegida la opción `option`.
    pub fn has_choice(&self, catalog: &Catalog, column: &str, option: &str) -> bool {
        self.value(catalog, column)
            .is_some_and(|v| v.as_list().iter().any(|o| o == option))
    }

    /// El nombre en el idioma de `language` si tiene traducción a él; si no, el nombre.
    pub fn localized_name(&self, language: &impl LangId) -> &str {
        localized(&self.name, self.translations.as_ref(), language)
    }

    pub(crate) fn name_lang(&self) -> Option<&str> {
        self.name_lang.as_deref()
    }

    // El texto del nombre en el idioma `langid` (`"en-US"`), exacto, si lo tiene. `default` es el
    // idioma predeterminado, en el que está el nombre de un catálogo sin traducciones.
    pub(crate) fn name_in(&self, langid: &str, default: &str) -> Option<&str> {
        if self.name_lang.as_deref().unwrap_or(default) == langid {
            Some(&self.name)
        } else {
            translation(self.translations.as_ref(), langid)
        }
    }
}

/// El nombre `name` de un registro en el idioma de `language`.
///
/// Es [`Record::localized_name()`] para quien lee la tabla con su propia entidad: `name` es el
/// valor de la columna `name`, esté en el idioma que esté, y `translations`, el de `name_i18n`
/// (`{"en-US": "Other"}`). Busca primero por el identificador completo del idioma (`"en-US"`) y
/// luego sólo por el idioma (`"en"`). Si no encuentra la traducción, o está en blanco, devuelve
/// `name`.
///
/// ```rust
/// # use pagetop::prelude::*;
/// let translations = serde_json::json!({ "en-US": "Other" });
/// let name = pagetop_catalog::localized("Otro", Some(&translations), &Locale::resolve("en-US"));
/// assert_eq!(name, "Other");
/// ```
pub fn localized<'a>(
    name: &'a str,
    translations: Option<&'a Json>,
    language: &impl LangId,
) -> &'a str {
    if translations.is_none() {
        return name;
    }
    let langid = language.langid();
    translation(translations, &langid.to_string())
        .or_else(|| translation(translations, langid.language.as_str()))
        .unwrap_or(name)
}

// La traducción exacta al idioma `langid` (`"en-US"`, `"en"`), si la hay. Un texto en blanco no
// cuenta, como en el formulario.
pub(crate) fn translation<'a>(translations: Option<&'a Json>, langid: &str) -> Option<&'a str> {
    translations?
        .get(langid)?
        .as_str()
        .filter(|text| !text.trim().is_empty())
}
