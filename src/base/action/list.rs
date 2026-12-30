//! Acciones de los listados.
//!
//! Con [`TableDensityChanged`] una extensión se entera de que el usuario ha elegido otra densidad
//! en el selector de un [`ListView`](crate::base::component::ListView), por ejemplo para guardarla
//! en su cuenta.

use crate::base::component::table;
use crate::web::HttpRequest;

/// Tipo de función para reaccionar a la densidad que elige el usuario en el selector de un
/// listado.
///
/// Se invoca con la petición, de la que se obtiene el usuario, y la densidad elegida.
pub type FnActionTableDensityChanged = fn(request: &HttpRequest, density: table::Density);

mod table_density_changed;
pub use table_density_changed::*;
