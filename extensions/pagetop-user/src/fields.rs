//! Campos de otras extensiones en el formulario de alta y edición de un rol o de una cuenta.
//!
//! Una extensión que guarda sus propios datos sobre cada rol o cada cuenta, en una tabla propia con
//! clave ajena al registro y borrado en cascada (así se borran con él; el borrado de un rol audita
//! lo que tenían, y las cuentas no se borran, se bloquean), puede pedirlos en el mismo formulario
//! del panel con el que se crea y se edita, y guardarlos en la misma transacción: el registro nace
//! con sus datos, y un fallo no deja nada a medias. Es lo que hacen los *inlines* del admin de
//! Django o los campos que otro módulo añade a una entidad en Drupal.
//!
//! La extensión implementa [`RecordFields<R>`] para las fichas de tipo `R` y lo declara con
//! [`DeclareRecordFields<R>`]: los roles son [`RoleRecord`](crate::actions::RoleRecord) y las
//! cuentas, [`UserRecord`](crate::actions::UserRecord). En cada formulario:
//!
//! 1. Su [control](RecordFields::control) se pinta dentro del `<form>`, tras los campos propios,
//!    con los valores guardados ([`load()`](RecordFields::load)) o, tras un error, con los
//!    enviados.
//! 2. Al enviarlo, se [comprueban](RecordFields::check) los valores de todas las extensiones antes
//!    de escribir nada. Si alguna no los acepta, el formulario vuelve con todos sus mensajes, sin
//!    intentar guardarlo (si alguna no ha podido comprobarlos, sólo con el mensaje genérico); los
//!    errores del propio registro (un nombre ya usado) se ven al enviarlo de nuevo.
//! 3. Se [guardan](RecordFields::save) en la transacción que escribe el registro, con su fila ya
//!    bloqueada y escrita (en un alta, recién creada).
//!
//! Sus columnas se auditan como del propio registro ([`columns()`](RecordFields::columns)): se leen
//! antes y después de cada escritura que se audita, también las que no pasan por el formulario (los
//! permisos de un rol, o el estado o la contraseña de una cuenta). La consulta del registro en el
//! panel y su historial las muestran con su nombre ([`column_label()`](RecordFields::column_label))
//! a quien puede verlos, tenga o no el permiso de los campos.
//!
//! # Nombres
//!
//! Cada extensión pone un prefijo propio, terminado en punto, a los nombres de sus campos y de sus
//! columnas (`approval.max_amount`), para no confundirse con los de la ficha ni con los de otras
//! extensiones. Los valores enviados con un nombre con punto llegan juntos a todas, por su nombre;
//! el resto del formulario no. Sin corchetes: según el cliente llegarían tal cual o se leerían como
//! datos anidados, y entonces se rechaza el envío o, con `[]`, sólo llega el último valor. Cada
//! campo lleva un solo valor (si se repite, vale el último); para elegir varias opciones, una
//! casilla con nombre propio por opción (`approval.region.north`).
//!
//! Una casilla sin marcar no se envía, igual que un campo que no está en el formulario. Si la
//! extensión deja como estaba lo que no llega (ver [`check()`](RecordFields::check)), pone delante
//! de la casilla un [`form::Hidden`] con el mismo nombre y el valor de sin marcar: como vale el
//! último, llega el de la casilla si está marcada, y el del oculto si no (lo que hace Rails).
//!
//! # Permisos
//!
//! El formulario ya exige el permiso de su pantalla: `user:admin_roles` el de un rol y
//! `user:admin_users` el de una cuenta. Una extensión puede exigir además un permiso propio
//! ([`permission()`](RecordFields::permission)): sin él, sus campos ni se pintan en el formulario,
//! ni se comprueban, ni se guardan, y lo que llegue con sus nombres se ignora. Debe exigirlo si sus
//! datos dan poder (un importe que aprobar, un nivel que permite saltarse un bloqueo): quien tiene
//! `user:admin_roles` puede editar cualquier rol que no sea de sistema, y quien tiene
//! `user:admin_users`, cualquier cuenta que no sea de administrador; en los dos casos, también los
//! suyos. El permiso protege los datos de cada registro, no a quién se asigna un rol: quien tiene
//! `user:admin_users` puede asignar cualquier rol, también a su propia cuenta. Así que, frente a
//! quien tiene `user:admin_users`, el permiso propio separa funciones, pero no es una barrera:
//! puede darse un rol que lo incluya y cambiar después los campos (con un auditor, los dos pasos
//! quedan registrados). Tampoco oculta sus columnas, que la consulta y el historial muestran a
//! quien puede verlos.
//!
//! Sólo se piden en el panel. Los roles de sistema («anonymous» y «authenticated») no se editan,
//! así que estos campos no se piden para ellos (su consulta sí muestra sus columnas). El usuario no
//! los ve al editar su propio perfil, ni al registrarse. Un registro sin datos de la extensión
//! (creado por quien no tiene su permiso, antes de instalarla, al registrarse el usuario o por un
//! proveedor de autenticación) tiene el significado por defecto, que debe ser el de menos
//! privilegio.
//!
//! # Ejemplo
//!
//! El importe máximo de un pedido que pueden aprobar los usuarios de cada rol, guardado en la tabla
//! `approval_limits` de la aplicación (ver «Roles de una cuenta» en la documentación de la
//! extensión). Sin fila, el rol no aprueba pedidos. Como el importe da poder, lo cambia sólo quien
//! tiene un permiso propio, y una petición que no lo envía lo deja como estaba:
//!
//! ```rust,no_run
//! use pagetop::prelude::*;
//! use pagetop_seaorm::db::*;
//! use pagetop_user::actions::RoleRecord;
//! use pagetop_user::fields::{DeclareRecordFields, RecordFields, RecordFieldsBag};
//!
//! use serde_json::Value as Json;
//!
//! use std::collections::HashMap;
//!
//! const MAX_AMOUNT: &str = "approval.max_amount";
//!
//! # #[derive(Clone, Copy, Debug)]
//! # enum ApprovalPermission { SetLimits }
//! # impl Permission for ApprovalPermission {
//! #     fn key(&self) -> CowStr { "approval:set_limits".into() }
//! #     fn label(&self) -> Lc { Lc::n("Set the approval limits") }
//! #     fn group(&self) -> &'static str { "approval" }
//! #     fn group_label(&self) -> Lc { Lc::n("Approval") }
//! # }
//! struct ApprovalLimit;
//!
//! #[async_trait]
//! impl RecordFields<RoleRecord> for ApprovalLimit {
//!     fn permission(&self) -> Option<PermissionRef> {
//!         Some(&ApprovalPermission::SetLimits)
//!     }
//!
//!     async fn load(
//!         &self,
//!         role: &RoleRecord,
//!         values: &mut HashMap<String, String>,
//!     ) -> Result<(), DbErr> {
//!         // Lee con `dbconn()` el importe del rol `role.id()`, si lo tiene...
//!         let amount: Option<u64> = None;
//!         if let Some(amount) = amount {
//!             values.insert(MAX_AMOUNT.to_owned(), amount.to_string());
//!         }
//!         Ok(())
//!     }
//!
//!     fn control(&self, values: &HashMap<String, String>) -> Child {
//!         let amount = values.get(MAX_AMOUNT).and_then(|value| value.parse().ok());
//!         Child::with(
//!             form::Number::new()
//!                 .with_name(MAX_AMOUNT)
//!                 .with_label(Lc::n("Maximum amount to approve"))
//!                 .with_value(amount),
//!         )
//!     }
//!
//!     async fn check(
//!         &self,
//!         values: &mut HashMap<String, String>,
//!         _role: Option<&RoleRecord>,
//!     ) -> Result<Vec<Lc>, DbErr> {
//!         let Some(amount) = values.get(MAX_AMOUNT).map(|value| value.trim().to_owned()) else {
//!             return Ok(Vec::new());
//!         };
//!         if !amount.is_empty() && amount.parse::<u64>().is_err() {
//!             return Ok(vec![Lc::n("The maximum amount must be a whole number.")]);
//!         }
//!         values.insert(MAX_AMOUNT.to_owned(), amount);
//!         Ok(Vec::new())
//!     }
//!
//!     async fn save(
//!         &self,
//!         _txn: &DatabaseTransaction,
//!         _role: &RoleRecord,
//!         _values: &HashMap<String, String>,
//!     ) -> Result<(), DbErr> {
//!         // Si se ha enviado, guarda con `txn` el importe del rol, o borra su fila si está
//!         // vacío...
//!         Ok(())
//!     }
//!
//!     async fn columns(
//!         &self,
//!         _txn: &DatabaseTransaction,
//!         _role: &RoleRecord,
//!     ) -> Result<Vec<(&'static str, Json)>, DbErr> {
//!         // Lee con `txn` el importe del rol, si lo tiene...
//!         let amount: Option<u64> = None;
//!         Ok(vec![(MAX_AMOUNT, Json::from(amount))])
//!     }
//!
//!     fn column_label(&self, column: &str) -> Option<Lc> {
//!         (column == MAX_AMOUNT).then(|| Lc::n("Maximum amount to approve"))
//!     }
//! }
//!
//! fn declare_role_fields(bag: &mut RecordFieldsBag<RoleRecord>) {
//!     bag.add(&ApprovalLimit);
//! }
//!
//! // En Extension::actions(), además de declarar el permiso con `DeclarePermissions`:
//! // actions![DeclareRecordFields::<RoleRecord>::new(declare_role_fields)]
//! ```

use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use serde_json::Value as Json;

use std::collections::HashMap;

// **< RecordFields >*******************************************************************************

/// Campos de otra extensión en el formulario de alta y edición de las fichas de tipo `R`. Ver el
/// [módulo](self).
///
/// Los métodos que leen o comprueban fuera de la transacción usan `dbconn()`; los que reciben `txn`
/// leen o escriben siempre con ella. Un error de la base de datos en [`load()`](Self::load) impide
/// editar la ficha; en [`check()`](Self::check), guardarla (el formulario vuelve con el mensaje
/// genérico); y en [`save()`](Self::save) o [`columns()`](Self::columns), deshace todo lo escrito.
/// Las columnas se leen en cada escritura que se audita y en la consulta, así que si fallan no se
/// puede cambiar ni consultar la ficha, aunque quien lo intenta no tenga el
/// [permiso](Self::permission) de estos campos: en un rol, tampoco cambiar sus permisos ni
/// borrarlo; en una cuenta, nada que la cambie, tampoco lo que hace su dueño (su contraseña, su
/// email) ni lo que actualiza un proveedor al iniciar sesión.
#[async_trait]
pub trait RecordFields<R: Sync>: Send + Sync {
    /// Permiso que exigen estos campos, además del de la pantalla. Sin él, ni se pintan en el
    /// formulario, ni se comprueban, ni se guardan (ver [Permisos](self#permisos)); sus columnas se
    /// siguen viendo en la consulta y el historial. Por defecto, ninguno: si los datos dan poder,
    /// hay que exigir uno.
    fn permission(&self) -> Option<PermissionRef> {
        None
    }

    /// Añade a `values` los valores guardados de `record`, para editarlo. En un alta no se llama:
    /// el [control](Self::control) pinta entonces los de por defecto.
    async fn load(&self, record: &R, values: &mut HashMap<String, String>) -> Result<(), DbErr>;

    /// El componente con los campos, que se pinta dentro del formulario con `values`: sin los suyos
    /// en un alta, con los guardados al editar o con los enviados tras un error. Debe poner el
    /// prefijo propio a los nombres de sus campos (ver [Nombres](self#nombres)).
    fn control(&self, values: &HashMap<String, String>) -> Child;

    /// Comprueba los valores enviados y los normaliza en `values` si hace falta, antes de abrir la
    /// transacción (así que lo que dependa de otras filas puede cambiar antes de guardar: ver
    /// [`save()`](Self::save)). `record` es `None` en un alta; al editar, puede ser uno que después
    /// no se deja modificar (un rol de sistema, la cuenta de un administrador si quien la edita no
    /// lo es, o uno que ya no existe), y entonces no se guarda nada.
    /// Devuelve los mensajes para el usuario si no son válidos (ninguno si lo son). Un campo que la
    /// petición no envía no está en `values`: la extensión decide si es un error o si deja el valor
    /// guardado como estaba (lo prudente si da poder).
    async fn check(
        &self,
        values: &mut HashMap<String, String>,
        record: Option<&R>,
    ) -> Result<Vec<Lc>, DbErr>;

    /// Guarda los valores ya comprobados en la transacción `txn` que escribe el registro, con su
    /// fila ya bloqueada y escrita (en un alta, recién creada). Un error deshace todo, y el
    /// formulario vuelve con el mensaje genérico (el motivo queda en las trazas); por eso, lo que
    /// [`check()`](Self::check) comprobó con otras filas debe resistir aquí que hayan cambiado (un
    /// índice único, o repetir la comprobación). Si la extensión escribe estos datos también por
    /// otra vía, debe bloquear antes la fila del registro, o su cambio podría auditarse a nombre de
    /// quien edita el registro a la vez.
    async fn save(
        &self,
        txn: &DatabaseTransaction,
        record: &R,
        values: &HashMap<String, String>,
    ) -> Result<(), DbErr>;

    /// Las columnas que se auditan como del propio registro, con su nombre completo (con el
    /// prefijo) y su valor en `txn`: el de por defecto, o `null`, si no hay fila (una columna que
    /// falta se toma como `null`, pero sólo las que se devuelven se muestran en la consulta). Se
    /// leen antes y después de cada escritura que se audita, con la fila del registro ya
    /// bloqueada, aunque quien la hace no tenga el [permiso](Self::permission) de estos campos.
    /// También se muestran en la consulta del registro, con su [nombre](Self::column_label) y el
    /// valor como en su historial. Sólo lee, sin bloquear filas ni escribir: en la consulta, `txn`
    /// es de sólo lectura.
    ///
    /// Los valores se muestran tal cual a quien puede ver la ficha y llegan así a los auditores:
    /// nunca un secreto (un *hash*, un PIN, un *token*), que debe guardarse aparte, sin auditarse
    /// como columna. Cada columna sale de un solo campo: si dos devuelven la misma, el cambio de la
    /// segunda se pierde.
    async fn columns(
        &self,
        txn: &DatabaseTransaction,
        record: &R,
    ) -> Result<Vec<(&'static str, Json)>, DbErr>;

    /// El nombre visible de una de sus [columnas](Self::columns) en la consulta y el historial del
    /// registro, o `None` si no es suya. Por defecto, ninguno: se muestra el nombre de la columna.
    fn column_label(&self, column: &str) -> Option<Lc> {
        let _ = column;
        None
    }
}

// **< DeclareRecordFields >************************************************************************

/// Tipo de función que declara campos en un [`RecordFieldsBag<R>`].
pub type FnDeclareRecordFields<R> = fn(bag: &mut RecordFieldsBag<R>);

/// Campos declarados para las fichas de tipo `R`. Ver [`DeclareRecordFields`].
pub struct RecordFieldsBag<R: 'static> {
    fields: Vec<&'static dyn RecordFields<R>>,
}

impl<R: Sync + 'static> RecordFieldsBag<R> {
    /// Añade los campos de una extensión.
    pub fn add(&mut self, fields: &'static dyn RecordFields<R>) {
        self.fields.push(fields);
    }
}

/// Acción para declarar campos en el formulario de las fichas de tipo `R`. Ver [`RecordFields`].
///
/// Los campos se pintan en el orden de peso de las acciones (`with_weight()`, menor antes) y, a
/// igual peso, en el de registro.
pub struct DeclareRecordFields<R: 'static> {
    f: FnDeclareRecordFields<R>,
    weight: Weight,
}

impl<R: 'static> ActionDispatcher for DeclareRecordFields<R> {
    fn weight(&self) -> Weight {
        self.weight
    }
}

impl<R: 'static> DeclareRecordFields<R> {
    /// Registra una función que declara campos.
    pub fn new(f: FnDeclareRecordFields<R>) -> Self {
        DeclareRecordFields { f, weight: 0 }
    }

    /// Opcional. Las acciones de menor peso se aplican antes. Se pueden usar valores negativos.
    pub fn with_weight(mut self, value: Weight) -> Self {
        self.weight = value;
        self
    }
}

// Todos los campos declarados para las fichas de tipo `R`. Se reúnen en cada uso, sin guardarlos:
// sólo los usan los formularios del panel y las escrituras que se auditan, y un `static` no puede
// ser genérico.
fn declared<R: Sync + 'static>() -> Vec<&'static dyn RecordFields<R>> {
    let mut bag = RecordFieldsBag { fields: Vec::new() };
    dispatch_actions(|action: &DeclareRecordFields<R>| (action.f)(&mut bag));
    bag.fields
}

// **< FormFields >*********************************************************************************

/// Los campos de otras extensiones que puede editar quien hace la petición en un formulario de
/// fichas de tipo `R`, con sus valores: ninguno en un alta, los guardados al editar o los enviados.
///
/// Se clona para llevarlo a la transacción que escribe la ficha, que no admite préstamos.
#[derive(Clone)]
pub(crate) struct FormFields<R: 'static> {
    fields: Vec<&'static dyn RecordFields<R>>,
    values: HashMap<String, String>,
}

impl<R: Sync + 'static> FormFields<R> {
    /// Los campos que puede editar quien hace la petición `request`, sin valores.
    pub(crate) fn editable(request: &HttpRequest) -> Self {
        let mut fields = declared::<R>();
        fields.retain(|f| f.permission().is_none_or(|p| has_permission(request, p)));
        FormFields {
            fields,
            values: HashMap::new(),
        }
    }

    /// Con los valores guardados de `record`, para editarlo.
    pub(crate) async fn load(mut self, record: &R) -> Result<Self, DbErr> {
        for fields in &self.fields {
            fields.load(record, &mut self.values).await?;
        }
        Ok(self)
    }

    /// Con los valores enviados en el formulario.
    pub(crate) fn with_values(mut self, values: HashMap<String, String>) -> Self {
        self.values = values;
        self
    }

    /// Los controles de los campos, para pintarlos en el formulario.
    pub(crate) fn controls(&self) -> Vec<Child> {
        self.fields
            .iter()
            .map(|f| f.control(&self.values))
            .collect()
    }

    /// Comprueba y normaliza los valores de todos los campos, y devuelve los mensajes de los que no
    /// son válidos. `record` es `None` en un alta.
    pub(crate) async fn check(&mut self, record: Option<&R>) -> Result<Vec<Lc>, DbErr> {
        let mut errors = Vec::new();
        for fields in &self.fields {
            errors.extend(fields.check(&mut self.values, record).await?);
        }
        Ok(errors)
    }

    /// Guarda los valores, ya comprobados, en la transacción que escribe `record`.
    pub(crate) async fn save(&self, txn: &DatabaseTransaction, record: &R) -> Result<(), DbErr> {
        for fields in &self.fields {
            fields.save(txn, record, &self.values).await?;
        }
        Ok(())
    }
}

/// Las columnas de todos los campos declarados para `record` que se auditan como suyas, con su
/// valor en `txn`.
pub(crate) async fn audited_columns<R: Sync + 'static>(
    txn: &DatabaseTransaction,
    record: &R,
) -> Result<Vec<(&'static str, Json)>, DbErr> {
    let mut columns = Vec::new();
    for fields in declared::<R>() {
        columns.extend(fields.columns(txn, record).await?);
    }
    debug_assert_prefixed(&columns);
    Ok(columns)
}

// Con el prefijo propio, las columnas de otra extensión no se confunden con las del registro, que
// no llevan punto; y cada una sale de un solo campo, porque al emparejarlas por su nombre el cambio
// de la segunda se perdería.
fn debug_assert_prefixed(columns: &[(&'static str, Json)]) {
    debug_assert!(
        columns.iter().all(|(column, _)| column.contains('.')),
        "every column of RecordFields needs the prefix of its extension (e.g. `approval.amount`)"
    );
    debug_assert!(
        columns
            .iter()
            .enumerate()
            .all(|(i, (column, _))| columns[..i].iter().all(|(other, _)| other != column)),
        "two RecordFields return the same column"
    );
}

/// Las columnas de los campos declarados para `record`, con su nombre visible y su valor como lo
/// muestra el historial, para pintarlas en su ficha. Se leen en una transacción de sólo lectura,
/// para que cuadren entre sí.
pub(crate) async fn display_columns<R: Sync + 'static>(record: &R) -> Result<Vec<(Lc, Lc)>, DbErr> {
    // Sin campos declarados, sin transacción: en PostgreSQL son tres sentencias más.
    let declared = declared::<R>();
    if declared.is_empty() {
        return Ok(Vec::new());
    }
    let txn = begin_read().await?;
    let mut columns = Vec::new();
    for fields in declared {
        for (column, value) in fields.columns(&txn, record).await? {
            let label = fields.column_label(column).unwrap_or_else(|| Lc::n(column));
            columns.push((label, audit::display_value(&value)));
        }
    }
    txn.commit().await?;
    Ok(columns)
}

/// El nombre visible de la columna `column` de unos campos de otra extensión en el historial de
/// una ficha de tipo `R`, si es de alguno de los declarados.
pub(crate) fn column_label<R: Sync + 'static>(column: &str) -> Option<Lc> {
    declared::<R>()
        .into_iter()
        .find_map(|fields| fields.column_label(column))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[pagetop::test]
    async fn prefixed_columns_pass() {
        debug_assert_prefixed(&[("approval.max_amount", Json::Null)]);
    }

    #[pagetop::test]
    #[should_panic(expected = "needs the prefix of its extension")]
    async fn columns_without_prefix_are_rejected() {
        debug_assert_prefixed(&[("approval.max_amount", Json::Null), ("label", Json::Null)]);
    }

    #[pagetop::test]
    #[should_panic(expected = "two RecordFields return the same column")]
    async fn repeated_columns_are_rejected() {
        debug_assert_prefixed(&[
            ("approval.max_amount", Json::Null),
            ("approval.region", Json::Null),
            ("approval.max_amount", Json::Null),
        ]);
    }
}
