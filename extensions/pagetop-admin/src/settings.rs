//! Almacén de configuración persistente basado en `settings`.
//!
//! Proporciona una API async para leer y escribir valores JSON en la tabla `settings`. Toda
//! escritura se hace en una transacción y se entrega en esa misma transacción a los auditores de la
//! aplicación (ver [`pagetop_seaorm::db::audit`]): cada valor que cambia es un cambio de la entidad
//! `settings`, identificado por su clave, con la acción `create`, `update` o `delete` y sus valores
//! anterior y nuevo en la columna `value` (`null` si no existía o se elimina).

use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value as Json;

use crate::entity::setting::{ActiveModel, Entity};
use crate::error::AdminError;

// **< API pública >********************************************************************************

/// Lee el valor de la clave `key`.
///
/// Si no existe o no se puede leer (por un error de la base de datos o porque no es un `T`),
/// devuelve el `Default` del tipo.
pub async fn get<T: DeserializeOwned + Default>(key: &str) -> T {
    get_async(key).await.unwrap_or_default()
}

/// Lee el valor de la clave `key`, o `default`.
///
/// Devuelve `default` si el valor no existe o no se puede leer, como [`get()`].
pub async fn get_or<T: DeserializeOwned>(key: &str, default: T) -> T {
    get_async(key).await.unwrap_or(default)
}

/// Escribe el valor de la clave `key`.
///
/// Lo escribe como cambio del usuario `user_id`: si la clave no existe se inserta, y si existe y el
/// valor cambia, se actualiza. Devuelve el error si no se puede guardar. Es [`set_all()`] con un
/// solo valor.
pub async fn set<T: Serialize>(
    key: &str,
    value: &T,
    user_id: Option<i32>,
) -> Result<(), AdminError> {
    let value = serde_json::to_value(value)?;
    set_all(vec![(key.to_owned(), value)], user_id).await?;
    Ok(())
}

/// Escribe varios valores en una sola transacción.
///
/// Escribe los pares `(clave, valor)` de `values` como cambios del usuario `user_id`, y se guardan
/// todos o ninguno. Sólo escribe los que cambian, y entrega esos cambios a los auditores (ver
/// [`pagetop_seaorm::db::audit`]) dentro de la misma transacción: si un auditor falla, no se guarda
/// nada. Devuelve cuántos valores han cambiado.
pub async fn set_all(
    values: Vec<(String, Json)>,
    user_id: Option<i32>,
) -> Result<usize, AdminError> {
    let txn = begin_write().await?;
    let mut changes = Vec::new();
    for (key, new) in values {
        let current = find_locked(&txn, &key).await?;
        let old = current.as_ref().map(stored_value).unwrap_or(Json::Null);
        if current.is_some() && old == new {
            continue;
        }
        let model = ActiveModel {
            key: ActiveValue::Set(key.clone()),
            value: ActiveValue::Set(serde_json::to_string(&new)?),
            updated_at: ActiveValue::Set(Utc::now()),
            updated_by: ActiveValue::Set(user_id),
        };
        let action = if current.is_some() {
            model.update(&txn).await?;
            audit::AuditAction::Update
        } else {
            model.insert(&txn).await?;
            audit::AuditAction::Create
        };
        changes.push(setting_change(key, action, old, new));
    }
    let count = changes.len();
    audit::deliver(&txn, user_id, changes).await?;
    txn.commit().await?;
    Ok(count)
}

/// Elimina el valor de la clave `key`.
///
/// Lo elimina como cambio del usuario `user_id` y entrega el cambio a los auditores en la misma
/// transacción. Si la clave no existe, no hace nada. Devuelve el error si no se puede eliminar.
pub async fn delete(key: &str, user_id: Option<i32>) -> Result<(), AdminError> {
    let txn = begin_write().await?;
    if let Some(current) = find_locked(&txn, key).await? {
        Entity::delete_by_id(key).exec(&txn).await?;
        let change = setting_change(
            key.to_owned(),
            audit::AuditAction::Delete,
            stored_value(&current),
            Json::Null,
        );
        audit::deliver(&txn, user_id, vec![change]).await?;
    }
    txn.commit().await?;
    Ok(())
}

// **< Implementación asíncrona >*******************************************************************

// La fila de `key`, bloqueada hasta el final de la transacción (`SELECT ... FOR UPDATE`; SQLite no
// bloquea filas, pero la transacción se ha abierto con `begin_write()`): dos cambios simultáneos
// del mismo valor no registran el mismo valor anterior.
async fn find_locked(
    txn: &DatabaseTransaction,
    key: &str,
) -> Result<Option<crate::entity::setting::Model>, DbErr> {
    Entity::find_by_id(key).lock_exclusive().one(txn).await
}

// El cambio del valor `key` para los auditores: un cambio de la columna `value` de la fila de
// `settings` que identifica su clave.
fn setting_change(key: String, action: audit::AuditAction, old: Json, new: Json) -> audit::Change {
    audit::Change::new("settings", key, action)
        .with_fields(vec![audit::FieldChange::new("value", old, new)])
}

// El valor guardado en una fila, o `null` si no es JSON válido.
fn stored_value(model: &crate::entity::setting::Model) -> Json {
    serde_json::from_str(&model.value).unwrap_or(Json::Null)
}

async fn get_async<T: DeserializeOwned>(key: &str) -> Option<T> {
    let model = Entity::find_by_id(key).one(dbconn()).await.ok().flatten()?;
    serde_json::from_str(&model.value).ok()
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
    /// Devuelve el nombre del campo (clave dentro del ámbito, p. ej. `"site_name"`).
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

/// Esquema de formulario de configuración: describe un grupo de ajustes en un ámbito.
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
