//! Capa de servicio para la administración de usuarios, roles y bloques de permisos.

pub(crate) mod bundle_admin;
pub(crate) mod grants;
pub(crate) mod role_admin;
pub(crate) mod user_admin;

use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use crate::error::AuthError;

// **< Listados de roles y de bloques >*************************************************************

/// Columna por la que se ordena el listado de roles o el de bloques de permisos.
#[derive(AutoDefault, Clone, Copy, Debug, PartialEq)]
pub(crate) enum SortField {
    #[default]
    DisplayOrder,
    MachineName,
    Label,
}

impl SortField {
    pub(crate) fn from_query(s: Option<&str>) -> Self {
        match s {
            Some("machine_name") => SortField::MachineName,
            Some("label") => SortField::Label,
            _ => SortField::DisplayOrder,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            SortField::DisplayOrder => "display_order",
            SortField::MachineName => "machine_name",
            SortField::Label => "label",
        }
    }
}

/// Orden y página del listado de roles o del de bloques de permisos.
pub(crate) struct PageParams {
    pub sort: SortField,
    pub dir: SortDir,
    pub page: u64,
    pub per_page: u64,
}

// Sentido del orden para SeaORM.
fn order(dir: SortDir) -> query::Order {
    if dir == SortDir::Desc {
        query::Order::Desc
    } else {
        query::Order::Asc
    }
}

// **< Nombre técnico, etiqueta y permisos >********************************************************

/// Longitud máxima, en caracteres, del nombre técnico de un rol o de un bloque, la de su columna.
/// `u16` porque también limita el campo del formulario (`maxlength`), igual que
/// [`LABEL_MAX_CHARS`].
pub(crate) const MACHINE_NAME_MAX_CHARS: u16 = 64;

/// Longitud máxima, en caracteres, de la etiqueta de un rol o de un bloque, la de su columna.
pub(crate) const LABEL_MAX_CHARS: u16 = 128;

// Sólo minúsculas ASCII, dígitos y guiones bajos (ver el texto de ayuda del formulario, clave
// `help-machine-name-immutable`); el nombre técnico es inmutable tras la creación.
fn is_valid_machine_name(name: &str) -> bool {
    (1..=usize::from(MACHINE_NAME_MAX_CHARS)).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

// Etiqueta sin espacios en los extremos; no puede quedar vacía ni superar la longitud máxima, o
// falla con el error que da `invalid` con esa longitud.
fn validate_label(label: &str, invalid: fn(usize) -> AuthError) -> Result<&str, AuthError> {
    let label = label.trim();
    let max = usize::from(LABEL_MAX_CHARS);
    if label.is_empty() || label.chars().count() > max {
        return Err(invalid(max));
    }
    Ok(label)
}

// Las claves de `keys` ordenadas y sin repetir (una repetida violaría la clave primaria), o
// `UnknownPermission` si alguna no está en el catálogo.
fn known_permission_keys(keys: &[String]) -> Result<Vec<String>, AuthError> {
    let registry = PermissionRegistry::global();
    if let Some(key) = keys.iter().find(|key| !registry.has_key(key)) {
        return Err(AuthError::UnknownPermission(key.clone()));
    }
    let mut keys = keys.to_vec();
    keys.sort_unstable();
    keys.dedup();
    Ok(keys)
}
