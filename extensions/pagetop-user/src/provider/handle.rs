use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use crate::account;
use crate::actions::AfterUserStatusChanged;
use crate::config;
use crate::entity::{role, session, user, user_identity, user_role, user_token};
use crate::error::AuthError;
use crate::identity::{self, Email, Username};
use crate::password::UNUSABLE_HASH;
use crate::provider::UserRef;
use crate::provider::policy::UserField;
use crate::service::user_admin::{
    ensure_email_available, ensure_username_available, taken_on_conflict,
};
use crate::trail::{self, UserState};

// **< Funciones públicas de consulta >*************************************************************

/// Comprueba que `username` es un nombre de usuario válido.
///
/// Aplica la política de identidad configurada ([`IdentityPolicy`](crate::config::IdentityPolicy))
/// y lo devuelve normalizado, tal como se guardaría. No comprueba si está en uso.
pub fn validate_username(username: &str) -> Result<String, AuthError> {
    identity::username(username, config::SETTINGS.identity_policy, None)
        .map(|u| u.value().to_owned())
}

/// Cuenta que se busca con lo que se teclea para iniciar sesión.
///
/// Por email si lleva `@` y por nombre de usuario si no, sin distinguir mayúsculas.
pub async fn find_user_by_login(identifier: &str) -> Result<Option<UserRef>, AuthError> {
    let filter = if identifier.contains('@') {
        user::Column::EmailKey.eq(identity::email_key(identifier))
    } else {
        user::Column::UsernameKey.eq(identity::username_key(identifier))
    };
    Ok(user::Entity::find()
        .filter(filter)
        .one(dbconn())
        .await?
        .map(|user| UserRef::from(&user)))
}

/// Identificador del rol con ese nombre interno (*machine name*), si existe.
pub async fn find_role_by_machine_name(machine_name: &str) -> Result<Option<i32>, AuthError> {
    Ok(role::Entity::find()
        .filter(role::Column::MachineName.eq(machine_name))
        .one(dbconn())
        .await?
        .map(|role| role.id))
}

// **< Datos de las operaciones >*******************************************************************

/// Datos de una cuenta nueva creada por un proveedor.
///
/// Usado en [`ProviderHandle::begin_create()`].
#[derive(Clone, Debug)]
pub struct ExternalUserData {
    username: String,
    email: String,
    email_verified: bool,
    display_name: Option<String>,
    status: account::Status,
}

impl ExternalUserData {
    /// Cuenta activa con ese nombre de usuario y email, sin verificar.
    pub fn new(username: impl Into<String>, email: impl Into<String>) -> Self {
        ExternalUserData {
            username: username.into(),
            email: email.into(),
            email_verified: false,
            display_name: None,
            status: account::Status::Active,
        }
    }

    /// Da el email por verificado: el proveedor responde de él (p. ej. lo gestiona el
    /// departamento de sistemas).
    pub fn with_email_verified(mut self, verified: bool) -> Self {
        self.email_verified = verified;
        self
    }

    /// Nombre visible (ver [`ProviderHandle::begin_create()`]).
    pub fn with_display_name(mut self, display_name: impl Into<Option<String>>) -> Self {
        self.display_name = display_name.into();
        self
    }

    /// Estado inicial: [`Active`](account::Status::Active), por defecto, o
    /// [`AwaitingApproval`](account::Status::AwaitingApproval).
    pub fn with_status(mut self, status: account::Status) -> Self {
        self.status = status;
        self
    }
}

/// Cambios en los datos de una cuenta.
///
/// Usado en [`AccountTransaction::update_user()`].
///
/// Sólo se tocan los campos indicados. En los opcionales, `None` borra el valor guardado.
#[derive(AutoDefault, Clone, Debug)]
pub struct ExternalUserUpdate {
    email: Option<(String, bool)>,
    display_name: Option<Option<String>>,
    about: Option<Option<String>>,
    language: Option<Option<String>>,
    timezone: Option<Option<String>>,
    theme: Option<Option<String>>,
}

impl ExternalUserUpdate {
    /// Sin cambios.
    pub fn new() -> Self {
        Self::default()
    }

    /// Nuevo email, y si se da por verificado.
    pub fn with_email(mut self, email: impl Into<String>, verified: bool) -> Self {
        self.email = Some((email.into(), verified));
        self
    }

    /// Nuevo nombre visible.
    pub fn with_display_name(mut self, value: Option<String>) -> Self {
        self.display_name = Some(value);
        self
    }

    /// Nuevo texto «Sobre mí».
    pub fn with_about(mut self, value: Option<String>) -> Self {
        self.about = Some(value);
        self
    }

    /// Nuevo idioma (identificador BCP 47 de los que ofrece la aplicación).
    pub fn with_language(mut self, value: Option<String>) -> Self {
        self.language = Some(value);
        self
    }

    /// Nueva zona horaria (identificador IANA de los que ofrece la aplicación).
    pub fn with_timezone(mut self, value: Option<String>) -> Self {
        self.timezone = Some(value);
        self
    }

    /// Nuevo tema (nombre corto de un tema habilitado).
    pub fn with_theme(mut self, value: Option<String>) -> Self {
        self.theme = Some(value);
        self
    }
}

/// Resultado de [`AccountTransaction::update_user()`].
#[derive(Debug, Default, Getters)]
pub struct UpdateReport {
    /// Si ha cambiado algún dato.
    #[getters(copy)]
    changed: bool,
    /// Campos que no se han aplicado, con el motivo (un valor no válido o un email en uso). El
    /// resto se aplica igualmente.
    rejected: Vec<(UserField, AuthError)>,
}

// **< ProviderHandle >*****************************************************************************

/// API privilegiada de esta extensión para un proveedor de autenticación.
///
/// Consulta las cuentas vinculadas al proveedor y abre las transacciones con las que las crea, las
/// vincula con su identidad externa y cambia sus datos, su estado, sus roles y sus sesiones (ver
/// [`AccountTransaction`]). Sólo la tienen los proveedores activos: esta extensión la entrega a
/// cada uno, una vez, con [`AuthProvider::attach()`](super::AuthProvider::attach).
///
/// # Seguridad
///
/// **Qué protege.** Estas operaciones no son funciones públicas del *crate*, sino métodos de un
/// objeto que sólo esta extensión puede construir, ligado al identificador de un proveedor. Así las
/// reglas que impiden apropiarse de una cuenta viven en un único sitio y ningún proveedor las
/// puede saltar, aunque tenga un error:
///
/// - La transacción sobre una cuenta existente ([`begin()`](Self::begin)) comprueba primero, con la
///   cuenta ya bloqueada, que está vinculada a **este** proveedor; si no, falla con
///   [`AuthError::NotOwnedByProvider`]. Un proveedor no puede tocar cuentas locales ni las de otro
///   proveedor.
/// - Una cuenta existente sólo se vincula si un administrador lo ha permitido antes para esa
///   persona (una identidad pendiente de este proveedor), nunca si es de administrador, y al
///   vincularla deja de valer su contraseña local, se cierran sus sesiones y se anulan sus enlaces
///   de un solo uso ([`begin_link()`](Self::begin_link)).
/// - No hay forma de conceder el acceso total (`is_admin`), ni de leer o fijar contraseñas, ni de
///   abrir sesiones; los roles de sistema no se pueden asignar, y una cuenta de administrador no se
///   puede bloquear.
/// - Un proveedor declarado que no figura en
///   [`sources`](crate::config::LoginSettings::sources) no la recibe.
///
/// No tiene constructor público ni implementa `Clone`, `Default` ni `Deserialize`:
///
/// ```rust,compile_fail
/// use pagetop_user::provider::*;
///
/// let handle = ProviderHandle { provider: "mine" };
/// ```
///
/// **Qué no protege.** No es una barrera frente a código malicioso compilado en la misma
/// aplicación, que podría acceder a la base de datos directamente. Protege de errores, no de un
/// atacante con acceso al código.
pub struct ProviderHandle {
    provider: &'static str,
}

impl ProviderHandle {
    // Sólo esta extensión la construye, en `provider::initialize()`. NO hacerla pública ni añadir
    // `Clone`, `Default` o `Deserialize` al tipo: cualquier copia fuera de su proveedor permitiría
    // saltarse las comprobaciones de ámbito.
    pub(crate) fn issue(provider: &'static str) -> Self {
        ProviderHandle { provider }
    }

    // **< Consultas >******************************************************************************

    /// Cuenta vinculada a este proveedor con esa clave externa, la forma normalizada del
    /// identificador con la que se creó o se vinculó.
    pub async fn find_user(&self, external_key: &str) -> Result<Option<UserRef>, AuthError> {
        let found = user_identity::Entity::find()
            .filter(user_identity::Column::Provider.eq(self.provider))
            .filter(user_identity::Column::ExternalKey.eq(external_key))
            .filter(user_identity::Column::Pending.eq(false))
            .find_also_related(user::Entity)
            .one(dbconn())
            .await?;
        Ok(found
            .and_then(|(_, user)| user)
            .map(|user| UserRef::from(&user)))
    }

    /// Cuentas con una identidad pendiente de este proveedor que esperan a la persona con ese
    /// nombre de usuario o email (se compara sin distinguir mayúsculas). Normalmente una o
    /// ninguna; más de una es un conflicto que debe resolver el proveedor.
    pub async fn find_pending(&self, expected: &str) -> Result<Vec<UserRef>, AuthError> {
        let rows = user_identity::Entity::find()
            .filter(user_identity::Column::Provider.eq(self.provider))
            .filter(user_identity::Column::Pending.eq(true))
            .filter(user_identity::Column::ExpectedKey.eq(expected_key(expected)))
            .find_also_related(user::Entity)
            .all(dbconn())
            .await?;
        Ok(rows
            .into_iter()
            .filter_map(|(_, user)| user)
            .map(|user| UserRef::from(&user))
            .collect())
    }

    /// Cuenta vinculada a este proveedor.
    pub async fn user(&self, user_id: i32) -> Result<UserRef, AuthError> {
        owned_identity(dbconn(), self.provider, user_id).await?;
        Ok(UserRef::from(&find_user(dbconn(), user_id).await?))
    }

    /// Cuentas vinculadas a este proveedor con alguna sesión abierta.
    pub async fn users_with_live_sessions(&self) -> Result<Vec<i32>, AuthError> {
        Ok(session::Entity::find()
            .select_only()
            .column(session::Column::UserId)
            .distinct()
            .filter(session::Column::ExpiresAt.gt(Utc::now()))
            .filter(
                session::Column::UserId.in_subquery(
                    query::Query::select()
                        .column(user_identity::Column::UserId)
                        .from(user_identity::Entity)
                        .and_where(user_identity::Column::Provider.eq(self.provider))
                        .and_where(user_identity::Column::Pending.eq(false))
                        .to_owned(),
                ),
            )
            .into_tuple::<i32>()
            .all(dbconn())
            .await?)
    }

    // **< Transacciones >**************************************************************************

    /// Abre una transacción sobre una cuenta vinculada a este proveedor.
    ///
    /// Bloquea la cuenta hasta el final de la transacción y comprueba, ya bloqueada, que es de este
    /// proveedor. `by` es el administrador que decide los cambios, si lo hay (p. ej. al desvincular
    /// la cuenta desde su ficha), para la auditoría; `None` si vienen del proveedor, aunque sea un
    /// administrador quien lance la sincronización.
    ///
    /// Falla con [`AuthError::UserNotFound`] si la cuenta no existe y con
    /// [`AuthError::NotOwnedByProvider`] si no está vinculada a este proveedor.
    pub async fn begin(
        &self,
        user_id: i32,
        by: Option<i32>,
    ) -> Result<AccountTransaction, AuthError> {
        let txn = begin_write().await?;
        let before = UserState::locked(&txn, user_id).await?;
        let identity = owned_identity(&txn, self.provider, user_id).await?;
        Ok(AccountTransaction {
            provider: self.provider,
            txn,
            user_id,
            identity_id: identity.id,
            by,
            before: Some(before),
            linked: true,
            notes: Vec::new(),
        })
    }

    /// Abre una transacción con una cuenta nueva vinculada a este proveedor.
    ///
    /// La cuenta no tiene contraseña local (no se puede entrar con ninguna). El nombre de usuario
    /// debe cumplir la política de identidad, y ni él (ni uno que se confunda con él) ni el email
    /// pueden estar en uso. El nombre visible se guarda como en los formularios, sin espacios en
    /// los extremos (en blanco, la cuenta queda sin él), y uno más largo de lo que admiten falla
    /// con [`AuthError::DisplayNameTooLong`]. El estado sólo puede ser [`account::Status::Active`]
    /// o [`account::Status::AwaitingApproval`]. La cuenta y su identidad sólo existen si se
    /// confirma la transacción, y la auditoría la recibe como un alta hecha por el sistema.
    ///
    /// Falla con [`AuthError::IdentityTaken`] si otra cuenta ya está vinculada a esa identidad
    /// (p. ej. dos inicios de sesión simultáneos de la misma persona): basta con buscarla de nuevo.
    pub async fn begin_create(
        &self,
        external_id: &str,
        external_key: &str,
        data: ExternalUserData,
    ) -> Result<AccountTransaction, AuthError> {
        if !matches!(
            data.status,
            account::Status::Active | account::Status::AwaitingApproval
        ) {
            return Err(AuthError::InvalidStatus);
        }
        let username = identity::username(&data.username, config::SETTINGS.identity_policy, None)?;
        let email = identity::email(&data.email)?;
        // Como lo guardan los formularios: sin espacios en los extremos y, en blanco, `NULL`.
        let display_name = data
            .display_name
            .as_deref()
            .and_then(util::non_blank)
            .map(str::to_owned);
        let display_name = normalized_field(UserField::DisplayName, display_name)?;
        ensure_username_available(dbconn(), &username, None).await?;
        ensure_email_available(dbconn(), &email, None).await?;
        if self.find_user(external_key).await?.is_some() {
            return Err(AuthError::IdentityTaken);
        }

        let now = Utc::now();
        let mut new_user = user::ActiveModel {
            id: ActiveValue::NotSet,
            email_verified_at: Set(data.email_verified.then_some(now)),
            password_hash: Set(UNUSABLE_HASH.to_owned()),
            status: Set(data.status.as_i16()),
            display_name: Set(display_name),
            failed_login_count: Set(0),
            is_admin: Set(false),
            created_at: Set(now),
            updated_at: Set(now),
            ..Default::default()
        };
        username.set_on(&mut new_user);
        email.set_on(&mut new_user);
        let identity = user_identity::ActiveModel {
            id: ActiveValue::NotSet,
            user_id: ActiveValue::NotSet,
            provider: Set(self.provider.to_owned()),
            external_id: Set(Some(external_id.to_owned())),
            external_key: Set(Some(external_key.to_owned())),
            pending: Set(false),
            expected_key: Set(None),
            created_at: Set(now),
            linked_at: Set(Some(now)),
            last_login_at: Set(None),
        };

        let txn = begin_write().await?;
        let (user_id, identity_id) = match insert_account(&txn, new_user, identity).await {
            Ok(ids) => ids,
            Err(err) => {
                txn.rollback().await?;
                if self.find_user(external_key).await?.is_some() {
                    return Err(AuthError::IdentityTaken);
                }
                return Err(taken_on_conflict(dbconn(), err, Some(&username), &email, None).await);
            }
        };
        let status = if data.status == account::Status::Active {
            "active"
        } else {
            "awaiting approval"
        };
        Ok(AccountTransaction {
            provider: self.provider,
            txn,
            user_id,
            identity_id,
            by: None,
            before: None,
            linked: true,
            notes: vec![format!("created user {user_id} ({status})")],
        })
    }

    /// Abre una transacción vinculando una cuenta existente con una identidad de este proveedor.
    ///
    /// Sólo si un administrador lo ha permitido (la cuenta tiene una identidad **pendiente** de
    /// este proveedor) para esta persona, y nunca en una cuenta de administrador. `person` son los
    /// nombres de usuario o emails con los que el proveedor conoce a la persona (los mismos con los
    /// que la buscó en [`find_pending()`](Self::find_pending)); alguno debe ser el que espera la
    /// identidad pendiente, sin distinguir mayúsculas. Al vincularla, su contraseña local deja de
    /// valer, se cierran todas sus sesiones, se anulan sus enlaces de recuperación, verificación y
    /// cambio de email sin usar, y se descarta el cambio de email pendiente: quien la usara hasta
    /// ahora no debe conservar el acceso. Todo ello, sólo si se confirma la transacción; la
    /// auditoría lo recibe como hecho por el sistema.
    ///
    /// Falla con [`AuthError::UserNotFound`] si la cuenta no existe, con
    /// [`AuthError::NotPendingIdentity`] si no tiene esa identidad pendiente o espera a otra
    /// persona, con [`AuthError::ProtectedAccount`] si es de administrador y con
    /// [`AuthError::IdentityTaken`] si otra cuenta ya está vinculada a esa identidad.
    pub async fn begin_link(
        &self,
        user_id: i32,
        person: &[&str],
        external_id: &str,
        external_key: &str,
    ) -> Result<AccountTransaction, AuthError> {
        let txn = begin_write().await?;
        // Todo se comprueba con la cuenta bloqueada: entretanto, nadie le concede el acceso total
        // ni cambia o retira la marca del administrador.
        let before = UserState::locked(&txn, user_id).await?;
        let Some(pending) = user_identity::Entity::find()
            .filter(user_identity::Column::Provider.eq(self.provider))
            .filter(user_identity::Column::UserId.eq(user_id))
            .filter(user_identity::Column::Pending.eq(true))
            .one(&txn)
            .await?
        else {
            return Err(AuthError::NotPendingIdentity);
        };
        // La marca del administrador es para una persona concreta: un proveedor con un error no
        // debe poder dar la cuenta a otra.
        let expected = pending.expected_key.as_deref();
        if !person
            .iter()
            .any(|value| expected == Some(expected_key(value).as_str()))
        {
            return Err(AuthError::NotPendingIdentity);
        }
        if before.is_admin() {
            return Err(AuthError::ProtectedAccount);
        }
        let taken = user_identity::Entity::find()
            .filter(user_identity::Column::Provider.eq(self.provider))
            .filter(user_identity::Column::ExternalKey.eq(external_key))
            .filter(user_identity::Column::Pending.eq(false))
            .count(&txn)
            .await?;
        if taken > 0 {
            return Err(AuthError::IdentityTaken);
        }
        let now = Utc::now();
        let linked = user_identity::ActiveModel {
            id: Set(pending.id),
            external_id: Set(Some(external_id.to_owned())),
            external_key: Set(Some(external_key.to_owned())),
            pending: Set(false),
            expected_key: Set(None),
            linked_at: Set(Some(now)),
            ..Default::default()
        }
        .update(&txn)
        .await;
        match linked {
            Err(err) if err.is_unique_violation() => return Err(AuthError::IdentityTaken),
            linked => linked?,
        };
        take_over(&txn, user_id, now).await?;
        Ok(AccountTransaction {
            provider: self.provider,
            txn,
            user_id,
            identity_id: pending.id,
            by: None,
            before: Some(before),
            linked: true,
            notes: vec![format!("linked user {user_id}")],
        })
    }
}

// Inserta la cuenta de un alta y su identidad, y devuelve sus identificadores.
async fn insert_account(
    txn: &DatabaseTransaction,
    user: user::ActiveModel,
    mut identity: user_identity::ActiveModel,
) -> Result<(i32, i32), AuthError> {
    let user_id = user::Entity::insert(user).exec(txn).await?.last_insert_id;
    identity.user_id = Set(user_id);
    let identity_id = user_identity::Entity::insert(identity)
        .exec(txn)
        .await?
        .last_insert_id;
    Ok((user_id, identity_id))
}

// **< AccountTransaction >*************************************************************************

/// Transacción de un proveedor sobre una cuenta vinculada a él.
///
/// La abren [`ProviderHandle::begin()`], [`begin_create()`](ProviderHandle::begin_create) y
/// [`begin_link()`](ProviderHandle::begin_link), con la cuenta bloqueada hasta el final. Sus pasos
/// cambian la cuenta con las reglas de [`ProviderHandle`], y [`txn()`](Self::txn) da la transacción
/// para que el proveedor escriba en ella sus propias tablas. [`commit()`](Self::commit) lo confirma
/// todo junto; si la transacción se descarta sin confirmarla (p. ej. al propagar un error con `?`),
/// no queda nada de ella: ni la cuenta a medio cambiar ni los datos del proveedor sin la cuenta.
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// # use pagetop_seaorm::db::*;
/// use pagetop_user::prelude::*;
/// use pagetop_user::provider::*;
///
/// # async fn delete_own_row(txn: &DatabaseTransaction, user_id: i32) -> Result<(), DbErr> {
/// #     Ok(())
/// # }
/// // Desvincula una cuenta: le retira los roles que gestiona el proveedor y borra los datos que
/// // guarda de ella, todo o nada.
/// async fn unlink(
///     handle: &ProviderHandle,
///     user_id: i32,
///     by: i32,
///     managed_roles: &[i32],
/// ) -> Result<(), AuthError> {
///     let mut account = handle.begin(user_id, Some(by)).await?;
///     account.revoke_roles(managed_roles).await?;
///     account.unlink_identity().await?;
///     delete_own_row(account.txn(), user_id).await?;
///     account.commit().await
/// }
/// ```
///
/// # Pasos
///
/// Cada paso se aplica entero o no se aplica: si falla, se deshace sólo él y la transacción sigue
/// abierta. Lo habitual es propagar el error y descartarla, pero el proveedor puede seguir y
/// confirmar lo demás (p. ej. si el nombre nuevo de una persona ya lo usa otra cuenta, conservar el
/// anterior y aplicar el resto de cambios).
///
/// Tras [`unlink_identity()`](Self::unlink_identity), la cuenta ya no es de este proveedor: los
/// pasos siguientes fallan con [`AuthError::NotOwnedByProvider`].
///
/// # Mientras está abierta
///
/// La cuenta sigue bloqueada (con SQLite, toda la base de datos para escribir: ver
/// [`begin_write()`](pagetop_seaorm::db::begin_write)) y la transacción ocupa una conexión con la
/// base de datos, así que:
///
/// - Lo que haga falta de fuera (del directorio, de otro servicio...) se obtiene **antes** de
///   abrirla. Dentro, nada de llamadas por la red ni otras esperas.
/// - Todo se lee y se escribe con [`txn()`](Self::txn), nunca con `dbconn()` ni con las consultas
///   de [`ProviderHandle`], que van por otra conexión: no ven lo que lleva hecho la transacción, y
///   escribir por otra conexión en lo que la transacción tiene bloqueado (o abrir otra transacción
///   sobre la misma cuenta; con SQLite, cualquier otra que escriba) se queda esperando a que
///   termine, y no terminará mientras tanto.
///
/// # Al confirmar
///
/// [`commit()`](Self::commit) entrega a los auditores de la aplicación (ver
/// [`pagetop_seaorm::db::audit`]) todo lo que ha cambiado en la cuenta como **un solo cambio**, en
/// la misma transacción: si no se puede auditar, no se confirma nada. Lo hace quien se indicó en
/// [`ProviderHandle::begin()`]; las altas y las vinculaciones, el sistema (sin usuario). Después
/// deja en las trazas lo hecho, con el identificador del proveedor, y si ha cambiado el estado de
/// la cuenta lo anuncia con [`AfterUserStatusChanged`].
#[must_use = "the changes are rolled back unless the transaction is committed"]
pub struct AccountTransaction {
    provider: &'static str,
    txn: DatabaseTransaction,
    user_id: i32,
    identity_id: i32,
    by: Option<i32>,
    // Estado de la cuenta al abrir la transacción, para la auditoría; `None` en un alta.
    before: Option<UserState>,
    // Si la cuenta sigue vinculada a este proveedor: deja de estarlo con `unlink_identity()`.
    linked: bool,
    // Lo hecho, para dejarlo en las trazas al confirmar.
    notes: Vec<String>,
}

impl AccountTransaction {
    /// Identificador de la cuenta.
    pub fn user_id(&self) -> i32 {
        self.user_id
    }

    /// La cuenta, tal como está en la transacción.
    pub async fn user(&self) -> Result<UserRef, AuthError> {
        Ok(UserRef::from(&find_user(&self.txn, self.user_id).await?))
    }

    /// La transacción, para que el proveedor lea y escriba en ella sus propias tablas.
    ///
    /// Las de esta extensión sólo se cambian con los pasos.
    pub fn txn(&self) -> &DatabaseTransaction {
        &self.txn
    }

    // **< Pasos >**********************************************************************************

    /// Anula la contraseña local de la cuenta, como al vincularla.
    ///
    /// También cierra sus sesiones, descarta su cambio de email pendiente y anula todos sus enlaces
    /// sin usar (recuperación, verificación y cambio de email). Para cuando el proveedor vuelve a
    /// gestionar una cuenta que había liberado
    /// ([`AuthProvider::releases()`](super::AuthProvider::releases)) y que mientras tanto recibió
    /// una contraseña local.
    pub async fn disable_password(&mut self) -> Result<(), AuthError> {
        self.ensure_linked()?;
        let user_id = self.user_id;
        self.txn
            .transaction::<_, _, AuthError>(|txn| {
                Box::pin(async move { take_over(txn, user_id, Utc::now()).await })
            })
            .await
            .map_err(flatten_txn_err)?;
        self.notes
            .push(format!("disabled the local password of user {user_id}"));
        Ok(())
    }

    /// Cambia el identificador externo de la cuenta (p. ej. si la persona cambia de nombre).
    ///
    /// Falla con [`AuthError::IdentityTaken`] si otra cuenta ya está vinculada a esa identidad.
    pub async fn update_identity(
        &mut self,
        external_id: &str,
        external_key: &str,
    ) -> Result<(), AuthError> {
        self.ensure_linked()?;
        let model = user_identity::ActiveModel {
            id: Set(self.identity_id),
            external_id: Set(Some(external_id.to_owned())),
            external_key: Set(Some(external_key.to_owned())),
            ..Default::default()
        };
        let result = self
            .txn
            .transaction::<_, _, AuthError>(|txn| {
                Box::pin(async move {
                    model.update(txn).await?;
                    Ok(())
                })
            })
            .await
            .map_err(flatten_txn_err);
        match result {
            Err(AuthError::Database(err)) if err.is_unique_violation() => {
                return Err(AuthError::IdentityTaken);
            }
            result => result?,
        }
        self.notes
            .push(format!("updated the identity of user {}", self.user_id));
        Ok(())
    }

    /// Desvincula la cuenta de este proveedor y cierra sus sesiones.
    ///
    /// La cuenta sigue sin contraseña local: para que pueda volver a entrar, un administrador debe
    /// restablecérsela.
    pub async fn unlink_identity(&mut self) -> Result<(), AuthError> {
        self.ensure_linked()?;
        let (user_id, identity_id) = (self.user_id, self.identity_id);
        self.txn
            .transaction::<_, _, AuthError>(|txn| {
                Box::pin(async move {
                    user_identity::Entity::delete_by_id(identity_id)
                        .exec(txn)
                        .await?;
                    crate::session::destroy_user_sessions(txn, user_id).await?;
                    Ok(())
                })
            })
            .await
            .map_err(flatten_txn_err)?;
        self.linked = false;
        self.notes
            .push(format!("unlinked user {user_id} and closed its sessions"));
        Ok(())
    }

    /// Actualiza los datos indicados de la cuenta.
    ///
    /// Con las mismas validaciones que el formulario del perfil: un valor no válido (o un email que
    /// usa otra cuenta) no se aplica y se anota en el [`UpdateReport`]; el resto se aplica
    /// igualmente.
    ///
    /// Un email nuevo descarta el cambio de email que el usuario tuviera pendiente y anula los
    /// enlaces de recuperación y verificación enviados a la dirección anterior.
    pub async fn update_user(
        &mut self,
        update: ExternalUserUpdate,
    ) -> Result<UpdateReport, AuthError> {
        self.ensure_linked()?;
        let user_id = self.user_id;
        let current = find_user(&self.txn, user_id).await?;
        let mut report = UpdateReport::default();
        let mut model = user::ActiveModel {
            id: Set(user_id),
            ..Default::default()
        };

        let mut new_email = None;
        if let Some((email, verified)) = update.email {
            match identity::email(&email) {
                Ok(email)
                    if *email.key() == current.email_key && email.value() == current.email => {}
                Ok(email) => match ensure_email_available(&self.txn, &email, Some(user_id)).await {
                    Ok(()) => {
                        email.set_on(&mut model);
                        if *email.key() != current.email_key {
                            model.email_verified_at = Set(verified.then(Utc::now));
                        }
                        new_email = Some(email);
                    }
                    Err(err) => report.rejected.push((UserField::Email, err)),
                },
                Err(err) => report.rejected.push((UserField::Email, err)),
            }
        }

        let mut set = |field: UserField,
                       value: Option<Option<String>>,
                       current: &Option<String>,
                       column: &mut ActiveValue<Option<String>>| {
            let Some(value) = value else { return };
            let value = value.and_then(|v| util::non_blank(&v).map(str::to_owned));
            if &value == current {
                return;
            }
            match normalized_field(field, value) {
                Ok(value) => *column = Set(value),
                Err(err) => report.rejected.push((field, err)),
            }
        };
        set(
            UserField::DisplayName,
            update.display_name,
            &current.display_name,
            &mut model.display_name,
        );
        set(
            UserField::About,
            update.about,
            &current.about,
            &mut model.about,
        );
        set(
            UserField::Language,
            update.language,
            &current.language,
            &mut model.language,
        );
        set(
            UserField::Timezone,
            update.timezone,
            &current.timezone,
            &mut model.timezone,
        );
        set(
            UserField::Theme,
            update.theme,
            &current.theme,
            &mut model.theme,
        );

        for (field, err) in &report.rejected {
            trace::warn!(
                "Provider \"{}\" could not set {} of user {user_id}: {err}",
                self.provider,
                field.as_str()
            );
        }
        if !model.is_changed() {
            return Ok(report);
        }
        model.updated_at = Set(Utc::now());
        let email_changed = new_email
            .as_ref()
            .is_some_and(|email| *email.key() != current.email_key);
        let result = self
            .txn
            .transaction::<_, _, AuthError>(|txn| {
                Box::pin(async move {
                    model.update(txn).await?;
                    if email_changed {
                        crate::auth::cancel_email_change(txn, user_id).await?;
                        crate::auth::revoke_address_tokens(txn, user_id).await?;
                    }
                    Ok(())
                })
            })
            .await
            .map_err(flatten_txn_err);
        if let Err(err) = result {
            return Err(match &new_email {
                Some(email) => taken_on_conflict(&self.txn, err, None, email, Some(user_id)).await,
                None => err,
            });
        }
        report.changed = true;
        self.notes.push(format!("updated user {user_id}"));
        if email_changed {
            self.notes
                .push(format!("changed the email of user {user_id}"));
        }
        Ok(report)
    }

    /// Cambia el nombre de usuario de la cuenta.
    ///
    /// El nuevo nombre debe cumplir la política de identidad y no estar en uso (ni uno que se
    /// confunda con él).
    pub async fn rename_user(&mut self, new_username: &str) -> Result<(), AuthError> {
        self.ensure_linked()?;
        let user_id = self.user_id;
        let current = find_user(&self.txn, user_id).await?;
        let username: Username = identity::username(
            new_username,
            config::SETTINGS.identity_policy,
            Some(&current.username_key),
        )?;
        ensure_username_available(&self.txn, &username, Some(user_id)).await?;
        let mut model = user::ActiveModel {
            id: Set(user_id),
            updated_at: Set(Utc::now()),
            ..Default::default()
        };
        username.set_on(&mut model);
        let result = self
            .txn
            .transaction::<_, _, AuthError>(|txn| {
                Box::pin(async move {
                    model.update(txn).await?;
                    Ok(())
                })
            })
            .await
            .map_err(flatten_txn_err);
        if let Err(err) = result {
            let email: Email = identity::email(&current.email)?;
            return Err(
                taken_on_conflict(&self.txn, err, Some(&username), &email, Some(user_id)).await,
            );
        }
        self.notes.push(format!(
            "renamed user {user_id} to \"{}\"",
            username.value()
        ));
        Ok(())
    }

    /// Cambia el estado de la cuenta.
    ///
    /// Si deja de estar activa, se cierran sus sesiones. Nunca bloquea una cuenta de administrador
    /// ([`AuthError::ProtectedAccount`]).
    pub async fn set_status(&mut self, status: account::Status) -> Result<(), AuthError> {
        self.ensure_linked()?;
        let user_id = self.user_id;
        let current = find_user(&self.txn, user_id).await?;
        if current.is_admin && status != account::Status::Active {
            return Err(AuthError::ProtectedAccount);
        }
        let before = account::Status::from_i16(current.status);
        if before == status {
            return Ok(());
        }
        let closes_sessions = status != account::Status::Active;
        self.txn
            .transaction::<_, _, AuthError>(|txn| {
                Box::pin(async move {
                    user::ActiveModel {
                        id: Set(user_id),
                        status: Set(status.as_i16()),
                        updated_at: Set(Utc::now()),
                        ..Default::default()
                    }
                    .update(txn)
                    .await?;
                    if closes_sessions {
                        crate::session::destroy_user_sessions(txn, user_id).await?;
                    }
                    Ok(())
                })
            })
            .await
            .map_err(flatten_txn_err)?;
        self.notes.push(format!(
            "changed the status of user {user_id}: {before:?} -> {status:?}"
        ));
        if closes_sessions {
            self.notes
                .push(format!("closed the sessions of user {user_id}"));
        }
        Ok(())
    }

    /// Cierra todas las sesiones de la cuenta.
    pub async fn destroy_sessions(&mut self) -> Result<(), AuthError> {
        self.ensure_linked()?;
        let user_id = self.user_id;
        self.txn
            .transaction::<_, _, AuthError>(|txn| {
                Box::pin(async move {
                    crate::session::destroy_user_sessions(txn, user_id).await?;
                    Ok(())
                })
            })
            .await
            .map_err(flatten_txn_err)?;
        self.notes
            .push(format!("closed the sessions of user {user_id}"));
        Ok(())
    }

    /// Roles asignados a la cuenta (nunca los de sistema).
    pub async fn role_ids(&self) -> Result<Vec<i32>, AuthError> {
        self.ensure_linked()?;
        role_ids(&self.txn, self.user_id).await
    }

    /// Asigna a la cuenta los roles indicados que aún no tenga, y devuelve los que ha añadido.
    ///
    /// Ignora los roles de sistema y los que no existen.
    pub async fn grant_roles(&mut self, role_ids: &[i32]) -> Result<Vec<i32>, AuthError> {
        let current = self.role_ids().await?;
        let mut wanted: Vec<i32> = role_ids
            .iter()
            .copied()
            .filter(|id| !crate::is_system_role(*id) && !current.contains(id))
            .collect();
        wanted.sort_unstable();
        wanted.dedup();
        if wanted.is_empty() {
            return Ok(wanted);
        }
        let existing: Vec<i32> = role::Entity::find()
            .select_only()
            .column(role::Column::Id)
            .filter(role::Column::Id.is_in(wanted))
            .into_tuple()
            .all(&self.txn)
            .await?;
        if existing.is_empty() {
            return Ok(existing);
        }
        let user_id = self.user_id;
        let rows: Vec<_> = existing
            .iter()
            .map(|&role_id| user_role::ActiveModel {
                user_id: Set(user_id),
                role_id: Set(role_id),
            })
            .collect();
        self.txn
            .transaction::<_, _, AuthError>(|txn| {
                Box::pin(async move {
                    user_role::Entity::insert_many(rows)
                        .exec_without_returning(txn)
                        .await?;
                    Ok(())
                })
            })
            .await
            .map_err(flatten_txn_err)?;
        self.notes
            .push(format!("granted roles {existing:?} to user {user_id}"));
        Ok(existing)
    }

    /// Retira de la cuenta los roles indicados que tenga, y devuelve los que ha quitado.
    ///
    /// Ignora los roles de sistema.
    pub async fn revoke_roles(&mut self, role_ids: &[i32]) -> Result<Vec<i32>, AuthError> {
        let removed: Vec<i32> = self
            .role_ids()
            .await?
            .into_iter()
            .filter(|id| role_ids.contains(id))
            .collect();
        if removed.is_empty() {
            return Ok(removed);
        }
        let (user_id, ids) = (self.user_id, removed.clone());
        self.txn
            .transaction::<_, _, AuthError>(|txn| {
                Box::pin(async move {
                    user_role::Entity::delete_many()
                        .filter(user_role::Column::UserId.eq(user_id))
                        .filter(user_role::Column::RoleId.is_in(ids))
                        .exec(txn)
                        .await?;
                    Ok(())
                })
            })
            .await
            .map_err(flatten_txn_err)?;
        self.notes
            .push(format!("revoked roles {removed:?} from user {user_id}"));
        Ok(removed)
    }

    // **< Confirmación >***************************************************************************

    /// Confirma la transacción.
    ///
    /// Lo que ha cambiado en la cuenta llega a los auditores como un solo cambio. Si falla, no
    /// queda nada de ella.
    pub async fn commit(self) -> Result<(), AuthError> {
        let AccountTransaction {
            provider,
            txn,
            user_id,
            by,
            before,
            notes,
            ..
        } = self;
        let after = UserState::read(&txn, user_id).await?;
        trail::deliver(&txn, by, trail::user_change(before.as_ref(), &after)).await?;
        txn.commit().await?;
        for note in notes {
            trace::info!("Provider \"{provider}\" {note}");
        }
        if let Some(before) = before
            && before.status() != after.status()
        {
            AfterUserStatusChanged::dispatch(user_id, before.status(), after.status());
        }
        Ok(())
    }

    // Tras `unlink_identity()`, la cuenta ya no es de este proveedor.
    fn ensure_linked(&self) -> Result<(), AuthError> {
        if self.linked {
            Ok(())
        } else {
            Err(AuthError::NotOwnedByProvider)
        }
    }
}

// Deja la cuenta sólo en manos del proveedor: sin contraseña local, sin sesiones y sin cambio de
// email ni enlaces pendientes, que valían para la cuenta local.
async fn take_over(
    txn: &DatabaseTransaction,
    user_id: i32,
    now: DateTime<Utc>,
) -> Result<(), AuthError> {
    user::Entity::update_many()
        .col_expr(
            user::Column::PasswordHash,
            query::Expr::value(UNUSABLE_HASH),
        )
        .col_expr(
            user::Column::PendingEmail,
            query::Expr::value(Option::<String>::None),
        )
        .col_expr(user::Column::UpdatedAt, query::Expr::value(now))
        .filter(user::Column::Id.eq(user_id))
        .exec(txn)
        .await?;
    session::Entity::delete_many()
        .filter(session::Column::UserId.eq(user_id))
        .exec(txn)
        .await?;
    user_token::Entity::update_many()
        .col_expr(user_token::Column::ConsumedAt, query::Expr::value(now))
        .col_expr(user_token::Column::UpdatedAt, query::Expr::value(now))
        .filter(user_token::Column::UserId.eq(user_id))
        .filter(user_token::Column::ConsumedAt.is_null())
        .exec(txn)
        .await?;
    Ok(())
}

// **< Identidades pendientes >*********************************************************************

// Clave con la que se espera a una persona en una identidad pendiente: el email o el nombre de
// usuario, normalizados como para buscar la cuenta al iniciar sesión.
pub(crate) fn expected_key(value: &str) -> String {
    identity::login_key(value)
}

// Marca la cuenta para que el proveedor pueda vincularla cuando entre la persona esperada. Sólo lo
// hace un administrador (alta de una cuenta de proveedor, o «Permitir vincular» en su ficha), el
// `acting_user_id` que recibe la auditoría.
pub(crate) async fn allow_linking(
    user_id: i32,
    provider: &str,
    expected: &str,
    acting_user_id: i32,
) -> Result<(), AuthError> {
    let (provider_id, expected_value) = (provider.to_owned(), expected.to_owned());
    transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            // Con la cuenta bloqueada, el proveedor no puede vincularla mientras se marca, ni
            // nadie concederle entretanto el acceso total.
            let before = UserState::locked(txn, user_id).await?;
            if before.is_admin() {
                return Err(AuthError::ProtectedAccount);
            }
            let existing = user_identity::Entity::find()
                .filter(user_identity::Column::Provider.eq(&provider_id))
                .filter(user_identity::Column::UserId.eq(user_id))
                .one(txn)
                .await?;
            match existing {
                Some(row) if !row.pending => return Err(AuthError::IdentityTaken),
                Some(row) => {
                    user_identity::ActiveModel {
                        id: Set(row.id),
                        expected_key: Set(Some(expected_key(&expected_value))),
                        ..Default::default()
                    }
                    .update(txn)
                    .await?;
                }
                None => {
                    let identity = pending_identity(user_id, &provider_id, &expected_value);
                    user_identity::Entity::insert(identity).exec(txn).await?;
                }
            }
            let after = UserState::read(txn, user_id).await?;
            let change = trail::user_change(Some(&before), &after);
            trail::deliver(txn, Some(acting_user_id), change).await?;
            Ok(())
        })
    })
    .await
    .map_err(flatten_txn_err)?;
    trace::info!("User {user_id} may be linked by provider \"{provider}\"");
    Ok(())
}

// Fila de la marca de `allow_linking()`, para insertarla también dentro de otra transacción (el
// alta de una cuenta de proveedor, ver `user_admin::create_user()`).
pub(crate) fn pending_identity(
    user_id: i32,
    provider: &str,
    expected: &str,
) -> user_identity::ActiveModel {
    user_identity::ActiveModel {
        id: ActiveValue::NotSet,
        user_id: Set(user_id),
        provider: Set(provider.to_owned()),
        external_id: Set(None),
        external_key: Set(None),
        pending: Set(true),
        expected_key: Set(Some(expected_key(expected))),
        created_at: Set(Utc::now()),
        linked_at: Set(None),
        last_login_at: Set(None),
    }
}

// Retira la marca de `allow_linking()`, si la cuenta aún no se ha vinculado, como cambio del
// administrador `acting_user_id` para la auditoría.
pub(crate) async fn cancel_linking(
    user_id: i32,
    provider: &str,
    acting_user_id: i32,
) -> Result<(), AuthError> {
    let provider = provider.to_owned();
    transaction_write::<_, _, AuthError>(|txn| {
        Box::pin(async move {
            let before = UserState::locked(txn, user_id).await?;
            user_identity::Entity::delete_many()
                .filter(user_identity::Column::Provider.eq(provider))
                .filter(user_identity::Column::UserId.eq(user_id))
                .filter(user_identity::Column::Pending.eq(true))
                .exec(txn)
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

// Todas las identidades (vinculadas o pendientes) de una cuenta, para la administración.
pub(crate) async fn identities_of(user_id: i32) -> Result<Vec<user_identity::Model>, AuthError> {
    Ok(user_identity::Entity::find()
        .filter(user_identity::Column::UserId.eq(user_id))
        .all(dbconn())
        .await?)
}

// **< Auxiliares >*********************************************************************************

async fn find_user(db: &impl ConnectionTrait, user_id: i32) -> Result<user::Model, AuthError> {
    user::Entity::find_by_id(user_id)
        .one(db)
        .await?
        .ok_or(AuthError::UserNotFound)
}

// Identidad vinculada (no pendiente) de este proveedor en la cuenta; si no la hay, la cuenta no
// es suya: `NotOwnedByProvider`.
async fn owned_identity(
    db: &impl ConnectionTrait,
    provider: &str,
    user_id: i32,
) -> Result<user_identity::Model, AuthError> {
    user_identity::Entity::find()
        .filter(user_identity::Column::Provider.eq(provider))
        .filter(user_identity::Column::UserId.eq(user_id))
        .filter(user_identity::Column::Pending.eq(false))
        .one(db)
        .await?
        .ok_or(AuthError::NotOwnedByProvider)
}

async fn role_ids(db: &impl ConnectionTrait, user_id: i32) -> Result<Vec<i32>, AuthError> {
    Ok(user_role::Entity::find()
        .select_only()
        .column(user_role::Column::RoleId)
        .filter(user_role::Column::UserId.eq(user_id))
        .into_tuple::<i32>()
        .all(db)
        .await?
        .into_iter()
        .filter(|id| !crate::is_system_role(*id))
        .collect())
}

// Valida un dato del perfil con las reglas del formulario y lo devuelve tal como se guarda.
fn normalized_field(field: UserField, value: Option<String>) -> Result<Option<String>, AuthError> {
    use crate::service::user_admin as admin;
    let to_owned = |value: Option<&str>| value.map(str::to_owned);
    match field {
        UserField::DisplayName => admin::validate_display_name(value.as_deref()).map(|()| value),
        UserField::About => {
            let about = value.map(|about| about.replace("\r\n", "\n"));
            admin::validate_about(about.as_deref()).map(|()| about)
        }
        UserField::Language => admin::validate_language(value.as_deref()).map(to_owned),
        UserField::Timezone => admin::validate_timezone(value.as_deref()).map(to_owned),
        UserField::Theme => admin::validate_theme(value.as_deref()).map(to_owned),
        UserField::Email => Ok(value),
    }
}
