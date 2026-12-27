//! Ajustes de configuración de la extensión.
//!
//! Ejemplo:
//!
//! ```toml
//! [catalog]
//! list_page_size = 50
//! csv_separator  = ";"
//! ```
//!
//! Uso:
//!
//! ```rust,no_run
//! use pagetop_catalog::config;
//!
//! assert_eq!(config::SETTINGS.list_page_size, 25);
//! ```
//!
//! Todas las opciones, con su valor por defecto, se documentan en [`CatalogSettings`].
//!
//! Consulta [`pagetop::config`] para ver cómo PageTop lee los archivos de configuración y aplica
//! los valores a los ajustes.

use pagetop::prelude::*;

use serde::Deserialize;

/// Ajustes de la sección `[catalog]`, cargados al arrancar la aplicación.
pub static SETTINGS: LazySettings<CatalogSettings> = LazySettings::new();

/// Sección **`[catalog]`** de la configuración.
#[settings(section = "catalog")]
pub struct CatalogSettings {
    /// Registros por página en el listado de cada catálogo.
    #[default = 25]
    pub list_page_size: u64,
    /// Separador de los campos de los CSV que se exportan: `","` o `";"`, el que espera Excel con
    /// la configuración regional de muchos países (España, Francia, Alemania...). Al importar, el
    /// separador se detecta en la cabecera del archivo.
    pub csv_separator: CsvSeparator,
    /// Filas que admite como mucho un CSV importado de una vez.
    ///
    /// Sin contar la cabecera ni las filas sin texto.
    #[default = 5000]
    pub import_max_rows: usize,
    /// Tamaño máximo en bytes de un CSV importado (por defecto 4 MiB).
    ///
    /// Se comprueba al subirlo y al confirmarlo, porque las dos veces se lee entero en memoria.
    /// Cada salto de línea cuenta como un byte, sea `\n` o `\r\n`, porque el navegador los
    /// devuelve como `\r\n` al confirmar. Es independiente de
    /// [`max_body_size`](pagetop::global::ServerSettings::max_body_size), que limita todos los
    /// formularios, también los públicos, porque importar exige el permiso de gestión del
    /// catálogo. Con *0* no tiene límite propio.
    ///
    /// [`max_request_size`](pagetop::global::UploadSettings::max_request_size) limita además el
    /// envío entero, contado tal cual llega: con los demás campos y, al confirmar, con cada salto
    /// de línea del CSV como dos bytes. Conviene que sea al menos el doble (por defecto, 32 MiB);
    /// si no, un CSV que se acerque al límite puede no caber, sobre todo al confirmarlo. El
    /// formulario indica siempre el menor de los dos.
    #[default = 4_194_304]
    pub import_max_size: usize,
}

/// Separador de los campos de un CSV. Usado en [`CatalogSettings::csv_separator`].
#[derive(AutoDefault, Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
pub enum CsvSeparator {
    /// Coma.
    #[default]
    #[serde(rename = ",")]
    Comma,
    /// Punto y coma.
    #[serde(rename = ";")]
    Semicolon,
}

impl CsvSeparator {
    /// El carácter separador.
    pub const fn as_char(&self) -> char {
        match self {
            Self::Comma => ',',
            Self::Semicolon => ';',
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CatalogSettings, config};

    // `reference.toml` documents every option; with unknown keys rejected, loading it proves that
    // it only documents keys that exist, with values of the right type.
    const REFERENCE: &str = include_str!("../../../config/reference.toml");

    #[test]
    fn reference_toml_documents_only_existing_keys() {
        config::load_from_str::<CatalogSettings>(REFERENCE).unwrap();
    }
}
