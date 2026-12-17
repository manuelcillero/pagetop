//! Acciones para que otras extensiones intervengan en el ciclo de vida de las cuentas.
//!
//! Todas son síncronas, como el resto de acciones de PageTop: la que necesite hacer E/S debe
//! lanzar su propia tarea o, si pinta algo, aportar un componente que la haga al renderizarse.
//!
//! Incluye también las fichas de un usuario y de un rol en la administración, [`UserRecord`] y
//! [`RoleRecord`], a las que otras extensiones aportan contenido con
//! [`ExtendRecord`](pagetop::base::action::record::ExtendRecord).
//!
//! La acción para declarar proveedores de autenticación,
//! [`DeclareAuthProviders`](crate::provider::DeclareAuthProviders), está en el módulo
//! [`provider`](crate::provider).

use pagetop::prelude::*;

use crate::account::{self, Account};

// **< AfterSessionResolved >***********************************************************************

/// Tipo de función de la acción [`AfterSessionResolved`].
pub type FnAfterSessionResolved = fn(request: &HttpRequest, account: &Account) -> Option<Response>;

/// Acción que se ejecuta en cada petición con una sesión iniciada.
///
/// Se ejecuta justo tras resolver la cuenta y antes de llegar al *handler*. Si devuelve una
/// respuesta, se responde con ella y la petición no llega al *handler* (p. ej. para llevar al
/// usuario a completar su perfil).
///
/// Responde la primera, por orden de peso, que devuelva una respuesta. Se ejecuta en todas las
/// peticiones de quien ha iniciado sesión, salvo las de archivos estáticos, así que debe decidir
/// muy deprisa y sin E/S; también debe dejar pasar la propia página a la que redirige, o el usuario
/// no podría llegar a ella.
///
/// Va dentro del *middleware* de sesión de esta extensión, no en una capa propia: las capas de las
/// extensiones se ejecutan en orden y una propia podría hacerlo antes de que se resuelva la sesión.
pub struct AfterSessionResolved {
    f: FnAfterSessionResolved,
    weight: Weight,
}

impl ActionDispatcher for AfterSessionResolved {
    fn weight(&self) -> Weight {
        self.weight
    }
}

impl AfterSessionResolved {
    /// Registra una nueva acción.
    pub fn new(f: FnAfterSessionResolved) -> Self {
        AfterSessionResolved { f, weight: 0 }
    }

    /// Opcional. Las acciones de menor peso se aplican antes. Se pueden usar valores negativos.
    pub fn with_weight(mut self, value: Weight) -> Self {
        self.weight = value;
        self
    }

    // Despacha las acciones hasta que una responde. Primero las recoge, en su orden, y sólo si hay
    // alguna separa la petición para crear la `HttpRequest`: así no cuesta nada a las aplicaciones
    // que no la usan (separarla y volver a montarla añadía unos 180 ns a cada petición con sesión).
    pub(crate) fn dispatch(req: &mut web::Request, account: &Account) -> Option<Response> {
        let mut actions: Vec<FnAfterSessionResolved> = Vec::new();
        dispatch_actions(|action: &Self| actions.push(action.f));
        if actions.is_empty() {
            return None;
        }
        let (parts, body) = std::mem::take(req).into_parts();
        let request = HttpRequest::from_parts(&parts);
        let response = actions.iter().find_map(|f| f(&request, account));
        *req = web::Request::from_parts(parts, body);
        response
    }
}

// **< AfterUserStatusChanged >*********************************************************************

/// Tipo de función de la acción [`AfterUserStatusChanged`].
pub type FnAfterUserStatusChanged =
    fn(user_id: i32, before: account::Status, after: account::Status);

/// Acción que se ejecuta tras cambiar el estado de una cuenta.
///
/// Sirve para avisar a quien corresponda cuando un administrador la bloquea, la activa o la
/// aprueba, o cuando la cambia el proveedor que la gestiona.
///
/// No se ejecuta al verificar el email de una cuenta nueva.
pub struct AfterUserStatusChanged {
    f: FnAfterUserStatusChanged,
    weight: Weight,
}

impl ActionDispatcher for AfterUserStatusChanged {
    fn weight(&self) -> Weight {
        self.weight
    }
}

impl AfterUserStatusChanged {
    /// Registra una nueva acción.
    pub fn new(f: FnAfterUserStatusChanged) -> Self {
        AfterUserStatusChanged { f, weight: 0 }
    }

    /// Opcional. Las acciones de menor peso se aplican antes. Se pueden usar valores negativos.
    pub fn with_weight(mut self, value: Weight) -> Self {
        self.weight = value;
        self
    }

    pub(crate) fn dispatch(user_id: i32, before: account::Status, after: account::Status) {
        dispatch_actions(|action: &Self| (action.f)(user_id, before, after));
    }
}

// **< UserRecord >*********************************************************************************

/// Ficha de un usuario en la administración, en su consulta y en su edición.
///
/// Otras extensiones le aportan bloques de contenido y botones con
/// [`ExtendRecord<UserRecord>`](pagetop::base::action::record::ExtendRecord), por ejemplo los datos
/// que guarda un proveedor de autenticación sobre la cuenta. En la consulta, el contenido se pinta
/// tras los datos y los roles de la cuenta, y los botones en una fila propia antes de «Volver»; en
/// la edición, los botones tras los de la propia edición y el contenido después.
///
/// Para editar un dato propio en el formulario de la cuenta del panel, y guardarlo en su misma
/// transacción, la extensión le añade campos con
/// [`RecordFields<UserRecord>`](crate::fields::RecordFields).
///
/// # Ejemplo
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// use pagetop_user::actions::UserRecord;
///
/// fn user_parts(parts: &mut action::record::RecordParts, user: &UserRecord) {
///     let id = user.id();
///     parts.add_content(Html::with(move |_| html! { p { "Account " (id) } }));
/// }
/// // En Extension::actions():
/// // action::record::ExtendRecord::<UserRecord>::new(user_parts)
/// ```
#[derive(Clone, Copy, Debug, Getters)]
pub struct UserRecord {
    /// Devuelve el identificador del usuario de la ficha.
    #[getters(copy)]
    id: i32,
}

impl UserRecord {
    pub(crate) fn new(id: i32) -> Self {
        UserRecord { id }
    }
}

// **< RoleRecord >*********************************************************************************

/// Ficha de un rol en la administración, en su consulta y en su edición.
///
/// Otras extensiones le aportan bloques de contenido y botones con
/// [`ExtendRecord<RoleRecord>`](pagetop::base::action::record::ExtendRecord), por ejemplo un dato
/// propio que la aplicación asocia a cada rol. En la consulta, el contenido se pinta tras los
/// permisos del rol, y los botones en la fila de botones, antes de «Volver»; en la edición, tras el
/// formulario, primero los botones y después el contenido. Los roles de sistema no se editan, pero
/// su consulta también la reciben.
///
/// Para editar ese dato en el propio formulario del rol, y guardarlo en su misma transacción, la
/// extensión le añade campos con [`RecordFields<RoleRecord>`](crate::fields::RecordFields).
///
/// # Ejemplo
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// use pagetop_user::actions::RoleRecord;
///
/// fn role_parts(parts: &mut action::record::RecordParts, role: &RoleRecord) {
///     let id = role.id();
///     parts.add_content(Html::with(move |_| html! { p { "Role " (id) } }));
/// }
/// // En Extension::actions():
/// // action::record::ExtendRecord::<RoleRecord>::new(role_parts)
/// ```
#[derive(Clone, Copy, Debug, Getters)]
pub struct RoleRecord {
    /// Devuelve el identificador del rol de la ficha.
    #[getters(copy)]
    id: i32,
}

impl RoleRecord {
    pub(crate) fn new(id: i32) -> Self {
        RoleRecord { id }
    }
}
