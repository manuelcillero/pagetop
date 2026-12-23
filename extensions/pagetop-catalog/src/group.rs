use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use crate::catalog::Field;
use crate::record::FieldValue;

/// Grupo de columnas propias de un catálogo.
///
/// Sus columnas se piden y se comprueban juntas con un componente de otra extensión, como una
/// dirección (calle, país, código postal, municipio...) o una zona horaria con su lista propia. Se
/// añade con [`Catalog::with_group()`](crate::Catalog::with_group).
///
/// Las columnas del grupo son campos más del catálogo ([`fields()`](Self::fields)): se guardan,
/// se muestran en el listado, se exportan e importan en CSV y se registran en el historial como
/// cualquier otro. El grupo sólo cambia dos cosas:
///
/// - **El formulario**: en lugar de un campo por columna, se pinta el componente de
///   [`control()`](Self::control), que debe enviar cada columna con su nombre.
/// - **La comprobación**: al guardar (también al importar), [`check()`](Self::check) comprueba
///   los valores, con acceso a la base de datos si lo necesita, y puede normalizarlos antes de
///   guardarlos. Se llama antes de abrir la transacción de la escritura, así que puede leer con
///   `dbconn()` sin retener dos conexiones a la vez. Las comprobaciones de cada campo
///   (obligatorio, longitud...) siguen aplicándose antes, así que los campos del grupo suelen
///   declararse opcionales y sin límites propios, para que los mensajes no se repitan.
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
/// use pagetop_catalog::{Field, FieldGroup, FieldValue};
/// use pagetop_seaorm::db::*;
///
/// // Un color en hexadecimal, con un selector de color.
/// struct HexColor;
///
/// #[async_trait]
/// impl FieldGroup for HexColor {
///     fn fields(&self) -> Vec<Field> {
///         vec![Field::text("hex", Lc::n("Color"))]
///     }
///
///     fn control(&self, values: &[FieldValue], _previous: Option<&[FieldValue]>) -> Child {
///         let hex = values[0].as_text().unwrap_or("#000000").to_owned();
///         Child::with(Html::with(move |_| html! {
///             label { "Color " input type="color" name="hex" value=(hex); }
///         }))
///     }
///
///     async fn check(
///         &self,
///         values: &mut [FieldValue],
///         _previous: Option<&[FieldValue]>,
///     ) -> Result<Vec<Lc>, DbErr> {
///         match values[0].as_text() {
///             Some(hex) if hex.len() == 7 && hex.starts_with('#') => {
///                 values[0] = FieldValue::Text(Some(hex.to_lowercase()));
///                 Ok(Vec::new())
///             }
///             _ => Ok(vec![Lc::n("Choose a color.")]),
///         }
///     }
/// }
/// ```
#[async_trait]
pub trait FieldGroup: Send + Sync {
    /// Los campos del grupo, en el orden en que llegan a [`control()`](Self::control) y a
    /// [`check()`](Self::check). Cada uno necesita su columna en la tabla, como cualquier campo
    /// propio, y su etiqueta, que se usa en el listado, el historial y los mensajes de error. Su
    /// ayuda no se muestra: en el formulario, la pone el componente.
    fn fields(&self) -> Vec<Field>;

    /// El componente que pide los campos del grupo en el formulario, con los valores `values` (los
    /// guardados o los que envió el usuario), en el orden de [`fields()`](Self::fields). Va en el
    /// lugar del primero de ellos. `previous` son los guardados, sólo en el formulario que modifica
    /// un registro, como en [`check()`](Self::check): para lo que el grupo muestra sólo mientras
    /// se conserva lo guardado, como el aviso de un valor que ya no se puede elegir. Sin ellos es
    /// un alta o el registro en sólo lectura (al consultarlo o al confirmar una acción sobre él),
    /// donde queda desactivado, como el resto del formulario.
    fn control(&self, values: &[FieldValue], previous: Option<&[FieldValue]>) -> Child;

    /// Comprueba los valores del grupo antes de guardarlos y los normaliza si hace falta, en el
    /// orden de [`fields()`](Self::fields); `previous` son los guardados, al modificar un
    /// registro. Devuelve los mensajes para el usuario si no son válidos (ninguno si lo son), o
    /// el error de la base de datos si no se ha podido comprobar.
    async fn check(
        &self,
        values: &mut [FieldValue],
        previous: Option<&[FieldValue]>,
    ) -> Result<Vec<Lc>, DbErr>;
}
