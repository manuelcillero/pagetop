//! Auditoría de los cambios: quién cambió qué, cuándo y de qué valor a cuál.
//!
//! Algunas aplicaciones necesitan reconstruir la historia de cada dato (ante una incidencia, una
//! inspección o una reclamación): no basta con que el dato esté bien hoy. Este módulo es el punto
//! de encuentro entre quien cambia los datos y quien guarda constancia de ello:
//!
//! - **Las extensiones que escriben datos** (los registros de `pagetop-catalog`, los ajustes de
//!   `pagetop-admin`, las cuentas y los roles de `pagetop-user`) saben qué cambió y cómo era antes,
//!   y lo entregan con [`deliver()`].
//! - **La aplicación** decide dónde y cómo se guarda: implementa [`Auditor`] y lo declara con
//!   [`DeclareAuditors`]. PageTop no tiene una tabla de auditoría propia.
//! - **Quien consulta la historia de un dato** la ve en el panel (el botón «Historial» de un
//!   catálogo, de una cuenta o de un rol) si la aplicación declara además una fuente del historial
//!   ([`HistorySource`]).
//!
//! Cada cambio llega a los auditores **dentro de la transacción que lo escribe**: si un auditor
//! falla, el cambio se deshace, así que ninguno queda sin registrar. Sin auditores declarados no se
//! entrega nada.
//!
//! El módulo llega con el preludio de la base de datos (`use pagetop_seaorm::db::*;`) y sus
//! elementos se escriben con el prefijo (`audit::Change`, `audit::deliver()`), porque un `Change` a
//! secas no dice de qué cambio se trata. Por eso el módulo de auditoría propio de una aplicación no
//! debe llamarse `audit` (p. ej. `audit_trail`): en los ficheros que importan `db::*`, taparía a
//! éste sin aviso.
//!
//! # Qué recibe un auditor
//!
//! Cada operación (guardar un formulario, importar un archivo, borrar un registro) llega como un
//! [`ChangeSet`]: el usuario que la hace y sus cambios ([`Change`]), uno por registro. Cada cambio
//! dice a qué entidad pertenece el registro (normalmente su tabla), su clave, su código legible si
//! lo tiene, qué le pasa ([`AuditAction`]) y qué columnas cambian, con sus valores anterior y nuevo
//! en JSON ([`FieldChange`]). El momento del cambio no viaja con él: lo toma el auditor al
//! guardarlo, dentro de la misma transacción.
//!
//! Por ejemplo, si alguien cambia el nombre del registro 7 de la tabla `plots` de «Huerto norte» a
//! «Huerto del río», el auditor recibe el usuario, la entidad `plots`, la clave `"7"`, la acción
//! `update` y la columna `name` con los valores `"Huerto norte"` y `"Huerto del río"`.
//!
//! Lo que se guarda en otra tabla pero forma parte del registro, como los roles de una cuenta, se
//! entrega como una columna más del registro, con el conjunto entero antes y después. De un
//! secreto, como una contraseña, nunca se entrega el valor: sólo si lo había y si lo hay
//! ([`FieldChange::redacted()`]).
//!
//! # Auditar los cambios
//!
//! La aplicación implementa [`Auditor`] y lo declara con [`DeclareAuditors`]. Un mismo auditor
//! recibe los cambios de todas las extensiones:
//!
//! ```rust,no_run
//! use pagetop::prelude::*;
//! use pagetop_seaorm::db::*;
//!
//! struct AuditLog;
//!
//! #[async_trait]
//! impl audit::Auditor for AuditLog {
//!     async fn audit(
//!         &self,
//!         txn: &DatabaseTransaction,
//!         set: &audit::ChangeSet,
//!     ) -> Result<(), DbErr> {
//!         for change in set.changes() {
//!             // Inserta en la tabla de auditoría de la aplicación, con `txn`, una fila con
//!             // `set.user_id()`, `change.entity()`, `change.id()`, `change.action().as_str()` y
//!             // las columnas de `change.fields()`.
//!         }
//!         Ok(())
//!     }
//! }
//!
//! fn declare_auditors(bag: &mut audit::AuditorBag) {
//!     bag.add(&AuditLog);
//! }
//!
//! // En Extension::actions():
//! // actions![audit::DeclareAuditors::new(declare_auditors)]
//! ```
//!
//! # Entregar los cambios
//!
//! Una extensión que escribe datos entrega sus cambios con [`deliver()`] en la misma transacción,
//! antes de confirmarla:
//!
//! ```rust,no_run
//! use pagetop::prelude::*;
//! use pagetop_seaorm::db::*;
//!
//! async fn rename(id: i32, old: &str, new: &str, user_id: Option<i32>) -> Result<(), DbErr> {
//!     let txn = begin_write().await?;
//!     // Modifica el registro con `txn`...
//!     let change = audit::Change::new("plots", id.to_string(), audit::AuditAction::Update)
//!         .with_fields(vec![audit::FieldChange::new("name", old, new)]);
//!     audit::deliver(&txn, user_id, vec![change]).await?;
//!     txn.commit().await
//! }
//! ```
//!
//! # Confirmar los cambios
//!
//! Los datos más delicados pueden exigir algo más al cambiarlos: un motivo, la firma de quien hace
//! el cambio... La aplicación lo pide en el propio formulario implementando [`Confirmation`], y la
//! extensión que escribe los datos entrega los cambios confirmados con [`Confirmed::deliver()`],
//! que lleva hasta los auditores lo que se confirmó ([`ChangeSet::confirmation_data()`]). En
//! `pagetop-catalog` se indica en la declaración de cada catálogo.
//!
//! # Mostrar el historial
//!
//! Quien guarda los cambios no tiene por qué saber leerlos (puede, por ejemplo, enviarlos a otro
//! sistema), así que el historial se declara aparte: la aplicación implementa [`HistorySource`] y
//! lo declara con [`DeclareHistorySources`]. Sólo entonces ofrecen las extensiones el historial de
//! un registro, que pintan con [`HistoryTable`].

use pagetop::prelude::*;

use serde_json::Value as Json;

use std::any::Any;
use std::sync::LazyLock;

use crate::LOCALES_SEAORM;
use crate::db::*;

mod confirmation;
use confirmation::ConfirmationData;
pub use confirmation::{Confirmation, Confirmed, PendingChange};

mod history_table;
pub use history_table::{HistoryTable, display_value};

// Valor que sustituye al de un secreto en los cambios (ver `FieldChange::redacted()`).
const REDACTED: &str = "[redacted]";

// **< Cambios >************************************************************************************

/// Qué le pasa a un registro. Ver [`Change`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuditAction {
    /// Alta.
    Create,
    /// Modificación.
    Update,
    /// Desactivación.
    Deactivate,
    /// Reactivación.
    Reactivate,
    /// Borrado.
    Delete,
    /// Alta o modificación al importar datos (p. ej. un CSV).
    Import,
}

impl AuditAction {
    // Todas, para reconocerlas en `parse()`.
    const ALL: [Self; 6] = [
        Self::Create,
        Self::Update,
        Self::Deactivate,
        Self::Reactivate,
        Self::Delete,
        Self::Import,
    ];

    /// Valor que se guarda: `"create"`, `"update"`, `"deactivate"`, `"reactivate"`, `"delete"` o
    /// `"import"`.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Update => "update",
            Self::Deactivate => "deactivate",
            Self::Reactivate => "reactivate",
            Self::Delete => "delete",
            Self::Import => "import",
        }
    }

    /// La acción guardada como `value`, si es una de ellas.
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.as_str() == value)
    }

    /// Nombre visible de la acción («Alta», «Modificación»...), para mostrarla en un historial.
    pub fn label(&self) -> Lc {
        Lc::t(util::join!("action-", self.as_str()), &LOCALES_SEAORM)
    }
}

/// Una columna que cambia: su nombre y sus valores antes y después del cambio.
///
/// Los valores van en JSON: `null` si la columna no tenía valor o deja de tenerlo.
#[derive(Clone, Debug, Getters, PartialEq)]
pub struct FieldChange {
    /// Devuelve el nombre de la columna.
    column: String,
    /// Devuelve el valor antes del cambio (`null` si no tenía).
    before: Json,
    /// Devuelve el valor después del cambio (`null` si deja de tenerlo).
    after: Json,
}

impl FieldChange {
    /// Cambio de la columna `column` del valor `before` al valor `after`.
    pub fn new(column: impl Into<String>, before: impl Into<Json>, after: impl Into<Json>) -> Self {
        FieldChange {
            column: column.into(),
            before: before.into(),
            after: after.into(),
        }
    }

    /// Cambio de la columna `column` de un secreto (una contraseña), sin sus valores: dice sólo si
    /// lo había antes (`before`) y si lo hay después (`after`).
    ///
    /// El valor de un secreto que existe se sustituye por `"[redacted]"`, y uno que no existe es
    /// `null`, como el de cualquier otra columna. Así la auditoría distingue cuándo se cambia
    /// (`"[redacted]"` -> `"[redacted]"`), cuándo se establece y cuándo se quita, sin guardar nunca
    /// el secreto, ni cifrado ni su *hash*.
    ///
    /// # Ejemplo
    ///
    /// ```rust
    /// # use pagetop::prelude::*;
    /// # use pagetop_seaorm::db::*;
    /// let change = audit::FieldChange::redacted("password", true, false);
    ///
    /// assert_eq!(change.before(), "[redacted]");
    /// assert!(change.after().is_null());
    /// ```
    pub fn redacted(column: impl Into<String>, before: bool, after: bool) -> Self {
        let value = |present: bool| {
            if present {
                Json::from(REDACTED)
            } else {
                Json::Null
            }
        };
        FieldChange::new(column, value(before), value(after))
    }
}

/// Un cambio en un registro. Ver [`deliver()`].
///
/// # Ejemplo
///
/// ```rust
/// # use pagetop::prelude::*;
/// # use pagetop_seaorm::db::*;
/// let change = audit::Change::new("plots", "7", audit::AuditAction::Update)
///     .with_code("NORTH".to_owned())
///     .with_fields(vec![audit::FieldChange::new("name", "North bed", "River bed")]);
///
/// assert_eq!(change.id(), "7");
/// assert_eq!(change.code(), Some("NORTH"));
/// assert_eq!(change.fields()[0].after(), "River bed");
/// ```
#[derive(Clone, Debug, Getters)]
pub struct Change {
    /// Devuelve la entidad a la que pertenece el registro, normalmente su tabla (`"settings"`, la
    /// de un catálogo...).
    entity: &'static str,
    /// Devuelve la clave del registro en su entidad, como texto (`"42"`, `"app.site_name"`).
    id: String,
    // Ver `code()`.
    #[getters(skip)]
    code: Option<String>,
    /// Devuelve qué le pasa al registro.
    #[getters(copy)]
    action: AuditAction,
    /// Devuelve las columnas que cambian, con sus valores antes y después. En un alta,
    /// normalmente las que tienen valor, con el anterior a `null`; en un borrado, las que lo
    /// tenían, con el nuevo a `null`, para que la auditoría conserve lo que se borra. Pueden ser
    /// también datos del registro guardados en otra tabla, como los roles de una cuenta.
    fields: Vec<FieldChange>,
}

#[builder_impl]
impl Change {
    /// Cambio `action` del registro `id` de la entidad `entity`, sin código ni columnas.
    pub fn new(entity: &'static str, id: impl Into<String>, action: AuditAction) -> Self {
        Change {
            entity,
            id: id.into(),
            code: None,
            action,
            fields: Vec::new(),
        }
    }

    /// Cambia lo que le pasa al registro.
    pub fn with_action(mut self, action: AuditAction) -> Self {
        self.action = action;
        self
    }

    /// Establece el código legible del registro en el momento del cambio, que lo identifica aunque
    /// después cambie o se borre.
    pub fn with_code(mut self, code: impl Into<Option<String>>) -> Self {
        self.code = code.into();
        self
    }

    /// Establece las columnas que cambian. Ver [`fields()`](Self::fields).
    pub fn with_fields(mut self, fields: Vec<FieldChange>) -> Self {
        self.fields = fields;
        self
    }

    /// Devuelve el código legible del registro en el momento del cambio, si lo tiene.
    pub fn code(&self) -> Option<&str> {
        self.code.as_deref()
    }
}

/// Los cambios de una misma operación. Ver [`Auditor`].
///
/// Todos hechos por el mismo usuario en la misma transacción.
#[derive(Debug, Getters)]
pub struct ChangeSet {
    /// Devuelve el usuario que hace los cambios (`None` si no hay ninguno identificado).
    #[getters(copy)]
    user_id: Option<i32>,
    /// Devuelve los cambios, en el orden en que se hacen.
    changes: Vec<Change>,
    // Ver `confirmation_data()`.
    #[getters(skip)]
    confirmation: Option<ConfirmationData>,
}

impl ChangeSet {
    /// Devuelve lo que se confirmó antes de hacer los cambios ([`Confirmed::with_data()`]), si es
    /// de tipo `T`.
    ///
    /// `None` si los cambios no se confirmaron, pero también si se confirmaron sin datos o con los
    /// de otro tipo: un auditor que espera varios tipos los prueba uno a uno.
    ///
    /// # Ejemplo
    ///
    /// ```rust,no_run
    /// # use pagetop::prelude::*;
    /// # use pagetop_seaorm::db::*;
    /// struct Reason(String);
    ///
    /// fn reason(set: &audit::ChangeSet) -> Option<&str> {
    ///     set.confirmation_data::<Reason>().map(|reason| reason.0.as_str())
    /// }
    /// ```
    pub fn confirmation_data<T: Any>(&self) -> Option<&T> {
        // Sin el tipo, `downcast_ref()` sería el de `AnyCast`, y miraría dentro del `Arc`.
        let data: &(dyn Any + Send + Sync) = self.confirmation.as_deref()?;
        data.downcast_ref()
    }
}

/// Una entrada del historial de un registro. Ver [`HistorySource`].
#[derive(Clone, Debug, Getters)]
pub struct HistoryEntry {
    /// Devuelve cuándo se hizo el cambio.
    #[getters(copy)]
    at: DateTime<Utc>,
    // Ver `user()`.
    #[getters(skip)]
    user: Option<String>,
    /// Devuelve qué le pasó al registro.
    #[getters(copy)]
    action: AuditAction,
    /// Devuelve las columnas que cambiaron.
    fields: Vec<FieldChange>,
    /// Devuelve las notas del cambio, en el orden en que se muestran.
    notes: Vec<Lc>,
}

#[builder_impl]
impl HistoryEntry {
    /// Entrada del cambio `action` hecho en el momento `at`, sin usuario, columnas ni notas.
    pub fn new(at: DateTime<Utc>, action: AuditAction) -> Self {
        HistoryEntry {
            at,
            user: None,
            action,
            fields: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// Establece el nombre de quien hizo el cambio.
    pub fn with_user(mut self, user: impl Into<Option<String>>) -> Self {
        self.user = user.into();
        self
    }

    /// Establece las columnas que cambiaron.
    pub fn with_fields(mut self, fields: Vec<FieldChange>) -> Self {
        self.fields = fields;
        self
    }

    /// Añade una nota, que el historial muestra en su propia línea tras las columnas: el motivo del
    /// cambio, el comentario de quien lo hizo, quién lo firmó... La redacta la fuente del
    /// historial, y se traduce al idioma de quien lo consulta. Con [`Lc::none()`] no añade nada.
    ///
    /// Lo que escribió un usuario va como texto fijo ([`Lc::n()`]) o como argumento de una
    /// traducción ([`Lc::with_arg()`]): en los dos casos se escapa. Nunca con
    /// [`Lc::with_markup()`], que lo pintaría como marcado.
    pub fn with_note(mut self, note: Lc) -> Self {
        if !note.is_none() {
            self.notes.push(note);
        }
        self
    }

    /// Devuelve el nombre de quien hizo el cambio, si se conoce.
    pub fn user(&self) -> Option<&str> {
        self.user.as_deref()
    }
}

// **< Auditor >************************************************************************************

/// Guarda los cambios que entregan las extensiones.
///
/// Normalmente los guarda en la pista de auditoría de la aplicación.
///
/// Se declara con [`DeclareAuditors`] y recibe cada operación **dentro de la transacción que la
/// escribe**: si guarda los cambios en la misma base de datos, lo hace con esa transacción
/// (`txn`), y si devuelve un error, el cambio se deshace.
#[async_trait]
pub trait Auditor: Send + Sync {
    /// Guarda los cambios de una operación en la transacción `txn`.
    async fn audit(&self, txn: &DatabaseTransaction, changes: &ChangeSet) -> Result<(), DbErr>;
}

/// Tipo de función que declara auditores en un [`AuditorBag`].
pub type FnDeclareAuditors = fn(bag: &mut AuditorBag);

/// Auditores declarados por las extensiones. Ver [`DeclareAuditors`].
#[derive(AutoDefault)]
pub struct AuditorBag {
    auditors: Vec<&'static dyn Auditor>,
}

impl AuditorBag {
    /// Añade un auditor.
    pub fn add(&mut self, auditor: &'static dyn Auditor) {
        self.auditors.push(auditor);
    }
}

/// Acción para declarar los auditores de los cambios. Ver [`Auditor`].
///
/// Normalmente, la aplicación declara uno que los guarda en su pista de auditoría (ver el ejemplo
/// del [módulo](self)).
pub struct DeclareAuditors {
    f: FnDeclareAuditors,
    weight: Weight,
}

impl ActionDispatcher for DeclareAuditors {
    fn weight(&self) -> Weight {
        self.weight
    }
}

impl DeclareAuditors {
    /// Registra una función que declara auditores.
    pub fn new(f: FnDeclareAuditors) -> Self {
        DeclareAuditors { f, weight: 0 }
    }

    /// Opcional. Las acciones de menor peso se aplican antes. Se pueden usar valores negativos.
    pub fn with_weight(mut self, value: Weight) -> Self {
        self.weight = value;
        self
    }
}

// Auditores declarados por todas las extensiones, recogidos la primera vez que se entregan cambios,
// cuando las acciones ya están publicadas.
static AUDITORS: LazyLock<Vec<&'static dyn Auditor>> = LazyLock::new(|| {
    let mut bag = AuditorBag::default();
    dispatch_actions(|action: &DeclareAuditors| (action.f)(&mut bag));
    bag.auditors
});

/// Entrega los cambios a los auditores declarados.
///
/// Se llama con la transacción `txn` que escribe los cambios `changes` del usuario `user_id`, antes
/// de confirmarla. Los auditores reciben los cambios en el orden en que se declaran (antes los de
/// las acciones de menor peso); si uno falla, devuelve su error sin llamar a los siguientes, y la
/// transacción no se debe confirmar. Sin cambios no llama a ninguno.
///
/// Los cambios que se han confirmado antes de hacerlos se entregan con [`Confirmed::deliver()`].
pub async fn deliver(
    txn: &DatabaseTransaction,
    user_id: Option<i32>,
    changes: Vec<Change>,
) -> Result<(), DbErr> {
    let set = ChangeSet {
        user_id,
        changes,
        confirmation: None,
    };
    deliver_set(txn, set).await
}

async fn deliver_set(txn: &DatabaseTransaction, set: ChangeSet) -> Result<(), DbErr> {
    if set.changes.is_empty() {
        return Ok(());
    }
    for auditor in AUDITORS.iter() {
        auditor.audit(txn, &set).await?;
    }
    Ok(())
}

// **< HistorySource >******************************************************************************

/// Da el historial de los cambios de un registro.
///
/// Normalmente lo lee de la pista de auditoría de la aplicación.
///
/// Se declara con [`DeclareHistorySources`], aparte de los auditores. Sólo con una fuente declarada
/// ofrecen las extensiones el historial de un registro; si se declaran varias, se usa la primera
/// (ver [`history_source()`]).
#[async_trait]
pub trait HistorySource: Send + Sync {
    /// El historial del registro `id` de la entidad `entity` (los valores de [`Change::entity()`] y
    /// [`Change::id()`]), del cambio más reciente al más antiguo; vacío si no tiene ninguno.
    async fn history(&self, entity: &str, id: &str) -> Result<Vec<HistoryEntry>, DbErr>;
}

/// Tipo de función que declara fuentes del historial en un [`HistorySourceBag`].
pub type FnDeclareHistorySources = fn(bag: &mut HistorySourceBag);

/// Fuentes del historial declaradas por las extensiones. Ver [`DeclareHistorySources`].
#[derive(AutoDefault)]
pub struct HistorySourceBag {
    sources: Vec<&'static dyn HistorySource>,
}

impl HistorySourceBag {
    /// Añade una fuente del historial.
    pub fn add(&mut self, source: &'static dyn HistorySource) {
        self.sources.push(source);
    }
}

/// Acción para declarar las fuentes del historial de los cambios. Ver [`HistorySource`].
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
/// use pagetop_seaorm::db::*;
///
/// struct AuditLog;
///
/// #[async_trait]
/// impl audit::HistorySource for AuditLog {
///     async fn history(&self, entity: &str, id: &str) -> Result<Vec<audit::HistoryEntry>, DbErr> {
///         // Lee de la tabla de auditoría las filas de `entity` e `id`, de la más reciente a la
///         // más antigua...
///         Ok(Vec::new())
///     }
/// }
///
/// fn declare_history_sources(bag: &mut audit::HistorySourceBag) {
///     bag.add(&AuditLog);
/// }
///
/// // En Extension::actions():
/// // actions![audit::DeclareHistorySources::new(declare_history_sources)]
/// ```
pub struct DeclareHistorySources {
    f: FnDeclareHistorySources,
    weight: Weight,
}

impl ActionDispatcher for DeclareHistorySources {
    fn weight(&self) -> Weight {
        self.weight
    }
}

impl DeclareHistorySources {
    /// Registra una función que declara fuentes del historial.
    pub fn new(f: FnDeclareHistorySources) -> Self {
        DeclareHistorySources { f, weight: 0 }
    }

    /// Opcional. Las acciones de menor peso se aplican antes. Se pueden usar valores negativos.
    pub fn with_weight(mut self, value: Weight) -> Self {
        self.weight = value;
        self
    }
}

// La primera fuente declarada, recogida la primera vez que se consulta, cuando las acciones ya
// están publicadas.
static HISTORY_SOURCE: LazyLock<Option<&'static dyn HistorySource>> = LazyLock::new(|| {
    let mut bag = HistorySourceBag::default();
    dispatch_actions(|action: &DeclareHistorySources| (action.f)(&mut bag));
    bag.sources.first().copied()
});

/// Devuelve la fuente del historial, si hay alguna.
///
/// Es la primera declarada (la de la acción de menor peso). Sin ninguna devuelve `None`, y no hay
/// historial que ofrecer.
pub fn history_source() -> Option<&'static dyn HistorySource> {
    *HISTORY_SOURCE
}
