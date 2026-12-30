//! Servicio de administración de usuarios: listado, CRUD, roles y estado.

use std::collections::HashMap;

use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use crate::account;
use crate::actions::UserRecord;
use crate::config;
use crate::entity::{role, user, user_role};
use crate::error::AuthError;
use crate::fields::FormFields;
use crate::identity::{self, Email, Username};
use crate::password;
use crate::session;
use crate::trail::{self, UserState};

// **< listado >************************************************************************************

#[derive(AutoDefault, Clone, Copy, Debug, PartialEq)]
pub(crate) enum UserSortField {
    #[default]
    Username,
    Email,
    CreatedAt,
}

impl UserSortField {
    pub(crate) fn from_query(s: Option<&str>) -> Self {
        match s {
            Some("email") => UserSortField::Email,
            Some("created_at") => UserSortField::CreatedAt,
            _ => UserSortField::Username,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            UserSortField::Username => "username",
            UserSortField::Email => "email",
            UserSortField::CreatedAt => "created_at",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct UserListItem {
    pub id: i32,
    pub username: String,
    pub email: String,
    pub display_name: Option<String>,
    pub status: account::Status,
    pub roles: Vec<String>,
    pub is_admin: bool,
}

pub(crate) struct UserListParams {
    pub query: Option<String>,
    pub sort: UserSortField,
    pub dir: SortDir,
    pub page: u64,
    pub per_page: u64,
}

/// Devuelve una página de usuarios. Usado por el listado de administración de usuarios.
pub(crate) async fn list_users(
    params: &UserListParams,
) -> Result<Paginated<UserListItem>, AuthError> {
    let mut select = user::Entity::find();

    if let Some(q) = params.query.as_deref().and_then(util::non_blank) {
        // Sin distinguir mayúsculas: las claves ya están en minúsculas y el nombre visible se
        // compara en minúsculas, igual en cualquier base de datos (con `LIKE`, PostgreSQL las
        // distingue y SQLite o MySQL no).
        select = select.filter(
            query::Condition::any()
                .add(
                    query::Expr::col(user::Column::UsernameKey)
                        .like(contains_pattern(&identity::username_key(q))),
                )
                .add(
                    query::Expr::col(user::Column::EmailKey)
                        .like(contains_pattern(&identity::email_key(q))),
                )
                .add(
                    query::Expr::expr(query::Func::lower(query::Expr::col(
                        user::Column::DisplayName,
                    )))
                    .like(contains_pattern(&q.to_lowercase())),
                ),
        );
    }

    let order = if params.dir == SortDir::Desc {
        query::Order::Desc
    } else {
        query::Order::Asc
    };
    select = match params.sort {
        UserSortField::Username => select.order_by(user::Column::UsernameKey, order),
        UserSortField::Email => select.order_by(user::Column::EmailKey, order),
        UserSortField::CreatedAt => select.order_by(user::Column::CreatedAt, order),
    };

    paginate(select, params.page, params.per_page)
        .await?
        .map_items(user_items)
        .await
}

// Patrón `LIKE` que busca `text` en cualquier posición, con los comodines `%` y `_` escapados para
// que se busquen tal cual (p. ej. el `_` de `jane_doe`). Se escapan con `!`, no con `\`, que
// MySQL interpreta también dentro de las cadenas.
fn contains_pattern(text: &str) -> query::LikeExpr {
    let mut pattern = String::with_capacity(text.len() + 2);
    pattern.push('%');
    for c in text.chars() {
        if matches!(c, '%' | '_' | '!') {
            pattern.push('!');
        }
        pattern.push(c);
    }
    pattern.push('%');
    query::LikeExpr::new(pattern).escape('!')
}

async fn user_items(users: Vec<user::Model>) -> Result<Vec<UserListItem>, AuthError> {
    let user_ids: Vec<i32> = users.iter().map(|u| u.id).collect();
    let role_rows = user_role::Entity::find()
        .filter(user_role::Column::UserId.is_in(user_ids))
        .find_also_related(role::Entity)
        .all(dbconn())
        .await?;

    let mut roles_by_user: HashMap<i32, Vec<String>> = HashMap::new();
    for (ur, role) in role_rows {
        if let Some(role) = role {
            roles_by_user
                .entry(ur.user_id)
                .or_default()
                .push(role.machine_name);
        }
    }

    Ok(users
        .into_iter()
        .map(|u| UserListItem {
            id: u.id,
            username: u.username,
            email: u.email,
            display_name: u.display_name,
            status: account::Status::from_i16(u.status),
            roles: roles_by_user.remove(&u.id).unwrap_or_default(),
            is_admin: u.is_admin,
        })
        .collect())
}

// **< find_user / user_role_ids >******************************************************************

pub(crate) async fn find_user(user_id: i32) -> Result<user::Model, AuthError> {
    user::Entity::find_by_id(user_id)
        .one(dbconn())
        .await?
        .ok_or(AuthError::UserNotFound)
}

pub(crate) async fn user_role_ids(user_id: i32) -> Result<Vec<i32>, AuthError> {
    let rows = user_role::Entity::find()
        .filter(user_role::Column::UserId.eq(user_id))
        .all(dbconn())
        .await?;
    Ok(rows.into_iter().map(|r| r.role_id).collect())
}

pub(crate) async fn user_roles(user_id: i32) -> Result<Vec<role::Model>, AuthError> {
    let role_ids = user_role_ids(user_id).await?;
    Ok(role::Entity::find()
        .filter(role::Column::Id.is_in(role_ids))
        .order_by(role::Column::Weight, query::Order::Asc)
        .all(dbconn())
        .await?)
}

// **< create_user >********************************************************************************

pub(crate) struct NewUserData<'a> {
    pub username: &'a str,
    pub email: &'a str,
    /// Contraseña y su confirmación. Sin ellas, la cuenta no tiene contraseña local: la de una
    /// cuenta que entrará con un proveedor de autenticación.
    pub password: Option<(&'a str, &'a str)>,
    /// Proveedor de autenticación que podrá vincular la cuenta cuando la persona inicie sesión
    /// con este nombre de usuario (ver `provider::allow_linking()`). Nunca con `is_admin`.
    pub link_provider: Option<&'a str>,
    pub display_name: Option<&'a str>,
    pub language: Option<&'a str>,
    pub timezone: Option<&'a str>,
    pub theme: Option<&'a str>,
    pub initial_role_ids: &'a [i32],
    /// El *caller* es responsable de comprobar que sólo un administrador puede pasar `true`.
    pub is_admin: bool,
}

/// Da de alta un usuario administrativamente. A diferencia de `auth::register`, el usuario queda
/// activo y con el email verificado de inmediato (lo crea un administrador de confianza), y admite
/// asignar roles iniciales (los de sistema se descartan, ver [`UserRoles`]).
///
/// El usuario, sus roles, con `link_provider` la marca de vinculación y los campos de otras
/// extensiones de `fields` (ya comprobados) se crean en una sola transacción, en la que se entrega
/// el alta a los auditores como hecha por `acting_user_id`: si falla cualquier inserción (p. ej.
/// porque se ha eliminado uno de los roles mientras tanto), una extensión o un auditor, no se crea
/// nada.
pub(crate) async fn create_user(
    data: NewUserData<'_>,
    fields: &FormFields<UserRecord>,
    acting_user_id: i32,
) -> Result<i32, AuthError> {
    if data.link_provider.is_some() && data.is_admin {
        return Err(AuthError::ProtectedAccount);
    }
    let username = identity::username(data.username, config::SETTINGS.identity_policy, None)?;
    let email = identity::email(data.email)?;
    if let Some((plain, confirm)) = data.password {
        password::validate_strength(plain)?;
        password::passwords_match(plain, confirm)?;
    }
    // El idioma, la zona horaria y el tema que no se aplican no se ofrecen en el formulario: se
    // ignora lo que pudiera llegar y el usuario se crea sin ellos.
    let language = if config::user_language_applies() {
        validate_language(data.language)?
    } else {
        None
    };
    let timezone = if config::user_timezone_applies() {
        validate_timezone(data.timezone)?
    } else {
        None
    };
    let theme = if config::user_theme_applies() {
        validate_theme(data.theme)?
    } else {
        None
    };
    validate_display_name(data.display_name)?;
    ensure_username_available(dbconn(), &username, None).await?;
    ensure_email_available(dbconn(), &email, None).await?;

    let hash = match data.password {
        Some((plain, _)) => password::hash_password_async(plain).await?,
        None => password::UNUSABLE_HASH.to_owned(),
    };
    let now = Utc::now();

    let mut new_user = user::ActiveModel {
        id: ActiveValue::NotSet,
        email_verified_at: Set(Some(now)),
        password_hash: Set(hash),
        status: Set(account::Status::Active.as_i16()),
        language: Set(language.map(str::to_owned)),
        timezone: Set(timezone.map(str::to_owned)),
        theme: Set(theme.map(str::to_owned)),
        display_name: Set(data.display_name.map(str::to_owned)),
        about: Set(None),
        last_login_at: Set(None),
        last_access_at: Set(None),
        failed_login_count: Set(0),
        locked_until: Set(None),
        is_admin: Set(data.is_admin),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    };
    username.set_on(&mut new_user);
    email.set_on(&mut new_user);
    let role_ids = assignable_roles(data.initial_role_ids);
    let link = data
        .link_provider
        .map(|provider| (provider.to_owned(), username.value().to_owned()));
    let fields = fields.clone();

    let result = transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            let user_id = user::Entity::insert(new_user)
                .exec(txn)
                .await?
                .last_insert_id;
            insert_user_roles(txn, user_id, role_ids).await?;
            if let Some((provider, expected)) = link {
                let identity = crate::provider::pending_identity(user_id, &provider, &expected);
                crate::entity::user_identity::Entity::insert(identity)
                    .exec(txn)
                    .await?;
            }
            fields.save(txn, &UserRecord::new(user_id)).await?;
            let after = UserState::read(txn, user_id).await?;
            let change = trail::user_change(None, &after);
            trail::deliver(txn, Some(acting_user_id), change).await?;
            Ok(user_id)
        })
    })
    .await
    .map_err(flatten_txn_err);
    match result {
        Err(err) => Err(taken_on_conflict(dbconn(), err, Some(&username), &email, None).await),
        ok => ok,
    }
}

// **< update_user >********************************************************************************

/// Longitud máxima, en caracteres, del texto «Sobre mí». `u16` porque también limita el campo del
/// formulario (`maxlength`).
pub(crate) const ABOUT_MAX_CHARS: u16 = 2000;

/// Longitud máxima, en caracteres, del nombre visible, la de su columna.
pub(crate) const DISPLAY_NAME_MAX_CHARS: u16 = 128;

// Comprueba que el texto «Sobre mí», con los saltos de línea ya normalizados, no supere su longitud
// máxima.
pub(crate) fn validate_about(about: Option<&str>) -> Result<(), AuthError> {
    let max = usize::from(ABOUT_MAX_CHARS);
    if about.is_some_and(|about| about.chars().count() > max) {
        return Err(AuthError::AboutTooLong(max));
    }
    Ok(())
}

// Comprueba que el nombre visible no supere la longitud de su columna.
pub(crate) fn validate_display_name(display_name: Option<&str>) -> Result<(), AuthError> {
    let max = usize::from(DISPLAY_NAME_MAX_CHARS);
    if display_name.is_some_and(|name| name.chars().count() > max) {
        return Err(AuthError::DisplayNameTooLong(max));
    }
    Ok(())
}

pub(crate) struct UserUpdateData<'a> {
    pub username: &'a str,
    pub email: &'a str,
    pub display_name: Option<&'a str>,
    pub about: Option<&'a str>,
    pub language: Option<&'a str>,
    pub timezone: Option<&'a str>,
    pub theme: Option<&'a str>,
    /// Roles que sustituyen a los de la cuenta, o `None` para no tocarlos (el perfil propio).
    pub roles: Option<UserRoles<'a>>,
}

/// Roles de una cuenta que guarda [`update_user`].
pub(crate) struct UserRoles<'a> {
    /// Roles elegidos. Los de sistema nunca se almacenan, por lo que se descartan: «authenticated»
    /// es implícito para toda cuenta autenticada y «anonymous» sólo se aplica a las peticiones sin
    /// sesión.
    pub role_ids: &'a [i32],
    /// Roles que asigna y retira el proveedor que gestiona la cuenta (ver
    /// `AccountPolicy::managed_roles()`): se conservan tal como estén, llegue lo que llegue en
    /// `role_ids`.
    pub managed: &'a [i32],
}

/// Guarda los datos de la cuenta. Un email distinto del actual se da por verificado: sólo lo
/// cambia así un administrador, que da fe de él igual que al dar de alta (ver [`create_user`]). El
/// propio usuario conserva aquí el suyo y lo cambia con `auth::request_email_change()`, que no lo
/// aplica hasta que se confirma desde la nueva dirección.
///
/// La dirección que fija el administrador descarta la que el usuario tuviera pendiente de
/// confirmar (ver `auth::cancel_email_change()`): si la corrige porque otra persona pidió
/// cambiarla, el enlace de esa petición no debe deshacer la corrección. También anula los enlaces
/// enviados a la dirección anterior (ver `auth::revoke_address_tokens()`).
///
/// Los datos, los roles (con `roles`), los campos de otras extensiones de `fields` (ya comprobados;
/// `None` en el perfil propio, que no los pide) y lo que descarta un email nuevo se guardan en una
/// sola transacción, en la que se entrega lo que cambia a los auditores como hecho por
/// `acting_user_id` (un administrador o el propio usuario): si algo falla, la cuenta queda como
/// estaba. La cuenta de un administrador sólo la cambia otro ([`AuthError::AdministratorAccount`]).
pub(crate) async fn update_user(
    user_id: i32,
    data: UserUpdateData<'_>,
    fields: Option<&FormFields<UserRecord>>,
    acting_user_id: i32,
) -> Result<(), AuthError> {
    // Un nombre que no cambia no se valida de nuevo con la política (ver `identity::username()`).
    let current = find_user(user_id).await?;
    let username = identity::username(
        data.username,
        config::SETTINGS.identity_policy,
        Some(&current.username_key),
    )?;
    let email = identity::email(data.email)?;
    // El idioma, la zona horaria y el tema que no se aplican tampoco se ofrecen en el formulario,
    // así que no llegan: se conserva lo guardado por si se vuelven a aplicar.
    let language = if config::user_language_applies() {
        Set(validate_language(data.language)?.map(str::to_owned))
    } else {
        ActiveValue::NotSet
    };
    let timezone = if config::user_timezone_applies() {
        let timezone = match validate_timezone(data.timezone) {
            Err(AuthError::InvalidTimezone) => {
                keep_current_timezone(data.timezone, current.timezone.as_deref())?
            }
            result => result?,
        };
        Set(timezone.map(str::to_owned))
    } else {
        ActiveValue::NotSet
    };
    let theme = if config::user_theme_applies() {
        Set(validate_theme(data.theme)?.map(str::to_owned))
    } else {
        ActiveValue::NotSet
    };
    validate_display_name(data.display_name)?;
    // El navegador envía los saltos de línea de un `<textarea>` como `\r\n`, pero `maxlength` puede
    // contarlos como un único carácter: se normalizan antes de medir para no rechazar un texto que
    // el formulario sí admitió.
    let about = data.about.map(|about| about.replace("\r\n", "\n"));
    validate_about(about.as_deref())?;
    ensure_username_available(dbconn(), &username, Some(user_id)).await?;
    ensure_email_available(dbconn(), &email, Some(user_id)).await?;

    let now = Utc::now();
    let mut model = user::ActiveModel {
        id: Set(user_id),
        display_name: Set(data.display_name.map(str::to_owned)),
        about: Set(about),
        language,
        timezone,
        theme,
        updated_at: Set(now),
        ..Default::default()
    };
    let email_changed = *email.key() != current.email_key;
    if email_changed {
        model.email_verified_at = Set(Some(now));
    }
    username.set_on(&mut model);
    email.set_on(&mut model);
    // Los de `managed` no se borran ni se insertan: se quedan como estén.
    let roles = data.roles.map(|roles| {
        let chosen: Vec<i32> = roles
            .role_ids
            .iter()
            .copied()
            .filter(|id| !roles.managed.contains(id))
            .collect();
        (assignable_roles(&chosen), roles.managed.to_vec())
    });
    let fields = fields.cloned();

    let result = transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            let before = UserState::locked(txn, user_id).await?;
            ensure_manageable(txn, &before, acting_user_id).await?;
            model.update(txn).await?;
            if email_changed {
                crate::auth::cancel_email_change(txn, user_id).await?;
                crate::auth::revoke_address_tokens(txn, user_id).await?;
            }
            if let Some((role_ids, managed)) = roles {
                let mut stale =
                    user_role::Entity::delete_many().filter(user_role::Column::UserId.eq(user_id));
                if !managed.is_empty() {
                    stale = stale.filter(user_role::Column::RoleId.is_not_in(managed));
                }
                stale.exec(txn).await?;
                insert_user_roles(txn, user_id, role_ids).await?;
            }
            if let Some(fields) = &fields {
                fields.save(txn, &UserRecord::new(user_id)).await?;
            }
            let after = UserState::read(txn, user_id).await?;
            let change = trail::user_change(Some(&before), &after);
            trail::deliver(txn, Some(acting_user_id), change).await?;
            Ok(())
        })
    })
    .await
    .map_err(flatten_txn_err);
    match result {
        Err(err) => {
            Err(taken_on_conflict(dbconn(), err, Some(&username), &email, Some(user_id)).await)
        }
        ok => ok,
    }
}

// Roles de `role_ids` que pueden asignarse a un usuario: sin los de sistema y sin repetidos.
fn assignable_roles(role_ids: &[i32]) -> Vec<i32> {
    let mut role_ids: Vec<i32> = role_ids
        .iter()
        .copied()
        .filter(|id| !crate::is_system_role(*id))
        .collect();
    role_ids.sort_unstable();
    role_ids.dedup();
    role_ids
}

// Asigna los roles al usuario en una sola sentencia, dentro de la transacción indicada.
async fn insert_user_roles(
    txn: &DatabaseTransaction,
    user_id: i32,
    role_ids: Vec<i32>,
) -> Result<(), DbErr> {
    if role_ids.is_empty() {
        return Ok(());
    }
    user_role::Entity::insert_many(role_ids.into_iter().map(|role_id| user_role::ActiveModel {
        user_id: Set(user_id),
        role_id: Set(role_id),
    }))
    .exec_without_returning(txn)
    .await?;
    Ok(())
}

// **< set_table_density >**************************************************************************

/// Guarda la densidad de las tablas de los listados que eligió el propio usuario en el selector de
/// un `ListView`, para dársela en sus próximas sesiones. Si ya la tenía, no escribe nada; si no, la
/// escribe en una transacción, en la que se entrega el cambio a los auditores como hecho por él.
pub(crate) async fn set_table_density(
    user_id: i32,
    density: table::Density,
) -> Result<(), AuthError> {
    let name = density.as_str();
    transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            let before = UserState::locked(txn, user_id).await?;
            user::Entity::update_many()
                .col_expr(user::Column::TableDensity, query::Expr::value(name))
                .col_expr(user::Column::UpdatedAt, query::Expr::value(Utc::now()))
                .filter(user::Column::Id.eq(user_id))
                .filter(
                    query::Condition::any()
                        .add(user::Column::TableDensity.is_null())
                        .add(user::Column::TableDensity.ne(name)),
                )
                .exec(txn)
                .await?;
            let after = UserState::read(txn, user_id).await?;
            let change = trail::user_change(Some(&before), &after);
            trail::deliver(txn, Some(user_id), change).await?;
            Ok(())
        })
    })
    .await
    .map_err(flatten_txn_err)
}

// **< set_user_status >****************************************************************************

/// Cambia el estado de la cuenta. Rechaza que un usuario se bloquee a sí mismo o bloquee al último
/// administrador activo (ver `ensure_not_last_administrator()`). Al bloquear, invalida todas las
/// sesiones activas del usuario, en la misma transacción, en la que se entrega el cambio a los
/// auditores como hecho por `acting_user_id`. La cuenta de un administrador sólo la cambia otro
/// ([`AuthError::AdministratorAccount`]).
pub(crate) async fn set_user_status(
    user_id: i32,
    new_status: account::Status,
    acting_user_id: i32,
) -> Result<(), AuthError> {
    find_user(user_id).await?;

    if new_status == account::Status::Blocked && user_id == acting_user_id {
        return Err(AuthError::CannotBlockSelf);
    }

    let now = Utc::now();
    let blocking = new_status == account::Status::Blocked;
    let before = transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            if blocking {
                ensure_not_last_administrator(txn, user_id).await?;
            }
            let before = UserState::locked(txn, user_id).await?;
            ensure_manageable(txn, &before, acting_user_id).await?;
            user::ActiveModel {
                id: Set(user_id),
                status: Set(new_status.as_i16()),
                updated_at: Set(now),
                ..Default::default()
            }
            .update(txn)
            .await?;
            if blocking {
                session::destroy_user_sessions(txn, user_id).await?;
            }
            let after = UserState::read(txn, user_id).await?;
            let change = trail::user_change(Some(&before), &after);
            trail::deliver(txn, Some(acting_user_id), change).await?;
            Ok(before.status())
        })
    })
    .await
    .map_err(flatten_txn_err)?;
    if before != new_status {
        crate::actions::AfterUserStatusChanged::dispatch(user_id, before, new_status);
    }

    Ok(())
}

// **< set_user_admin >*****************************************************************************

/// Concede o revoca el acceso total (`is_admin`). No es un permiso del catálogo: sólo un
/// administrador puede concederlo o revocarlo (el handler comprueba `account.is_admin()`
/// directamente, sin pasar por `require_permission`).
///
/// Rechaza que un administrador se automodifique el flag, y revocárselo al último administrador
/// activo (ver `ensure_not_last_administrator()`): uno a uno no puede ocurrir, porque sólo un
/// administrador lo revoca y nunca a sí mismo, pero sí con dos que se lo revocan a la vez el uno al
/// otro.
///
/// Tampoco concede el acceso total a una cuenta vinculada a un proveedor de autenticación
/// ([`AuthError::ProtectedAccount`]): quien controlara la persona en el proveedor lo tendría. Hay
/// que desvincularla antes, igual que un proveedor nunca vincula una cuenta de administrador.
///
/// El cambio se entrega a los auditores, como hecho por `acting_user_id`, en su transacción.
pub(crate) async fn set_user_admin(
    user_id: i32,
    is_admin: bool,
    acting_user_id: i32,
) -> Result<(), AuthError> {
    find_user(user_id).await?;

    if user_id == acting_user_id {
        return Err(AuthError::CannotModifyOwnAdminFlag);
    }

    let now = Utc::now();
    transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            if !is_admin {
                ensure_not_last_administrator(txn, user_id).await?;
            }
            // Con la cuenta bloqueada, ningún proveedor la vincula entretanto.
            let before = UserState::locked(txn, user_id).await?;
            if is_admin && before.is_linked() {
                return Err(AuthError::ProtectedAccount);
            }
            user::ActiveModel {
                id: Set(user_id),
                is_admin: Set(is_admin),
                updated_at: Set(now),
                ..Default::default()
            }
            .update(txn)
            .await?;
            let after = UserState::read(txn, user_id).await?;
            let change = trail::user_change(Some(&before), &after);
            trail::deliver(txn, Some(acting_user_id), change).await?;
            Ok(())
        })
    })
    .await
    .map_err(flatten_txn_err)
}

// **< admin_reset_password >***********************************************************************

/// Restablece la contraseña de un usuario como acción administrativa, invalida sus sesiones
/// activas, levanta el bloqueo temporal por intentos fallidos, descarta el cambio de email que
/// tuviera pendiente (ver `auth::cancel_email_change()`) y anula los enlaces de recuperación que
/// tuviera sin usar. Todo en una sola transacción, en la que se entrega el cambio a los auditores
/// como hecho por `acting_user_id`: si algo falla, la contraseña no cambia y las sesiones siguen
/// como estaban. La de un administrador sólo la restablece otro
/// ([`AuthError::AdministratorAccount`]). Devuelve la cuenta, para avisar del cambio a su
/// dirección.
pub(crate) async fn admin_reset_password(
    user_id: i32,
    new_password: &str,
    acting_user_id: i32,
) -> Result<user::Model, AuthError> {
    let user_model = find_user(user_id).await?;
    password::validate_strength(new_password)?;
    let hash = password::hash_password_async(new_password).await?;

    let now = Utc::now();
    transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            let before = UserState::locked(txn, user_id).await?;
            ensure_manageable(txn, &before, acting_user_id).await?;
            user::ActiveModel {
                id: Set(user_id),
                password_hash: Set(hash),
                failed_login_count: Set(0),
                failed_login_at: Set(None),
                locked_until: Set(None),
                updated_at: Set(now),
                ..Default::default()
            }
            .update(txn)
            .await?;
            session::destroy_user_sessions(txn, user_id).await?;
            crate::auth::cancel_email_change(txn, user_id).await?;
            // Un enlace de recuperación pedido antes no debe deshacer el cambio.
            crate::token::revoke_tokens(txn, user_id, crate::token::TokenKind::PasswordReset)
                .await?;
            let after = UserState::read(txn, user_id).await?;
            let change = trail::user_change(Some(&before), &after);
            trail::deliver(txn, Some(acting_user_id), change).await?;
            Ok(())
        })
    })
    .await
    .map_err(flatten_txn_err)?;
    crate::throttle::forget_account(&user_model.username, &user_model.email);
    Ok(user_model)
}

// **< HELPERS >************************************************************************************

// Devuelve el idioma sin espacios, tal como debe guardarse. Ha de ser uno de los identificadores
// que ofrece el selector (`Locale::supported_languages()`); uno ausente o en blanco es válido y
// devuelve `None`: equivale a usar el predeterminado de la aplicación.
pub(crate) fn validate_language(language: Option<&str>) -> Result<Option<&str>, AuthError> {
    let language = language.and_then(util::non_blank);
    if let Some(code) = language
        && !Locale::supported_languages()
            .iter()
            .any(|(langid, _)| langid.to_string() == code)
    {
        return Err(AuthError::InvalidLanguage);
    }
    Ok(language)
}

// Devuelve el nombre corto del tema tal como debe guardarse, el que declara el propio tema aunque
// llegue con otras mayúsculas. Ha de ser uno de los temas habilitados; uno ausente o en blanco es
// válido y devuelve `None`: equivale a usar el predeterminado de la aplicación.
pub(crate) fn validate_theme(theme: Option<&str>) -> Result<Option<&'static str>, AuthError> {
    match theme.and_then(util::non_blank) {
        Some(name) => theme_by_short_name(name)
            .map(|theme| Some(theme.short_name()))
            .ok_or(AuthError::InvalidTheme),
        None => Ok(None),
    }
}

// Devuelve la zona sin espacios, tal como debe guardarse. Ha de ser una de las que ofrece el
// selector (`Timezone::supported_by_region()`); una ausente o en blanco es válida y devuelve
// `None`: equivale a usar la predeterminada de la aplicación.
pub(crate) fn validate_timezone(timezone: Option<&str>) -> Result<Option<&str>, AuthError> {
    let timezone = timezone.and_then(util::non_blank);
    if let Some(tz) = timezone
        && !Timezone::supported_by_region()
            .iter()
            .any(|(_, names)| names.contains(&tz))
    {
        return Err(AuthError::InvalidTimezone);
    }
    Ok(timezone)
}

// Acepta una zona que ya no se ofrece si es la que el usuario tenía guardada (`current`): el
// selector la sigue mostrando para que volver a guardar el formulario sin tocarla no la descarte.
fn keep_current_timezone<'a>(
    timezone: Option<&'a str>,
    current: Option<&str>,
) -> Result<Option<&'a str>, AuthError> {
    let timezone = timezone.and_then(util::non_blank);
    if timezone.is_some() && timezone == current {
        Ok(timezone)
    } else {
        Err(AuthError::InvalidTimezone)
    }
}

// Comprueba que no exista otra cuenta con el mismo nombre de usuario o con uno que se confunda con
// él: los dos casos comparten el esqueleto.
pub(crate) async fn ensure_username_available(
    db: &impl ConnectionTrait,
    username: &Username,
    exclude_id: Option<i32>,
) -> Result<(), AuthError> {
    let mut query =
        user::Entity::find().filter(user::Column::UsernameSkeleton.eq(username.skeleton()));
    if let Some(id) = exclude_id {
        query = query.filter(user::Column::Id.ne(id));
    }
    if query.one(db).await?.is_some() {
        return Err(AuthError::UsernameTaken);
    }
    Ok(())
}

// Comprueba que no exista otra cuenta con el mismo email, sin distinguir mayúsculas.
pub(crate) async fn ensure_email_available(
    db: &impl ConnectionTrait,
    email: &Email,
    exclude_id: Option<i32>,
) -> Result<(), AuthError> {
    let mut query = user::Entity::find().filter(user::Column::EmailKey.eq(email.key()));
    if let Some(id) = exclude_id {
        query = query.filter(user::Column::Id.ne(id));
    }
    if query.one(db).await?.is_some() {
        return Err(AuthError::EmailTaken);
    }
    Ok(())
}

// Traduce el error al guardar una cuenta si otra petición ha ocupado el nombre de usuario o el
// email entre la comprobación (`ensure_username_available()`, `ensure_email_available()`) y la
// escritura. Ante la violación de un índice único repite la comprobación, para devolver
// `UsernameTaken` o `EmailTaken` en lugar de un error interno; cualquier otro error se devuelve tal
// cual. La repite con `db`: `dbconn()` si la transacción de la escritura ya se ha deshecho, o esa
// transacción si sigue abierta (sólo se deshizo el paso que falló).
pub(crate) async fn taken_on_conflict(
    db: &impl ConnectionTrait,
    err: AuthError,
    username: Option<&Username>,
    email: &Email,
    exclude_id: Option<i32>,
) -> AuthError {
    let AuthError::Database(db_err) = &err else {
        return err;
    };
    if !db_err.is_unique_violation() {
        return err;
    }
    if let Some(username) = username
        && let Err(taken) = ensure_username_available(db, username, exclude_id).await
    {
        return taken;
    }
    match ensure_email_available(db, email, exclude_id).await {
        Err(taken) => taken,
        Ok(()) => err,
    }
}

// Que la cuenta `user_id` no sea el único administrador activo, antes de bloquearla o de revocarle
// el acceso total: la aplicación se quedaría sin ninguno. Bloquea antes, en orden y antes que la
// propia cuenta, las filas de los administradores activos, así que dos administradores que se
// bloquean a la vez el uno al otro se suceden, y el segundo ya no cuenta al primero.
async fn ensure_not_last_administrator(
    txn: &DatabaseTransaction,
    user_id: i32,
) -> Result<(), AuthError> {
    let active: Vec<i32> = user::Entity::find()
        .select_only()
        .column(user::Column::Id)
        .filter(user::Column::IsAdmin.eq(true))
        .filter(user::Column::Status.eq(account::Status::Active.as_i16()))
        .order_by(user::Column::Id, query::Order::Asc)
        .lock(trail::modify_lock(txn.get_database_backend()))
        .into_tuple()
        .all(txn)
        .await?;
    if active == [user_id] {
        return Err(AuthError::LastAdministrator);
    }
    Ok(())
}

// La cuenta de un administrador sólo la gestiona otro administrador (o ella misma). Lo comprueba
// también el handler (`require_manageable()`), pero antes de abrir la transacción: aquí se repite
// con la cuenta ya bloqueada, por si ha recibido el acceso total entretanto.
async fn ensure_manageable(
    txn: &DatabaseTransaction,
    account: &UserState,
    acting_user_id: i32,
) -> Result<(), AuthError> {
    if !account.is_admin() {
        return Ok(());
    }
    let acting_is_admin = user::Entity::find_by_id(acting_user_id)
        .one(txn)
        .await?
        .is_some_and(|acting| acting.is_admin);
    if acting_is_admin {
        Ok(())
    } else {
        Err(AuthError::AdministratorAccount)
    }
}
