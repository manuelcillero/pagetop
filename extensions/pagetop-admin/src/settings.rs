//! Almacén de configuración persistente basado en `settings`.
//!
//! Proporciona una API async para leer y escribir valores JSON en la tabla `settings`. Toda
//! escritura se hace en una transacción y se entrega a los registradores declarados con
//! [`DeclareSettingsRecorders`](crate::action::DeclareSettingsRecorders), en esa misma
//! transacción.

use pagetop::prelude::*;
use pagetop_seaorm::db::{
    ActiveModelTrait, ActiveValue, ColumnTrait, DatabaseTransaction, DbErr, EntityTrait,
    QueryFilter, QuerySelect, TransactionTrait, dbconn,
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value as Json;

use crate::action::recorders;
use crate::entity::setting::{ActiveModel, Column, Entity};
use crate::error::AdminError;

// **< API pública >********************************************************************************

/// Lee un valor persistido, devolviendo el `Default` del tipo si no existe.
pub async fn get<T: DeserializeOwned + Default>(key: &str) -> T {
    get_async(key).await.unwrap_or_default()
}

/// Lee un valor persistido, devolviendo `default` si no existe o hay error.
pub async fn get_or<T: DeserializeOwned>(key: &str, default: T) -> T {
    get_async(key).await.unwrap_or(default)
}

/// Escribe un valor en la tabla `settings`, del ámbito `scope`, como cambio del usuario `user_id`.
///
/// Si la clave no existe se inserta; si existe y el valor cambia, se actualiza. Devuelve el error
/// si no se puede guardar. Es [`set_all()`] con un solo valor.
pub async fn set<T: Serialize>(
    key: &str,
    value: &T,
    scope: &str,
    user_id: Option<i32>,
) -> Result<(), AdminError> {
    let value = serde_json::to_value(value)?;
    set_all(scope, user_id, vec![(key.to_owned(), value)]).await?;
    Ok(())
}

/// Escribe varios valores del ámbito `scope` en una sola transacción: se guardan todos o ninguno.
///
/// Sólo escribe los que cambian, y entrega esos cambios a los registradores (ver
/// [`SettingsRecorder`]) dentro de la misma transacción: si un registrador falla, no se guarda
/// nada. Devuelve cuántos valores han cambiado.
pub async fn set_all(
    scope: &str,
    user_id: Option<i32>,
    values: Vec<(String, Json)>,
) -> Result<usize, AdminError> {
    let txn = dbconn().begin().await?;
    let mut changes = Vec::new();
    for (key, new) in values {
        let current = find_locked(&txn, &key).await?;
        let old = current.as_ref().map(stored_value).unwrap_or(Json::Null);
        if current.is_some() && old == new {
            continue;
        }
        let model = ActiveModel {
            key: ActiveValue::Set(key.clone()),
            scope: ActiveValue::Set(scope.to_owned()),
            value: ActiveValue::Set(serde_json::to_string(&new)?),
            updated_at: ActiveValue::Set(Utc::now()),
            updated_by: ActiveValue::Set(user_id),
        };
        if current.is_some() {
            model.update(&txn).await?;
        } else {
            model.insert(&txn).await?;
        }
        changes.push(SettingChange { key, old, new });
    }
    let count = changes.len();
    record(&txn, scope, user_id, changes).await?;
    txn.commit().await?;
    Ok(count)
}

/// Elimina una entrada de `settings` por clave, como cambio del usuario `user_id`, y entrega el
/// cambio a los registradores. Devuelve el error si no se puede eliminar.
pub async fn delete(key: &str, user_id: Option<i32>) -> Result<(), AdminError> {
    let txn = dbconn().begin().await?;
    if let Some(current) = find_locked(&txn, key).await? {
        Entity::delete_by_id(key).exec(&txn).await?;
        let change = SettingChange {
            key: key.to_owned(),
            old: stored_value(&current),
            new: Json::Null,
        };
        record(&txn, &current.scope, user_id, vec![change]).await?;
    }
    txn.commit().await?;
    Ok(())
}

/// Devuelve todos los pares `(key, value_json)` de un `scope` dado.
pub async fn list_scope(scope: &str) -> Vec<(String, String)> {
    list_scope_async(scope).await.unwrap_or_default()
}

// **< Registro de los cambios >********************************************************************

/// Un valor que cambia: su clave y sus valores anterior y nuevo, en JSON (`null` si no existía o
/// se elimina). Ver [`SettingsRecorder`].
#[derive(Clone, Debug, PartialEq)]
pub struct SettingChange {
    /// Clave completa (`"{scope}.{campo}"`).
    pub key: String,
    /// Valor anterior.
    pub old: Json,
    /// Valor nuevo.
    pub new: Json,
}

/// Los cambios de una misma operación, hechos por el mismo usuario en el mismo ámbito y en la misma
/// transacción. Ver [`SettingsRecorder`].
#[derive(Debug)]
pub struct SettingChangeSet<'a> {
    /// Ámbito de los valores.
    pub scope: &'a str,
    /// Usuario que hace los cambios (`None` si no hay ninguno identificado).
    pub user_id: Option<i32>,
    /// Los cambios, en el orden en que se hacen.
    pub changes: Vec<SettingChange>,
}

/// Registra los cambios de los ajustes, normalmente en una pista de auditoría de la aplicación.
///
/// `pagetop-admin` no guarda por sí mismo quién cambió qué: cada escritura ([`set_all()`],
/// [`set()`], [`delete()`] y el envío de un formulario de ajustes) se entrega a los registradores
/// declarados con [`DeclareSettingsRecorders`](crate::action::DeclareSettingsRecorders), **dentro
/// de la misma transacción** que el cambio. Si un registrador falla, el cambio se deshace: no hay
/// cambios sin registrar.
#[async_trait]
pub trait SettingsRecorder: Send + Sync {
    /// Registra los cambios de una operación en la transacción `txn`.
    async fn record(
        &self,
        txn: &DatabaseTransaction,
        changes: &SettingChangeSet<'_>,
    ) -> Result<(), DbErr>;
}

// Entrega los cambios de una operación a los registradores, en su transacción.
async fn record(
    txn: &DatabaseTransaction,
    scope: &str,
    user_id: Option<i32>,
    changes: Vec<SettingChange>,
) -> Result<(), DbErr> {
    if changes.is_empty() {
        return Ok(());
    }
    let set = SettingChangeSet {
        scope,
        user_id,
        changes,
    };
    for recorder in recorders() {
        recorder.record(txn, &set).await?;
    }
    Ok(())
}

// **< Implementación asíncrona >*******************************************************************

// La fila de `key`, bloqueada hasta el final de la transacción (`SELECT ... FOR UPDATE`; SQLite no
// bloquea filas, pero serializa las escrituras): dos cambios simultáneos del mismo valor no
// registran el mismo valor anterior.
async fn find_locked(
    txn: &DatabaseTransaction,
    key: &str,
) -> Result<Option<crate::entity::setting::Model>, DbErr> {
    Entity::find_by_id(key).lock_exclusive().one(txn).await
}

// El valor guardado en una fila, o `null` si no es JSON válido.
fn stored_value(model: &crate::entity::setting::Model) -> Json {
    serde_json::from_str(&model.value).unwrap_or(Json::Null)
}

async fn get_async<T: DeserializeOwned>(key: &str) -> Result<T, AdminError> {
    let model = Entity::find_by_id(key)
        .one(dbconn())
        .await?
        .ok_or_else(|| AdminError::NotFound(key.to_owned()))?;
    Ok(serde_json::from_str(&model.value)?)
}

async fn list_scope_async(scope: &str) -> Result<Vec<(String, String)>, AdminError> {
    let rows = Entity::find()
        .filter(Column::Scope.eq(scope))
        .all(dbconn())
        .await?;
    Ok(rows.into_iter().map(|m| (m.key, m.value)).collect())
}

// **< Tipos de esquema >***************************************************************************

/// Tipo de campo de configuración para un [`SettingsSchema`].
#[derive(Clone, Debug)]
pub enum SettingFieldType {
    /// Texto libre con longitud máxima opcional.
    Text { max_length: Option<usize> },
    /// Número (entero o decimal).
    Number { min: Option<f64>, max: Option<f64> },
    /// Casilla de verificación (booleano).
    Boolean,
    /// Lista de opciones `(valor, etiqueta)`.
    Select { options: Vec<(String, Lc)> },
}

/// Definición de un campo dentro de un [`SettingsSchema`].
#[derive(Clone, Debug, Getters)]
pub struct SettingField {
    /// Devuelve el nombre del campo (clave dentro del scope, p. ej. `"site_name"`).
    name: String,
    /// Devuelve la etiqueta visible en el formulario.
    label: Lc,
    /// Devuelve el tipo de campo.
    field_type: SettingFieldType,
    /// Devuelve si el campo es obligatorio.
    required: bool,
    /// Devuelve el texto de ayuda bajo el campo, o [`Lc::none()`] si no tiene.
    help: Lc,
    /// Devuelve el valor por defecto, como texto, igual que guarda el formulario los valores.
    default_value: Option<String>,
}

#[builder_impl]
impl SettingField {
    /// Crea un campo de texto con nombre y etiqueta.
    pub fn text(name: impl Into<String>, label: Lc) -> Self {
        SettingField {
            name: name.into(),
            label,
            field_type: SettingFieldType::Text { max_length: None },
            required: false,
            help: Lc::none(),
            default_value: None,
        }
    }

    /// Crea un campo numérico con nombre y etiqueta.
    pub fn number(name: impl Into<String>, label: Lc) -> Self {
        SettingField {
            name: name.into(),
            label,
            field_type: SettingFieldType::Number {
                min: None,
                max: None,
            },
            required: false,
            help: Lc::none(),
            default_value: None,
        }
    }

    /// Crea un campo booleano con nombre y etiqueta.
    pub fn boolean(name: impl Into<String>, label: Lc) -> Self {
        SettingField {
            name: name.into(),
            label,
            field_type: SettingFieldType::Boolean,
            required: false,
            help: Lc::none(),
            default_value: None,
        }
    }

    /// Crea un campo de selección con nombre, etiqueta y opciones.
    pub fn select(name: impl Into<String>, label: Lc, options: Vec<(String, Lc)>) -> Self {
        SettingField {
            name: name.into(),
            label,
            field_type: SettingFieldType::Select { options },
            required: false,
            help: Lc::none(),
            default_value: None,
        }
    }

    /// Establece si el campo es obligatorio.
    pub fn with_required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Establece la longitud máxima, en caracteres, de un campo de texto. No afecta a los demás.
    pub fn with_max_length(mut self, max: impl Into<Option<usize>>) -> Self {
        if let SettingFieldType::Text { max_length } = &mut self.field_type {
            *max_length = max.into();
        }
        self
    }

    /// Establece el mínimo y el máximo de un campo numérico, o `None` para dejarlo sin límite. No
    /// afecta a los demás.
    pub fn with_range(mut self, min: impl Into<Option<f64>>, max: impl Into<Option<f64>>) -> Self {
        let (min, max) = (min.into(), max.into());
        if let (Some(lo), Some(hi)) = (min, max) {
            debug_assert!(lo <= hi, "with_range() expects min <= max, got {lo} > {hi}");
        }
        if let SettingFieldType::Number { min: lo, max: hi } = &mut self.field_type {
            *lo = min;
            *hi = max;
        }
        self
    }

    /// Añade texto de ayuda bajo el campo.
    pub fn with_help(mut self, help: Lc) -> Self {
        self.help = help;
        self
    }

    /// Si `value`, tal como lo envía el formulario, es un valor válido del campo: un texto dentro
    /// de su longitud máxima, un número dentro de su rango, `"true"` o `"false"` en una casilla, o
    /// una de las opciones de un campo de selección. Un valor vacío sólo es válido si el campo no
    /// es obligatorio, y en las casillas, que nunca llegan vacías, no lo es.
    pub fn accepts(&self, value: &str) -> bool {
        if value.trim().is_empty() {
            return !self.required && !matches!(self.field_type, SettingFieldType::Boolean);
        }
        match &self.field_type {
            SettingFieldType::Text { max_length } => {
                max_length.is_none_or(|max| value.chars().count() <= max)
            }
            SettingFieldType::Number { min, max } => value.trim().parse::<f64>().is_ok_and(|n| {
                n.is_finite() && min.is_none_or(|min| n >= min) && max.is_none_or(|max| n <= max)
            }),
            SettingFieldType::Boolean => value == "true" || value == "false",
            SettingFieldType::Select { options } => options.iter().any(|(v, _)| v == value),
        }
    }

    /// Establece el valor por defecto, el que muestra el formulario mientras no se guarde otro.
    ///
    /// Se guarda como texto, igual que los valores que envía el formulario: un número o un
    /// booleano, con su forma habitual (`42`, `true`), y una cadena, tal cual, sin comillas.
    pub fn with_default<T: Serialize>(mut self, value: &T) -> Self {
        self.default_value = serde_json::to_value(value).ok().map(|value| match value {
            serde_json::Value::String(text) => text,
            other => other.to_string(),
        });
        self
    }
}

/// Esquema de formulario de configuración: describe un grupo de ajustes en un scope.
#[derive(Clone, Debug, Getters)]
pub struct SettingsSchema {
    /// Devuelve el identificador del grupo (prefijo de las claves en `settings`).
    scope: String,
    /// Devuelve los campos del formulario en orden de presentación.
    fields: Vec<SettingField>,
}

#[builder_impl]
impl SettingsSchema {
    /// Crea un nuevo esquema vacío para el `scope` dado.
    pub fn new(scope: impl Into<String>) -> Self {
        SettingsSchema {
            scope: scope.into(),
            fields: Vec::new(),
        }
    }

    /// Añade un campo al esquema.
    pub fn with_field(mut self, field: SettingField) -> Self {
        self.fields.push(field);
        self
    }

    /// Devuelve la clave completa de un campo: `"{scope}.{field_name}"`.
    pub fn key_for(&self, field_name: &str) -> String {
        util::join!(&self.scope, ".", field_name)
    }
}
