//! Ajustes de configuración de la extensión.
//!
//! Ejemplo:
//!
//! ```toml
//! [user]
//! allow_registration = false
//! identity_policy    = "unicode"
//!
//! [user.session]
//! idle_secs = 3600
//!
//! [user.password]
//! min_length = 10
//! ```
//!
//! Uso:
//!
//! ```rust,no_run
//! use pagetop_user::config;
//!
//! assert_eq!(config::SETTINGS.password.min_length, 10);
//! ```
//!
//! Todas las opciones, con su valor por defecto, se documentan en [`UserSettings`] y sus
//! subsecciones ([`SessionSettings`], [`PasswordSettings`], [`SigningSettings`], [`SeedSettings`],
//! [`AdminSettings`] y [`LoginSettings`]).
//! Las reglas de los nombres de usuario y del email se explican en [`IdentityPolicy`].
//!
//! Consulta [`pagetop::config`] para ver cómo PageTop lee los archivos de configuración y aplica
//! los valores a los ajustes.

use pagetop::prelude::*;

use serde::Deserialize;

/// Ajustes de la sección `[user]`, cargados al arrancar la aplicación.
pub static SETTINGS: LazySettings<UserSettings> = LazySettings::new();

/// Sección **`[user]`** de la configuración.
#[settings(section = "user")]
pub struct UserSettings {
    /// Permite que los visitantes creen su propia cuenta.
    #[default = true]
    pub allow_registration: bool,
    /// Las cuentas nuevas quedan pendientes (*"Pending"*) en lugar de activas hasta que su titular
    /// confirma su dirección desde el enlace del correo de verificación que se le envía al
    /// registrarse.
    #[default = false]
    pub require_email_verification: bool,
    /// Qué nombres de usuario se aceptan. Ver [`IdentityPolicy`].
    pub identity_policy: IdentityPolicy,

    /// Intentos fallidos de acceso seguidos que bloquean temporalmente la cuenta. Cuentan también
    /// los fallos de la contraseña actual al cambiar la contraseña o el email, o al confirmarla con
    /// [`confirm_password()`](crate::password::confirm_password): así nadie con una sesión robada
    /// puede adivinarla desde esos formularios.
    ///
    /// Los intentos en curso cuentan como fallos hasta que terminan: si junto a los fallos ya suman
    /// el máximo, el siguiente se rechaza sin comprobar la contraseña. Así, sin un acierto de por
    /// medio, nunca se comprueban más contraseñas que este número antes del bloqueo, tampoco con
    /// intentos simultáneos. Con un identificador que no es el nombre ni el email de la cuenta y
    /// que sólo reconoce un proveedor, lo garantiza el proveedor si antes anota el intento en la
    /// cuenta ([`LoginAttempt::count_against()`](crate::provider::LoginAttempt::count_against)).
    ///
    /// Un fallo se suma a los anteriores si llega antes de
    /// [`failed_login_window_secs`](Self::failed_login_window_secs) desde el último intento; si
    /// no, el recuento empieza de nuevo. Un acceso correcto o una recuperación de contraseña lo
    /// ponen a cero, y al bloquear también vuelve a cero, así que pasado el bloqueo se dispone otra
    /// vez de todos los intentos. Con `0` no se bloquea nunca.
    #[default = 5]
    pub max_failed_logins: i32,
    /// Segundos desde el último intento en los que un fallo se suma al recuento.
    #[default = 900]
    pub failed_login_window_secs: i64,
    /// Duración del bloqueo de la cuenta, en segundos. Durante el bloqueo se rechaza el acceso
    /// aunque la contraseña sea correcta.
    #[default = 600]
    pub locked_for_secs: i64,

    /// Solicitudes de recuperación de contraseña que puede recibir una misma cuenta en
    /// [`password_reset_window_secs`](Self::password_reset_window_secs).
    ///
    /// Cada solicitud envía un correo con un enlace nuevo que anula los anteriores. Alcanzado el
    /// límite, las siguientes no envían nada hasta que la más antigua de las contadas deja de
    /// contar, y la respuesta es la misma para no revelar si la cuenta existe. Así nadie puede
    /// inundar el buzón de otra persona ni dañar la reputación del servidor de correo. Con `0` no
    /// hay límite.
    #[default = 3]
    pub max_password_resets: u32,
    /// Periodo en segundos, hacia atrás desde cada solicitud, en el que se cuentan las de
    /// recuperación de contraseña de una cuenta: cada una deja de contar al cumplirse este tiempo.
    #[default = 3_600]
    pub password_reset_window_secs: i64,

    /// Cambios de email que puede pedir una misma cuenta en
    /// [`email_change_window_secs`](Self::email_change_window_secs).
    ///
    /// Cada petición envía dos correos: el enlace de confirmación a la nueva dirección, que puede
    /// ser de otra persona, y un aviso a la actual. Alcanzado el límite, el formulario muestra un
    /// error y no se envía nada hasta que la más antigua de las contadas deja de contar. Así nadie
    /// puede usar una cuenta para enviar confirmaciones a muchas direcciones ajenas, aunque reparta
    /// las peticiones entre muchas direcciones IP. Con `0` no hay límite.
    #[default = 3]
    pub max_email_changes: u32,
    /// Periodo en segundos, hacia atrás desde cada petición, en el que se cuentan los cambios de
    /// email pedidos por una cuenta: cada uno deja de contar al cumplirse este tiempo.
    #[default = 3_600]
    pub email_change_window_secs: i64,

    /// Solicitudes que envían un correo o crean una cuenta (registros, recuperaciones de
    /// contraseña y cambios de email) que se admiten desde una misma dirección IP en
    /// [`ip_request_window_secs`].
    ///
    /// Complementa a [`max_password_resets`] y [`max_email_changes`], que limitan las de cada
    /// cuenta: sin este límite, cualquiera podría usar la aplicación para enviar correos a muchas
    /// direcciones ajenas, registrándolas o pidiendo su recuperación. Alcanzado el límite, el
    /// registro y el cambio de email muestran un error, y la recuperación no envía nada, con la
    /// misma respuesta de siempre. Las direcciones IPv6 cuentan por su red `/64`, que suele ser la
    /// de un mismo equipo o red local.
    ///
    /// La dirección es la que da [`pagetop::web::HttpRequest::client_ip()`]: detrás de un *proxy*
    /// inverso hay que configurar `server.client_ip_header`, o todas las peticiones contarían como
    /// de la misma dirección. Las peticiones de dirección desconocida no se limitan. Cada proceso
    /// lleva su propia cuenta, en memoria: con varias instancias, el límite es por instancia. Con
    /// `0` no hay límite.
    ///
    /// [`ip_request_window_secs`]: Self::ip_request_window_secs
    /// [`max_email_changes`]: Self::max_email_changes
    /// [`max_password_resets`]: Self::max_password_resets
    /// [`pagetop::web::HttpRequest::client_ip()`]: pagetop::web::HttpRequest::client_ip
    #[default = 20]
    pub max_ip_requests: u32,
    /// Periodo en segundos, hacia atrás desde cada solicitud, en el que se cuentan las de una misma
    /// dirección IP: cada una deja de contar al cumplirse este tiempo.
    #[default = 3_600]
    pub ip_request_window_secs: i64,
    /// Inicios de sesión fallidos que se admiten desde una misma dirección IP en
    /// [`ip_failed_login_window_secs`].
    ///
    /// Complementa a [`max_failed_logins`], que bloquea una cuenta tras varios fallos: sin este
    /// límite, cualquiera podría probar unas pocas contraseñas habituales en muchas cuentas
    /// distintas sin llegar a bloquear ninguna. Alcanzado el límite, el formulario rechaza los
    /// intentos de esa dirección, sin comprobar la contraseña, hasta que el fallo más antiguo de
    /// los contados deja de contar. Los accesos correctos no cuentan ni ponen el recuento a cero.
    /// Las direcciones IPv6 cuentan por su red `/64`.
    ///
    /// Como en [`max_ip_requests`], la dirección es la de
    /// [`pagetop::web::HttpRequest::client_ip()`], las peticiones de dirección desconocida no se
    /// limitan, y con varias instancias el límite es por instancia. Con `0` no hay límite.
    ///
    /// [`ip_failed_login_window_secs`]: Self::ip_failed_login_window_secs
    /// [`max_failed_logins`]: Self::max_failed_logins
    /// [`max_ip_requests`]: Self::max_ip_requests
    /// [`pagetop::web::HttpRequest::client_ip()`]: pagetop::web::HttpRequest::client_ip
    #[default = 30]
    pub max_ip_failed_logins: u32,
    /// Periodo en segundos, hacia atrás desde cada intento, en el que se cuentan los inicios de
    /// sesión fallidos de una misma dirección IP.
    #[default = 900]
    pub ip_failed_login_window_secs: i64,

    /// Sesiones, en la subsección `[user.session]`.
    pub session: SessionSettings,

    /// Contraseñas, en la subsección `[user.password]`.
    pub password: PasswordSettings,

    /// Firma de operaciones, en la subsección `[user.signing]`.
    pub signing: SigningSettings,

    /// Primer administrador, en la subsección `[user.seed]`.
    pub seed: SeedSettings,

    /// Listados de administración, en la subsección `[user.admin]`.
    pub admin: AdminSettings,

    /// Inicio de sesión, en la subsección `[user.login]`.
    pub login: LoginSettings,
}

/// Subsección **`[user.login]`** de la configuración.
///
/// Decide con qué se comprueban las credenciales del formulario de inicio de sesión: con la
/// contraseña guardada en PageTop (`"local"`) o con los proveedores de autenticación que declaren
/// otras extensiones (un directorio LDAP, por ejemplo; ver
/// [`AuthProvider`](crate::provider::AuthProvider)).
///
/// | Quiero...                                                    | `sources`           | `local_fallback` |
/// |--------------------------------------------------------------|---------------------|------------------|
/// | Sólo cuentas locales (por defecto)                           | `["local"]`         | -                |
/// | Las dos, primero las locales                                 | `["local", "ldap"]` | -                |
/// | Las dos, primero el proveedor                                | `["ldap", "local"]` | -                |
/// | Sólo el proveedor, con administradores locales de emergencia | `["ldap"]`          | `"admins"`       |
/// | Sólo el proveedor, salvo las cuentas que libere              | `["ldap"]`          | `"released"`     |
/// | Sólo el proveedor, sin excepciones                           | `["ldap"]`          | `"none"`         |
#[settings]
pub struct LoginSettings {
    /// Fuentes de credenciales, en el orden en que se comprueban: `"local"` es la contraseña
    /// guardada en PageTop, y el resto, identificadores de proveedores declarados
    /// ([`AuthProvider::id()`](crate::provider::AuthProvider::id)).
    ///
    /// Un identificador desconocido o repetido, o una lista vacía, impiden arrancar. Un proveedor
    /// declarado que no esté en la lista no autentica a nadie (se avisa al arrancar).
    ///
    /// Una cuenta vinculada a un proveedor sólo se autentica con él (y con `"local"`, si está en la
    /// lista o lo permite [`local_fallback`](Self::local_fallback)). Poner primero el proveedor
    /// evita calcular la contraseña local (Argon2, unas decenas de milisegundos) a quien entra con
    /// él.
    #[default(vec!["local".to_owned()])]
    pub sources: Vec<String>,
    /// Qué cuentas pueden aún entrar con su contraseña local cuando `"local"` no está en
    /// [`sources`](Self::sources). Ver [`LocalFallback`].
    pub local_fallback: LocalFallback,
    /// Activa las medidas para dificultar que el navegador recuerde o autorrellene las
    /// credenciales en la pantalla de inicio de sesión (gestor de contraseñas, autocompletado
    /// agresivo...).
    #[default = false]
    pub strict: bool,
    /// Ofrece en el menú de la cuenta «Cambiar de usuario»: entrar con otra cuenta sin cerrar
    /// antes la sesión, para equipos que comparten varias personas. Al entrar se cierra la sesión
    /// anterior y se va a la portada; si falla, la sesión anterior sigue abierta. Sin
    /// «Recuérdame».
    #[default = false]
    pub switch_user: bool,
}

/// Define qué cuentas pueden entrar con su contraseña local.
///
/// Sólo se aplica cuando `"local"` no está en [`LoginSettings::sources`].
#[derive(AutoDefault, Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum LocalFallback {
    /// Ninguna: sólo entran las cuentas que autentique un proveedor.
    None,
    /// Las que algún proveedor de `sources` libera (p. ej. las que excluye de su gestión, o los
    /// administradores si así lo decide). Es el valor por defecto.
    #[default]
    Released,
    /// Además de las liberadas, cualquier cuenta de administrador: un acceso de emergencia si el
    /// proveedor deja de responder.
    Admins,
}

/// Define la política de identidad.
///
/// Establece qué nombres de usuario se aceptan al crear una cuenta o al cambiar su nombre. Usado en
/// [`UserSettings::identity_policy`].
///
/// Cada nivel admite todo lo del anterior y algo más:
///
/// | Valor                | Caracteres                                            | Longitud | Como en  |
/// |----------------------|-------------------------------------------------------|----------|----------|
/// | `"strict"` (defecto) | Letras ASCII sin tildes, dígitos, `.`, `_`, `-`       | 3 a 32   | Kanidm   |
/// | `"unicode"`          | Letras y dígitos de cualquier alfabeto, `.`, `_`, `-` | 3 a 32   | RFC 8265 |
/// | `"permissive"`       | Los de `"unicode"`, espacios simples, `'` y `+`       | 3 a 60   | Drupal   |
///
/// # Reglas comunes
///
/// Con cualquier política:
///
/// - Se ignoran los espacios al principio y al final, y el texto se normaliza (Unicode NFKC): las
///   formas equivalentes de un mismo carácter, como `é` compuesta o con la tilde aparte, o las
///   letras de ancho completo (`Ａｎａ`), cuentan como la misma, y el nombre se guarda ya
///   normalizado (`Ana`).
/// - El nombre empieza por una letra o un dígito.
/// - **Nunca se admite `@`.** El email es un dato aparte y obligatorio, y también sirve para
///   iniciar sesión: sin `@`, un nombre de usuario nunca se confunde con el email de otra cuenta.
/// - El nombre se guarda con sus mayúsculas, pero **no se distinguen**: `Ana` y `ana` son el mismo
///   usuario al iniciar sesión, y no pueden existir los dos.
/// - **No se admiten nombres que se confunden a simple vista con otro existente**, según la tabla
///   de caracteres confusables de Unicode (UTS #39): si existe `maria`, no se puede crear
///   `rnaria`; si existe `admin`, tampoco `аdmin` con una `а` cirílica.
///
/// Con `"unicode"` y `"permissive"`, además, un nombre no puede mezclar alfabetos (`pаypal`, con
/// una `а` cirílica entre letras latinas), salvo las combinaciones habituales de una misma
/// escritura (como kanji y kana en japonés), ni usar caracteres que Unicode desaconseja en
/// identificadores (invisibles, obsoletos o de control). En `"permissive"` tampoco se admiten
/// dos espacios seguidos.
///
/// El email se valida igual con cualquier política: el formato que exige `pagetop-mail` para poder
/// enviarle correos, hasta 254 caracteres, y sin distinguir mayúsculas.
///
/// # Elegir una política
///
/// El riesgo no depende tanto de dónde se publica la aplicación como de **quién elige los
/// nombres**. Con el registro abierto (`allow_registration`), cualquiera escoge un nombre que verán
/// otros usuarios y que aparece en el saludo de sus correos en cuanto verifica su dirección. Si las
/// cuentas sólo las crean administradores, ese riesgo casi desaparece.
///
/// | Situación                                                              | Política                 |
/// |------------------------------------------------------------------------|--------------------------|
/// | Aplicación en Internet con registro abierto                            | `"strict"`               |
/// | Comunidad en Internet cuyos usuarios escriben su nombre en su alfabeto | `"unicode"`              |
/// | Aplicación interna con cuentas creadas por administradores             | `"strict"` o `"unicode"` |
/// | Importar cuentas de un sistema con espacios en los nombres (Drupal...) | `"permissive"`           |
///
/// `"strict"` es la más segura y basta en la mayoría de las aplicaciones: los nombres con tildes o
/// en otros alfabetos tienen su sitio en el nombre visible del usuario (`display_name`).
/// `"unicode"` permite que el nombre de usuario se escriba en el idioma de cada persona, con la
/// misma protección contra nombres que se confunden. `"permissive"` no es aconsejable con el
/// registro abierto: los espacios permiten escribir frases («Soporte técnico», «Llama al 900...»)
/// que luego aparecen donde se muestra el nombre, también en el saludo de los correos.
///
/// # Cambiar de política
///
/// La política sólo decide qué nombres **nuevos** se aceptan: buscar y comparar usuarios funciona
/// igual con cualquiera, así que nadie pierde el acceso al cambiarla.
///
/// - **A una más abierta** (de `"strict"` a `"unicode"`, por ejemplo), las cuentas existentes no
///   cambian. Los nombres nuevos pueden usar más caracteres, y siguen sin poder confundirse con
///   ninguno de los existentes.
/// - **A una más estricta**, los nombres que ya no la cumplen (o que superan la nueva longitud
///   máxima) se conservan: sus titulares pueden iniciar sesión y guardar su perfil, incluso
///   cambiando sólo las mayúsculas de su nombre. Pero si alguien lo cambia, el propio usuario o un
///   administrador, el nuevo nombre debe cumplir la política. No hay renombrado automático: para
///   ajustar los nombres existentes, un administrador los cambia a mano.
/// - **El administrador inicial** ([`SeedSettings::admin_username`]) se comprueba en cada
///   arranque, aunque ya exista. Si deja de cumplir la política, la aplicación no arranca hasta
///   que se configure un nombre válido. Cambiar ese ajuste no renombra al administrador existente:
///   sólo se usa para crearlo cuando la base de datos está vacía. Con el valor por defecto,
///   `"admin"`, no ocurre con ninguna política.
///
/// # Referencias
///
/// - [UAX #15](https://www.unicode.org/reports/tr15/): formas de normalización (NFKC).
/// - [UAX #31](https://www.unicode.org/reports/tr31/): qué caracteres forman un identificador.
/// - [UTS #39](https://www.unicode.org/reports/tr39/): caracteres confusables, mezcla de alfabetos
///   y caracteres desaconsejados en identificadores.
/// - [RFC 8265](https://www.rfc-editor.org/rfc/rfc8265): nombres de usuario internacionales
///   (PRECIS), el modelo de `"unicode"`.
#[derive(AutoDefault, Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum IdentityPolicy {
    /// Letras ASCII sin tildes, dígitos, `.`, `_` y `-`, de 3 a 32 caracteres.
    #[default]
    Strict,
    /// Letras y dígitos de cualquier alfabeto, `.`, `_` y `-`, de 3 a 32 caracteres, sin mezclar
    /// alfabetos.
    Unicode,
    /// Lo mismo que [`Unicode`](Self::Unicode), más espacios simples, `'` y `+`, de 3 a 60
    /// caracteres.
    Permissive,
}

/// Subsección **`[user.session]`** de la configuración.
///
/// La *cookie* de la sesión es `<prefijo>_session`, con el prefijo de las *cookies* de la
/// aplicación (ver [`pagetop::web::cookie_name()`]).
#[settings]
pub struct SessionSettings {
    /// Segundos sin uso tras los que caduca una sesión iniciada sin "recordarme". El tiempo se
    /// cuenta desde la última petición, con la precisión que fija
    /// [`write_interval_secs`](Self::write_interval_secs).
    #[default = 7_200]
    pub idle_secs: i64,
    /// Segundos sin uso tras los que caduca una sesión iniciada con "recordarme". El tiempo se
    /// cuenta desde la última petición, con la precisión que fija
    /// [`write_interval_secs`](Self::write_interval_secs).
    #[default = 1_209_600]
    pub remember_idle_secs: i64,
    /// Segundos mínimos entre dos actualizaciones de la misma sesión en la base de datos.
    ///
    /// Cada petición de una sesión válida la prorroga, pero sólo se escribe en la base de datos
    /// (y se renueva la cookie de "recordarme") si ha pasado al menos este tiempo desde la última
    /// actualización. A cambio, una sesión puede caducar hasta este tiempo antes de lo configurado
    /// en [`idle_secs`](Self::idle_secs) y [`remember_idle_secs`](Self::remember_idle_secs). Con
    /// `0` se escribe en cada petición.
    ///
    /// El valor por defecto sirve para la mayoría de aplicaciones. Conviene cambiarlo:
    ///
    /// - **Al alza** (p. ej. 180, como Drupal) si hay muchos usuarios simultáneos o la base de
    ///   datos es remota o lenta, para reducir las escrituras.
    /// - **A la baja** (o `0`) si las sesiones caducan tras pocos minutos sin uso y ese margen de
    ///   adelanto no es aceptable.
    ///
    /// Debe ser siempre muy inferior a `idle_secs`.
    #[default = 60]
    pub write_interval_secs: i64,
}

/// Subsección **`[user.password]`** de la configuración.
///
/// Las contraseñas se cifran con Argon2id. Si cambia cualquiera de sus tres costes, cada contraseña
/// se vuelve a cifrar con los nuevos en el siguiente acceso de su usuario. Las claves de firma
/// ([`[user.signing]`](SigningSettings)) se cifran igual, y se vuelven a cifrar la siguiente vez
/// que se firma con ellas.
#[settings]
pub struct PasswordSettings {
    /// Coste de memoria de Argon2id, en KiB.
    #[default = 19_456]
    pub argon2_m_cost: u32,
    /// Coste de tiempo de Argon2id (número de iteraciones).
    #[default = 2]
    pub argon2_t_cost: u32,
    /// Grado de paralelismo de Argon2id (número de hilos).
    #[default = 1]
    pub argon2_p_cost: u32,
    /// Longitud mínima de las contraseñas, en caracteres.
    #[default = 8]
    pub min_length: usize,
}

/// Subsección **`[user.signing]`** de la configuración.
///
/// Decide qué pide el campo de firma de las operaciones ([`SigningField`]) para confirmar quién
/// las hace: la contraseña de la cuenta o una clave de firma propia, más corta (ver el módulo
/// [`signing`](crate::signing)).
///
/// [`SigningField`]: crate::component::SigningField
#[settings]
pub struct SigningSettings {
    /// Activa las claves de firma. Sin ellas, el campo de firma pide la contraseña y el perfil no
    /// ofrece crear ninguna; las que ya existan se conservan, sin usarse, por si se vuelven a
    /// activar.
    #[default = false]
    pub enabled: bool,
    /// Longitud mínima de las claves nuevas, de 4 a 16 caracteres; un valor fuera de esos límites
    /// impide arrancar. Las claves llevan letras (A-Z) o cifras (0-9), sin distinguir mayúsculas,
    /// y las que ya existan siguen valiendo aunque sean más cortas.
    #[default = 4]
    pub min_length: usize,
    /// Fallos seguidos que desactivan una clave, de 1 a 10; un valor fuera de esos límites impide
    /// arrancar. Desactivada, el campo de firma pide la contraseña y una clave nueva. Un acierto
    /// pone el recuento a cero y avisa a quien firma de los fallos que había; mientras los haya, se
    /// avisa al dueño de la clave cada vez que inicia sesión.
    ///
    /// Estos fallos no cuentan para el bloqueo de la cuenta
    /// ([`max_failed_logins`](UserSettings::max_failed_logins)), para que una clave mal tecleada no
    /// impida iniciar sesión; ni el bloqueo impide firmar con la clave en una sesión abierta, para
    /// que nadie impida firmar a otro equivocándose a propósito al entrar con su nombre. Y la clave
    /// no se bloquea un tiempo, sino que se desactiva hasta crear otra con la contraseña: un
    /// bloqueo temporal sólo haría esperar a quien probara claves, que después seguiría probando.
    /// Si se sube este número, las claves desactivadas vuelven a valer, con los intentos que les
    /// falten para llegar a él. Los intentos en curso cuentan como fallos hasta que terminan, como
    /// los de la contraseña: sin un acierto de por medio, nunca se comprueban más claves
    /// equivocadas que este número, tampoco con intentos simultáneos.
    #[default = 3]
    pub max_failures: u32,
}

/// Subsección **`[user.seed]`** de la configuración.
///
/// El primer administrador, que se crea si no existe ningún usuario.
#[settings]
pub struct SeedSettings {
    /// Nombre de usuario del primer administrador. Debe cumplir la política de identidad
    /// configurada ([`IdentityPolicy`]); si no, la aplicación no arranca.
    #[default = "admin"]
    pub admin_username: String,
    /// Correo electrónico del primer administrador. Si no es una dirección válida, la aplicación no
    /// arranca.
    #[default = "admin@example.com"]
    pub admin_email: String,
    /// Contraseña del primer administrador. Sin valor, se genera una aleatoria y se muestra una
    /// sola vez por la salida estándar al crearlo.
    pub admin_password: Option<util::SecretStr>,
}

/// Subsección **`[user.admin]`** de la configuración.
#[settings]
pub struct AdminSettings {
    /// Número de filas por página en los listados de administración (usuarios, roles...).
    #[default = 20]
    pub list_page_size: u64,
}

// **< Preferencias del usuario >*******************************************************************

// Si se aplica el idioma propio del usuario: no con `lang_negotiation = "ConfigOnly"`, que usa
// siempre el de la configuración. Si no se aplica, no se ofrece elegirlo ni se borra el guardado.
pub(crate) fn user_language_applies() -> bool {
    global::SETTINGS.app.lang_negotiation != global::LangNegotiation::ConfigOnly
}

// Si se aplica la zona horaria propia del usuario (`app.timezone_per_user`). Si no se aplica, no se
// ofrece elegirla ni se borra la guardada.
pub(crate) fn user_timezone_applies() -> bool {
    global::SETTINGS.app.timezone_per_user
}

// Si se aplica el tema propio del usuario (`app.theme_per_user`). Si no se aplica, no se ofrece
// elegirlo ni se borra el guardado.
pub(crate) fn user_theme_applies() -> bool {
    global::SETTINGS.app.theme_per_user
}

#[cfg(test)]
mod tests {
    use super::{UserSettings, config};

    // `reference.toml` documents every option; with unknown keys rejected, loading it proves that
    // it only documents keys that exist, with values of the right type.
    const REFERENCE: &str = include_str!("../../../config/reference.toml");

    #[test]
    fn reference_toml_documents_only_existing_keys() {
        config::load_from_str::<UserSettings>(REFERENCE).unwrap();
    }
}
