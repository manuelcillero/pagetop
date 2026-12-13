use pagetop::prelude::*;

use std::any::Any;
use std::collections::HashMap;
use std::pin::Pin;
use std::sync::Arc;

use super::{AuditAction, Change, ChangeSet, deliver_set};
use crate::db::{DatabaseTransaction, DbErr};

// Datos de una confirmación, con el tipo que les da la aplicación.
pub(crate) type ConfirmationData = Arc<dyn Any + Send + Sync>;

type FnRespond = Box<
    dyn FnOnce(HttpRequest, RoutePath) -> Pin<Box<dyn Future<Output = Response> + Send>>
        + Send
        + Sync,
>;

// **< PendingChange >******************************************************************************

/// El cambio que se va a confirmar. Ver [`Confirmation`].
///
/// Lo crea la extensión que escribe los datos. Dice qué se va a hacer y qué permiso exige, pero no
/// los valores que cambian, que ya están a la vista en el formulario.
#[derive(Clone, Getters)]
pub struct PendingChange {
    /// Devuelve qué se va a hacer con el registro, o con los registros si se importan.
    #[getters(copy)]
    action: AuditAction,
    /// Devuelve el permiso que exige el cambio.
    #[getters(copy)]
    permission: PermissionRef,
}

impl PendingChange {
    /// Cambio `action`, que exige el permiso `permission`.
    pub fn new(action: AuditAction, permission: PermissionRef) -> Self {
        PendingChange { action, permission }
    }
}

// **< Confirmation >*******************************************************************************

/// Pide lo que haga falta para confirmar un cambio antes de guardarlo.
///
/// Por ejemplo, su motivo o la firma de quien lo hace. En algunos datos no basta con saber quién
/// cambió qué: también hay que saber por qué, o que quien estaba ante el teclado era el usuario de
/// la sesión. La aplicación implementa aquí lo que pide, y cada extensión que ofrece confirmar sus
/// cambios (como `pagetop-catalog`, en cada catálogo) dice en cuáles se usa. Este módulo no sabe de
/// motivos ni de firmas: sólo lleva lo que se confirma hasta los auditores. Tampoco lo guarda, así
/// que se pierde si ninguno lo lee.
///
/// En cada cambio:
///
/// 1. La extensión pinta el [control](Self::control) al final de su formulario, **en lugar del
///    botón de guardar**: el control trae los suyos.
/// 2. Al enviarlo, comprueba primero los datos y después llama a [`confirm()`](Self::confirm), sin
///    haber guardado nada. Si no se confirma, vuelve a pintar el formulario con lo escrito y con el
///    control que recibe.
/// 3. Guarda los cambios a nombre de [`Confirmed::user_id()`] y los entrega con
///    [`Confirmed::deliver()`]. El auditor lee lo que se confirmó, con su tipo, en
///    [`ChangeSet::confirmation_data()`](super::ChangeSet::confirmation_data).
/// 4. Responde con [`Confirmed::respond()`].
///
/// Para mostrarlo después en el historial, la fuente lo añade a cada entrada con
/// [`HistoryEntry::with_note()`](super::HistoryEntry::with_note).
///
/// # Nombres
///
/// Los campos del control se envían con los del formulario en el que se pinta. Para no confundirse
/// con ellos, sus nombres llevan un prefijo propio terminado en punto (`change.reason`). Van en
/// minúsculas y sin espacios, como los pintan los componentes de formulario ([`AttrName`]): con
/// otro nombre, el valor enviado no se encontraría. Cada uno lleva un solo valor; si se repite,
/// llega el último.
///
/// # Permisos
///
/// La extensión comprueba el permiso del cambio para el usuario de la sesión, pero no sabe quién
/// más puede confirmarlo. Si [`confirm()`](Self::confirm) da el cambio a otra persona (la que ha
/// firmado en lugar del usuario de la sesión), debe comprobar antes que tiene ese permiso
/// ([`PendingChange::permission()`]).
///
/// # Ejemplo
///
/// Un motivo obligatorio, escrito por el usuario. Para pedir además su firma, ver «Firmar los
/// cambios de un catálogo» en el módulo `signing` de `pagetop-user`:
///
/// ```rust,no_run
/// use pagetop::prelude::*;
/// use pagetop_seaorm::db::*;
///
/// use std::collections::HashMap;
///
/// const REASON: &str = "change.reason";
///
/// // Lo que recibe el auditor: `set.confirmation_data::<Reason>()`.
/// struct Reason(String);
///
/// struct AskReason;
///
/// impl AskReason {
///     // Pide el motivo, con lo que se hubiera escrito y, si no valía, el problema.
///     fn ask(values: &HashMap<String, String>, problem: Lc) -> Child {
///         let reason = values.get(REASON).map_or("", String::as_str);
///         Child::with(
///             form::Fieldset::new()
///                 .with_help(problem)
///                 .with_child(
///                     form::Textarea::new()
///                         .with_name(REASON)
///                         .with_label(Lc::n("Reason for the change"))
///                         .with_value(reason)
///                         .with_required(true),
///                 )
///                 .with_child(Button::save()),
///         )
///     }
/// }
///
/// #[async_trait]
/// impl audit::Confirmation for AskReason {
///     fn control(&self, _: &audit::PendingChange, values: &HashMap<String, String>) -> Child {
///         Self::ask(values, Lc::none())
///     }
///
///     async fn confirm(
///         &self,
///         request: &HttpRequest,
///         _: &audit::PendingChange,
///         values: &HashMap<String, String>,
///     ) -> Result<audit::Confirmed, Child> {
///         let reason = values.get(REASON).map_or("", |reason| reason.trim());
///         // El navegador exige escribir algo, pero le valen unos espacios.
///         if reason.is_empty() {
///             return Err(Self::ask(values, Lc::n("The reason cannot be blank.")));
///         }
///         let user_id = request.extension::<CurrentUser>().and_then(|user| user.id());
///         Ok(audit::Confirmed::new(user_id).with_data(Reason(reason.to_owned())))
///     }
/// }
/// ```
#[async_trait]
pub trait Confirmation: Send + Sync {
    /// El componente que pide lo necesario para confirmar el cambio `change`, con sus botones de
    /// envío. Se pinta dentro del `<form>`, tras sus campos.
    ///
    /// `values` son los valores enviados con el formulario, por su nombre, cuando vuelve por un
    /// error de sus otros campos; está vacío en uno nuevo. Lo que haya que leer de la base de datos
    /// lo lee el componente al pintarse, en su [`prepare()`](Component::prepare).
    fn control(&self, change: &PendingChange, values: &HashMap<String, String>) -> Child;

    /// Comprueba lo enviado para confirmar el cambio `change`. Devuelve quién lo hace y lo que debe
    /// recibir el auditor o, si no se confirma, el control listo para pintarlo otra vez, con lo
    /// escrito y el motivo.
    ///
    /// Se llama con los datos del cambio ya comprobados y antes de abrir la transacción que los
    /// escribe, así que puede usar la base de datos con [`dbconn()`](crate::db::dbconn). Que el
    /// cambio se confirme no asegura que se guarde: lo que no deba quedar si al final no se guarda
    /// va en [`Confirmed::with_response()`].
    async fn confirm(
        &self,
        request: &HttpRequest,
        change: &PendingChange,
        values: &HashMap<String, String>,
    ) -> Result<Confirmed, Child>;
}

// **< Confirmed >**********************************************************************************

/// Un cambio confirmado. Ver [`Confirmation`].
///
/// Lo devuelve [`Confirmation::confirm()`], y dice quién hace el cambio, qué recibe el auditor y
/// cómo se responde al guardarlo.
pub struct Confirmed {
    user_id: Option<i32>,
    data: Option<ConfirmationData>,
    respond: Option<FnRespond>,
}

impl Confirmed {
    /// Cambio confirmado a nombre del usuario `user_id` (`None` si no hay ninguno identificado),
    /// sin datos para el auditor.
    pub fn new(user_id: impl Into<Option<i32>>) -> Self {
        Confirmed {
            user_id: user_id.into(),
            data: None,
            respond: None,
        }
    }

    /// Establece lo que recibe el auditor con los cambios, con el tipo de la aplicación: lo lee con
    /// [`ChangeSet::confirmation_data()`](super::ChangeSet::confirmation_data).
    pub fn with_data<T: Any + Send + Sync>(mut self, data: T) -> Self {
        self.data = Some(Arc::new(data));
        self
    }

    /// Establece cómo se responde una vez guardados los cambios, en lugar de con una redirección:
    /// `respond` recibe la petición y la ruta a la que hay que llevar al usuario. Con la firma de
    /// otra persona, por ejemplo, abre además su sesión.
    ///
    /// Si los cambios no se guardan, no se llama: se suelta sin más.
    pub fn with_response<F, Fut>(mut self, respond: F) -> Self
    where
        F: FnOnce(HttpRequest, RoutePath) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Response> + Send + 'static,
    {
        self.respond = Some(Box::new(move |request, to| Box::pin(respond(request, to))));
        self
    }

    /// Devuelve el usuario que hace el cambio, si hay alguno identificado.
    pub fn user_id(&self) -> Option<i32> {
        self.user_id
    }

    /// Entrega los cambios a los auditores, como [`deliver()`](super::deliver), a nombre de quien
    /// los ha confirmado y con lo que se confirmó.
    ///
    /// Se llama con la transacción `txn` que escribe los cambios `changes`, antes de su `commit()`.
    pub async fn deliver(
        &self,
        txn: &DatabaseTransaction,
        changes: Vec<Change>,
    ) -> Result<(), DbErr> {
        let set = ChangeSet {
            user_id: self.user_id,
            changes,
            confirmation: self.data.clone(),
        };
        deliver_set(txn, set).await
    }

    /// Respuesta tras guardar los cambios, que lleva a `to`: la de
    /// [`with_response()`](Self::with_response) o, si no se indicó ninguna, una redirección `303`.
    pub async fn respond(self, request: &HttpRequest, to: impl Into<RoutePath>) -> Response {
        match self.respond {
            Some(respond) => respond(request.clone(), to.into()).await,
            None => Redirect::see_other(to),
        }
    }
}
