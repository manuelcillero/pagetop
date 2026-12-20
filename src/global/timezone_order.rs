use crate::AutoDefault;

use serde::de::Error;
use serde::{Deserialize, Deserializer};

/// Criterios para ordenar las regiones de zonas horarias que se ofrecen para elegir.
///
/// Se obtiene de [`global::SETTINGS.app.timezone_order`] y determina el orden de los grupos de
/// [`datetime::Timezone::supported_by_region()`]. Es también el orden por defecto de
/// [`form::select::Timezone`], que puede cambiarse con `with_order()`. En todos los casos el grupo
/// `"Etc"` (`Etc/UTC`) va siempre al final.
///
/// [`global::SETTINGS.app.timezone_order`]: crate::global::AppSettings::timezone_order
/// [`datetime::Timezone::supported_by_region()`]: crate::datetime::Timezone::supported_by_region
/// [`form::select::Timezone`]: crate::base::component::form::select::Timezone
#[derive(AutoDefault, Clone, Copy, Debug, Eq, PartialEq)]
pub enum TimezoneOrder {
    /// Primero la región de la zona horaria del sitio y luego el resto, de la más cercana a la más
    /// lejana según su desfase horario. Es el comportamiento por defecto.
    #[default]
    Nearest,
    /// Por nombre de la región. [`form::select::Timezone`] las ordena por su nombre traducido al
    /// idioma de la página, sin distinguir mayúsculas ni acentos;
    /// `datetime::Timezone::supported_by_region()`, que no depende del idioma, por su nombre IANA.
    ///
    /// [`form::select::Timezone`]: crate::base::component::form::select::Timezone
    Alphabetical,
    /// En el orden en que se indican las regiones, en [`global::SETTINGS.app.timezone_regions`] o
    /// con `select::Timezone::with_regions()`; si no se indica ninguna región válida, por nombre,
    /// como `TimezoneOrder::Alphabetical`.
    ///
    /// [`global::SETTINGS.app.timezone_regions`]: crate::global::AppSettings::timezone_regions
    Listed,
}

impl<'de> Deserialize<'de> for TimezoneOrder {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        match raw.trim().to_ascii_lowercase().as_str() {
            "nearest" => Ok(Self::Nearest),
            "alphabetical" => Ok(Self::Alphabetical),
            "listed" => Ok(Self::Listed),
            _ => Err(D::Error::unknown_variant(
                &raw,
                &["Nearest", "Alphabetical", "Listed"],
            )),
        }
    }
}
