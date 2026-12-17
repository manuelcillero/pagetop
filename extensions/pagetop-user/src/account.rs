//! La cuenta del usuario durante una petición y las consultas de las cuentas.
//!
//! El módulo llega con el preludio de la extensión (`use pagetop_user::prelude::*;`) y sus
//! elementos se escriben con el prefijo (`account::Status`, `account::Column`,
//! `account::accounts_subquery()`), porque un `Status` o un `Column` a secas no dicen de qué son.
//! Sólo la cuenta de la petición, [`Account`], llega también sin él. Por eso un módulo propio de la
//! aplicación no debe llamarse `account`: donde se vean los dos, taparía a éste sin aviso.

use std::collections::HashSet;

use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::entity::{role, user, user_role};
use crate::{ANONYMOUS_ROLE_ID, AUTHENTICATED_ROLE_ID};

// **< Status >*************************************************************************************

/// Estado de una cuenta.
///
/// Sólo una cuenta [`Active`](Self::Active) puede iniciar sesión.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    /// Puede iniciar sesión.
    Active,
    /// Bloqueada por un administrador (o por el proveedor que la gestiona).
    Blocked,
    /// Pendiente de que su titular confirme el email (ver
    /// [`require_email_verification`](crate::config::UserSettings::require_email_verification)).
    Pending,
    /// Creada por un proveedor de autenticación y pendiente de que un administrador la apruebe.
    AwaitingApproval,
}

impl Status {
    /// Estado a partir del valor guardado en la base de datos. Un valor desconocido se trata como
    /// bloqueada.
    pub fn from_i16(v: i16) -> Self {
        match v {
            1 => Status::Active,
            2 => Status::Pending,
            3 => Status::AwaitingApproval,
            _ => Status::Blocked,
        }
    }

    // Estado con el nombre `name` de la auditoría de la cuenta, si es uno de ellos.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        [
            Status::Active,
            Status::Blocked,
            Status::Pending,
            Status::AwaitingApproval,
        ]
        .into_iter()
        .find(|status| status.as_str() == name)
    }

    // Nombre del estado en la auditoría de la cuenta (ver `trail.rs`).
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Status::Active => "active",
            Status::Blocked => "blocked",
            Status::Pending => "pending",
            Status::AwaitingApproval => "awaiting_approval",
        }
    }

    /// Valor que se guarda en la base de datos.
    pub fn as_i16(self) -> i16 {
        match self {
            Status::Blocked => 0,
            Status::Active => 1,
            Status::Pending => 2,
            Status::AwaitingApproval => 3,
        }
    }
}

// **< PermissionSet >******************************************************************************

// Conjunto de permisos resuelto para una petición: los de una cuenta autenticada o, sin sesión, los
// del rol «anonymous».
#[derive(AutoDefault, Clone, Debug)]
pub(crate) struct PermissionSet(HashSet<String>);

impl PermissionSet {
    pub(crate) fn new(keys: impl IntoIterator<Item = String>) -> Self {
        PermissionSet(keys.into_iter().collect())
    }

    pub(crate) fn contains(&self, key: &str) -> bool {
        self.0.contains(key)
    }
}

// **< Account >************************************************************************************

/// Datos ricos del usuario autenticado inyectados por el middleware de sesión.
///
/// Se almacena en las extensiones de la petición HTTP durante la fase de middleware y se accede
/// desde los handlers o desde handlers de [`CheckPermission`] mediante
/// [`HttpRequest::extension::<Account>()`](pagetop::web::HttpRequest::extension).
///
/// [`CheckPermission`]: pagetop::base::action::auth::CheckPermission
#[derive(Clone, Debug, Getters)]
pub struct Account {
    /// Identificador del usuario.
    id: i32,
    /// Nombre de usuario.
    username: String,
    /// Correo electrónico.
    email: String,
    /// Nombre para mostrar; cadena vacía si no está definido (ver [`Account::display`]).
    display_name: String,
    /// Estado de la cuenta.
    #[getters(copy)]
    status: Status,
    // Unión de permisos de sus roles y del rol implícito «authenticated». Vacío si es
    // administrador: no se cargan porque `has_permission()` ya concede todos. Sin getter para que
    // la única consulta posible sea `has_permission()`.
    #[getters(skip)]
    permissions: PermissionSet,
    /// `true` si el usuario tiene acceso sin restricciones (`user.is_admin`), con independencia de
    /// sus roles.
    #[getters(copy)]
    is_admin: bool,
    // Datos de la sesión de la petición, tal como estaban al empezarla (ver `session_value()`).
    #[getters(skip)]
    session_data: Map<String, Value>,
}

impl Account {
    // Sólo se construye desde la carga de sesión, para que ningún otro crate pueda fabricar una
    // cuenta e inyectarla en la petición.
    pub(crate) fn new(
        user: user::Model,
        permissions: PermissionSet,
        session_data: Map<String, Value>,
    ) -> Self {
        Account {
            id: user.id,
            username: user.username,
            email: user.email,
            display_name: user.display_name.unwrap_or_default(),
            status: Status::from_i16(user.status),
            permissions,
            is_admin: user.is_admin,
            session_data,
        }
    }

    /// Comprueba si la cuenta tiene el permiso indicado, teniendo en cuenta el flag `is_admin`.
    pub fn has_permission(&self, perm: PermissionRef) -> bool {
        self.is_admin() || self.permissions.contains(perm.key().as_ref())
    }

    /// Devuelve el valor guardado con la clave `key` en los datos de la sesión de la petición (ver
    /// [`session::set_value()`](crate::session::set_value)).
    ///
    /// Devuelve `None` si la clave no está o si su valor no es del tipo `T`. Los datos son los que
    /// tenía la sesión al empezar la petición: lo que se guarde durante ella se lee a partir de la
    /// siguiente.
    ///
    /// # Ejemplo
    ///
    /// ```rust,no_run
    /// # use pagetop::prelude::*;
    /// use pagetop_user::prelude::*;
    ///
    /// fn active_site(request: &HttpRequest) -> Option<i32> {
    ///     request.extension::<Account>()?.session_value("myapp.site")
    /// }
    /// ```
    pub fn session_value<'a, T: Deserialize<'a>>(&'a self, key: &str) -> Option<T> {
        T::deserialize(self.session_data.get(key)?).ok()
    }

    /// Devuelve el nombre visible: `display_name` si está definido, o `username`.
    pub fn display(&self) -> &str {
        if self.display_name().is_empty() {
            self.username()
        } else {
            self.display_name()
        }
    }
}

// **< Datos públicos de las cuentas >**************************************************************

/// Columnas de [`accounts_subquery()`].
///
/// Con ellas, la aplicación nombra las columnas de la subconsulta sin escribirlas como texto. Se
/// llaman `id`, `name` y `status`, que es como se leen en cada fila del resultado si la consulta no
/// les da otro alias. No son las de una entidad: no tienen `eq()` ni `is_in()`, y se usan dentro de
/// una expresión, como `query::Expr::col((alias, account::Column::Name))`.
#[derive(Clone, Copy, Debug, DeriveIden)]
pub enum Column {
    /// Identificador de la cuenta, al que apuntan las claves ajenas de otras tablas.
    Id,
    /// Nombre que se muestra: el visible o, si no tiene, el nombre de usuario; el mismo que
    /// [`Account::display()`].
    Name,
    /// Estado de la cuenta, con el valor de [`Status::as_i16()`], que se lee con
    /// [`Status::from_i16()`].
    Status,
}

/// Subconsulta con los datos públicos de todas las cuentas.
///
/// Una fila por cuenta, con las columnas de [`Column`]: su identificador, el nombre que se muestra
/// y su estado. Están todas, también las bloqueadas y las pendientes, porque un historial nombra
/// también a quien ya no entra: quien la usa filtra por el estado si lo necesita. Ni el email ni
/// ningún otro dato de la cuenta.
///
/// Sirve para que la aplicación lea en una sola consulta sus propias tablas junto con el nombre o
/// el estado de las cuentas a las que apuntan, sin escribir el nombre de la tabla de cuentas ni los
/// de sus columnas, que son de la extensión y pueden cambiar. Se usa como una tabla más, con un
/// alias propio: en el `FROM` (`from_subquery()`), en un `JOIN` (`join_subquery()`, una vez por
/// cada cuenta que se quiera nombrar en la fila, cada una con su alias) o, para un `IN`, en el
/// `FROM` de otra subconsulta que elija sólo [`Column::Id`]. Las condiciones y el orden van en la
/// consulta que la usa, con las columnas de [`Column`]; la subconsulta se enlaza tal cual, porque
/// dentro de ella las columnas son las de la tabla.
///
/// PostgreSQL y MySQL integran la subconsulta en la consulta que la usa, así que cuesta lo mismo
/// que enlazar la tabla. SQLite también, salvo en dos casos. Con `DISTINCT`, si la subconsulta
/// puede quedar sin fila (como en un `LEFT JOIN`), copia antes todas las cuentas en una tabla
/// temporal. A la derecha de un `RIGHT JOIN` o de un `FULL JOIN` también las copia, y además
/// recorre la copia entera por cada fila de la otra tabla, así que con unos miles de cuentas tarda
/// segundos; basta con escribirlo al revés, con la subconsulta a la izquierda de un `LEFT JOIN` o
/// de un `FULL JOIN`.
///
/// El identificador y el nombre son lo que pide [`UserName`](crate::component::UserName) para
/// mostrarlo enlazado a su perfil.
///
/// # Ejemplo
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// use pagetop_seaorm::db::*;
/// use pagetop_user::prelude::*;
///
/// // Cada comentario de la tabla `comments` de la aplicación, con el identificador y el nombre de
/// // su autor, salvo los comentarios de las cuentas bloqueadas.
/// let comments = query::Alias::new("comments");
/// let authors = query::Alias::new("authors");
/// let select = query::Query::select()
///     .column((comments.clone(), query::Alias::new("body")))
///     .column((authors.clone(), account::Column::Id))
///     .column((authors.clone(), account::Column::Name))
///     .from(comments.clone())
///     .join_subquery(
///         query::JoinType::InnerJoin,
///         account::accounts_subquery(),
///         authors.clone(),
///         query::Expr::col((authors.clone(), account::Column::Id))
///             .equals((comments, query::Alias::new("user_id"))),
///     )
///     .and_where(
///         query::Expr::col((authors, account::Column::Status))
///             .ne(account::Status::Blocked.as_i16()),
///     )
///     .to_owned();
/// ```
pub fn accounts_subquery() -> query::SelectStatement {
    // El nombre visible nunca se guarda en blanco (se guarda `NULL`), así que basta `COALESCE` para
    // seguir la regla de `Account::display()`.
    query::Query::select()
        .expr_as(query::Expr::col(user::Column::Id), Column::Id)
        .expr_as(
            query::Func::coalesce([
                query::Expr::col(user::Column::DisplayName).into(),
                query::Expr::col(user::Column::Username).into(),
            ]),
            Column::Name,
        )
        .expr_as(query::Expr::col(user::Column::Status), Column::Status)
        .from(user::Entity)
        .to_owned()
}

// **< Roles de una cuenta >************************************************************************

/// Subconsulta con los identificadores de los roles de la cuenta `user_id`.
///
/// Son los roles con los que la sesión reúne los permisos de la cuenta: los asignados más el
/// implícito «authenticated», que no se asigna pero se aplica siempre, y nunca «anonymous». Una
/// cuenta con acceso total (`is_admin`) tiene todos los permisos sean cuales sean sus roles, pero
/// la subconsulta da igualmente los suyos. No comprueba si la cuenta existe ni si está activa.
///
/// Sirve para que la aplicación lea en una sola consulta lo que guarda en sus propias tablas sobre
/// los roles de una cuenta, como un nivel por rol.
///
/// # Ejemplo
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// use pagetop_seaorm::db::*;
/// use pagetop_user::prelude::*;
///
/// // Niveles que la tabla `role_levels` de la aplicación da a los roles de la cuenta 7.
/// let select = query::Query::select()
///     .column(query::Alias::new("level"))
///     .from(query::Alias::new("role_levels"))
///     .and_where(
///         query::Expr::col(query::Alias::new("role_id"))
///             .in_subquery(account::role_ids_subquery(7)),
///     )
///     .to_owned();
/// ```
pub fn role_ids_subquery(user_id: i32) -> query::SelectStatement {
    query::Query::select()
        .column((role::Entity, role::Column::Id))
        .from(role::Entity)
        .cond_where(in_account_roles(role::Column::Id, user_id))
        .to_owned()
}

// Condición de que `column` sea uno de los roles de la cuenta `user_id`: los asignados en
// `user_role` más «authenticated». «anonymous» se excluye aunque figure en `user_role` (p. ej.
// insertado directamente en la base de datos): sus permisos nunca llegan a una cuenta. La usan la
// consulta de permisos de la sesión y `role_ids_subquery()`, para que las dos sigan la misma regla.
pub(crate) fn in_account_roles<C: ColumnTrait>(column: C, user_id: i32) -> query::Condition {
    query::Condition::any()
        .add(
            column.in_subquery(
                query::Query::select()
                    .column(user_role::Column::RoleId)
                    .from(user_role::Entity)
                    .and_where(user_role::Column::UserId.eq(user_id))
                    .and_where(user_role::Column::RoleId.ne(ANONYMOUS_ROLE_ID))
                    .to_owned(),
            ),
        )
        .add(column.eq(AUTHENTICATED_ROLE_ID))
}
