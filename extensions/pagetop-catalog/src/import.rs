//! Lectura del envío de una importación.
//!
//! Un archivo se importa en dos pasos sin guardar nada en el servidor entre ellos, como el CSV de
//! un catálogo: se sube y se muestra lo que haría, y la confirmación lo devuelve en un campo oculto
//! del formulario. Los dos pasos lo envían como `multipart/form-data`, para que el campo de la
//! confirmación no crezca más al codificarlo, y [`read()`] lo lee entero en memoria, con un límite
//! para el archivo y otro para los demás campos.
//!
//! El navegador devuelve un campo que no es un archivo con cada salto de línea como `\r\n`, también
//! un `\r` suelto, así que [`file_size()`] cuenta cada salto como un byte, para que el archivo mida
//! lo mismo al subirlo y al confirmarlo; en memoria ocupa como mucho el doble. Por eso
//! [`max_request_size`](pagetop::global::UploadSettings::max_request_size), que limita el envío
//! entero contado tal cual llega, conviene que sea al menos el doble de lo que se admita.
//!
//! ```rust,no_run
//! use pagetop::prelude::*;
//! use pagetop_catalog::import;
//!
//! use std::collections::HashMap;
//!
//! async fn import_post(
//!     request: HttpRequest,
//!     multipart: web::Multipart,
//! ) -> Result<Response, ErrorPage> {
//!     // Como mucho 1 MiB (o `max_request_size`, si es menor), y 4 KiB entre los demás campos.
//!     let max = import::max_size(1024 * 1024);
//!     let mut fields = HashMap::new();
//!     let file = match import::read(multipart, "file", max, 4096, &mut fields).await {
//!         Ok(file) => file,
//!         Err(import::ReadError::TooLarge) => {
//!             // Volver a mostrar el formulario con el tamaño máximo. Los campos que van antes del
//!             // archivo en el formulario, como `fields.get("list")`, ya están leídos...
//!             # todo!()
//!         }
//!         Err(import::ReadError::Invalid) => return Err(ErrorPage::BadRequest(request)),
//!     };
//!     // Leer el texto de `file` y mostrar lo que haría...
//!     # todo!()
//! }
//! ```

use pagetop::prelude::*;

use std::collections::HashMap;

/// Tamaño máximo del archivo de una importación con el límite `limit`.
///
/// El menor entre `limit`, el ajuste de quien importa (como
/// [`import_max_size`](crate::config::CatalogSettings::import_max_size) en los catálogos), y
/// [`max_request_size`](pagetop::global::UploadSettings::max_request_size), que limita el envío
/// entero. Con *0*, uno de los dos no limita; sin ninguno, `None`.
pub fn max_size(limit: usize) -> Option<usize> {
    match (limit, global::SETTINGS.upload.max_request_size) {
        (0, 0) => None,
        (0, max) | (max, 0) => Some(max),
        (limit, request) => Some(limit.min(request)),
    }
}

/// Bytes que cuenta el tamaño de un archivo: todos menos el `\n` de cada `\r\n`.
///
/// Cada salto de línea cuenta uno, sea `\n`, `\r\n` o un `\r` suelto, como al devolverlo el
/// navegador en la confirmación. Sirve para contar otra vez un archivo que se convierte antes de
/// mostrarlo, como uno en Windows-1252, que crece en UTF-8.
///
/// ```rust
/// use pagetop_catalog::import;
///
/// assert_eq!(import::file_size(b"a\nb\r\nc\r"), 6);
/// ```
pub fn file_size(bytes: &[u8]) -> usize {
    counted_size(bytes, &mut false)
}

// Los bytes de `chunk` que cuenta `file_size()`. Un `\r\n` puede llegar partido entre dos trozos
// del envío: `after_cr` dice si el anterior acababa en `\r`, y queda diciendo si acaba en él éste.
fn counted_size(chunk: &[u8], after_cr: &mut bool) -> usize {
    let mut size = 0;
    for &byte in chunk {
        if !(byte == b'\n' && *after_cr) {
            size += 1;
        }
        *after_cr = byte == b'\r';
    }
    size
}

/// Por qué no se puede leer el envío de una importación.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum ReadError {
    /// El archivo pasa del tamaño indicado, o el envío entero de
    /// [`max_request_size`](pagetop::global::UploadSettings::max_request_size).
    #[error("the file of the import, or the whole request, is too large")]
    TooLarge,
    /// El envío no se puede leer o no es el de una importación.
    ///
    /// Trae dos veces el archivo, o sus demás campos no son texto o pasan del tamaño indicado.
    #[error("the request is not a valid import")]
    Invalid,
}

// El error de leer el envío: pasa de `max_request_size` o no se puede leer.
fn read_error(err: web::multipart::MultipartError) -> ReadError {
    if err.status() == web::http::StatusCode::PAYLOAD_TOO_LARGE {
        ReadError::TooLarge
    } else {
        ReadError::Invalid
    }
}

/// Lee el envío `multipart` de una importación, con el archivo en el campo `file_field`.
///
/// Devuelve el archivo, vacío si no llega, y deja en `fields` los demás campos, como texto (si uno
/// se repite, con su último valor). Lo lee todo en memoria: el archivo, con `max_size` bytes como
/// mucho según [`file_size()`] (normalmente, los de [`max_size()`]; sin límite con `None`), y los
/// demás campos, con `max_fields` bytes entre todos, contando sus nombres.
///
/// Si se detiene, `fields` conserva los campos leídos antes, como
/// [`Read::read_to_end()`](std::io::Read::read_to_end) los bytes: uno que va antes del archivo en
/// el formulario llega también cuando el archivo es demasiado grande.
pub async fn read(
    mut multipart: web::Multipart,
    file_field: &str,
    max_size: Option<usize>,
    max_fields: usize,
    fields: &mut HashMap<String, String>,
) -> Result<Vec<u8>, ReadError> {
    let mut bytes = Vec::new();
    let mut has_file = false;
    let mut size = 0;
    let mut after_cr = false;
    let mut fields_left = max_fields;
    while let Some(mut field) = multipart.next_field().await.map_err(read_error)? {
        let name = field.name().unwrap_or_default().to_owned();
        if name == file_field {
            if has_file {
                return Err(ReadError::Invalid);
            }
            has_file = true;
            while let Some(chunk) = field.chunk().await.map_err(read_error)? {
                size += counted_size(&chunk, &mut after_cr);
                if max_size.is_some_and(|max| size > max) {
                    return Err(ReadError::TooLarge);
                }
                bytes.extend_from_slice(&chunk);
            }
        } else {
            fields_left = fields_left
                .checked_sub(name.len())
                .ok_or(ReadError::Invalid)?;
            let mut value = Vec::new();
            while let Some(chunk) = field.chunk().await.map_err(read_error)? {
                fields_left = fields_left
                    .checked_sub(chunk.len())
                    .ok_or(ReadError::Invalid)?;
                value.extend_from_slice(&chunk);
            }
            let value = String::from_utf8(value).map_err(|_| ReadError::Invalid)?;
            fields.insert(name, value);
        }
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::counted_size;

    // Each line break counts one byte, also a `\r\n` split between two chunks of the request.
    #[pagetop::test]
    async fn each_line_break_counts_one_byte() {
        let mut after_cr = false;
        assert_eq!(counted_size(b"a\nb\r\nc", &mut after_cr), 5);
        assert_eq!(counted_size(b"a\r", &mut after_cr), 2);
        assert_eq!(counted_size(b"\nb", &mut after_cr), 1);
        // A `\r` on its own counts, as the `\r\n` that the browser makes of it.
        assert_eq!(counted_size(b"a\rb\r", &mut after_cr), 4);
        assert!(after_cr);
    }
}
