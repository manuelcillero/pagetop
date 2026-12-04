//! Errores al guardar o eliminar los ajustes de la base de datos.

use pagetop_seaorm::db::*;

use thiserror::Error;

/// Errores al guardar o eliminar ajustes.
///
/// Los devuelven [`settings::set()`](crate::settings::set),
/// [`settings::set_all()`](crate::settings::set_all) y
/// [`settings::delete()`](crate::settings::delete). El mensaje de cada error (`Display`) está en
/// inglés, para las trazas.
#[derive(Debug, Error)]
pub enum AdminError {
    /// Error de la base de datos, también el de un auditor que no puede guardar el cambio. La
    /// escritura se deshace entera.
    #[error("settings DB error: {0}")]
    DbError(#[from] DbErr),

    /// Un valor no se puede convertir a JSON para guardarlo.
    #[error("settings serialization error: {0}")]
    SerializeError(#[from] serde_json::Error),
}
