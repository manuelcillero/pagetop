use crate::AutoDefault;

use serde::de::Error;
use serde::{Deserialize, Deserializer};

/// Cómo atiende HTTPS el servidor web, sin *proxy* inverso.
///
/// El valor se obtiene de [`global::SETTINGS.server.tls.mode`](crate::global::TlsSettings::mode).
/// El valor configurado no distingue entre mayúsculas y minúsculas.
#[derive(AutoDefault, Clone, Copy, Debug, Eq, PartialEq)]
pub enum TlsMode {
    /// Sin HTTPS: el servidor atiende HTTP, solo o detrás de un *proxy* inverso que atiende el
    /// HTTPS. Es el valor por defecto (`"off"`).
    #[default]
    Off,
    /// Con el certificado y la clave de los archivos [`cert`](crate::global::TlsSettings::cert) y
    /// [`key`](crate::global::TlsSettings::key) (`"files"`).
    Files,
    /// Con un certificado autofirmado que genera PageTop (`"self-signed"`). Ver
    /// [`TlsSettings`](crate::global::TlsSettings).
    SelfSigned,
}

impl<'de> Deserialize<'de> for TlsMode {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" => Ok(Self::Off),
            "files" => Ok(Self::Files),
            "self-signed" => Ok(Self::SelfSigned),
            _ => Err(D::Error::unknown_variant(
                &raw,
                &["off", "files", "self-signed"],
            )),
        }
    }
}
