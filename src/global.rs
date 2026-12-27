//! Ajustes de configuración globales de PageTop.

use crate::core::extension::all::StartupError;
use crate::web::cookie;
use crate::web::http::{HeaderName, Uri};
use crate::{config, settings, util};

use serde::de::Error;
use serde::{Deserialize, Deserializer};

use std::net::IpAddr;
use std::sync::LazyLock;

mod lang_negotiation;
pub use lang_negotiation::LangNegotiation;

mod timezone_order;
pub use timezone_order::TimezoneOrder;

mod log_rolling;
pub use log_rolling::LogRolling;

mod log_format;
pub use log_format::LogFormat;

mod tls_mode;
pub use tls_mode::TlsMode;

// **< SETTINGS >***********************************************************************************

/// Ajustes de las secciones `[app]`, `[dev]`, `[log]`, `[server]` y `[upload]`.
///
/// Se cargan al arrancar la aplicación, antes que los ajustes de las extensiones.
pub static SETTINGS: LazyLock<Settings> = LazyLock::new(|| Settings {
    app: config::load(),
    dev: config::load(),
    log: config::load(),
    server: config::load(),
    upload: config::load(),
});

// Comprueba que la configuración se puede leer y que los ajustes globales son válidos.
// La aplicación lo llama al arrancar, antes del primer acceso a `SETTINGS`, que lanzaría `panic!`.
pub(crate) fn check_settings() -> Result<(), StartupError> {
    config::check_sources().map_err(|err| StartupError::ReadConfig(err.into()))?;
    check_section::<AppSettings>()?;
    check_section::<DevSettings>()?;
    check_section::<LogSettings>()?;
    check_section::<ServerSettings>()?;
    check_section::<UploadSettings>()?;
    check_tls(&SETTINGS.server)
}

fn check_section<T: config::SettingsSection>() -> Result<(), StartupError> {
    config::check::<T>().map_err(|err| StartupError::InvalidSettings {
        section: T::SECTION,
        source: err.into(),
    })
}

// **< Settings >***********************************************************************************

/// Ajustes globales de [`SETTINGS`].
///
/// Secciones [`AppSettings`], [`DevSettings`], [`LogSettings`], [`ServerSettings`] y
/// [`UploadSettings`].
#[derive(Debug)]
pub struct Settings {
    pub app: AppSettings,
    pub dev: DevSettings,
    pub log: LogSettings,
    pub server: ServerSettings,
    pub upload: UploadSettings,
}

// Secciones de los ajustes globales, para reconocerlas en los archivos de configuración.
pub(crate) const SECTIONS: [&str; 5] = [
    <AppSettings as config::SettingsSection>::SECTION,
    <DevSettings as config::SettingsSection>::SECTION,
    <LogSettings as config::SettingsSection>::SECTION,
    <ServerSettings as config::SettingsSection>::SECTION,
    <UploadSettings as config::SettingsSection>::SECTION,
];

/// Sección **`[app]`** de la configuración. Forma parte de [`Settings`].
#[settings(section = "app")]
pub struct AppSettings {
    /// Nombre de la aplicación.
    #[default = "PageTop App"]
    pub name: String,
    /// Idioma predeterminado de la aplicación (p. ej., `"es-ES"` o `"en-US"`).
    ///
    /// Cuando tiene un valor validado por [`Locale`](crate::locale::Locale), se usa como candidato
    /// para resolver el idioma efectivo de cada petición según la estrategia definida en
    /// [`lang_negotiation`](Self::lang_negotiation) y aplicada por
    /// [`RequestLocale`](crate::locale::RequestLocale).
    ///
    /// Si es `None` o no contiene un valor válido, la negociación del idioma pasa a depender de
    /// otras fuentes como la cabecera `Accept-Language` de la petición o, en último término, del
    /// idioma de respaldo configurado en el sistema.
    pub language: Option<String>,
    /// Estrategia para resolver el idioma usado en la petición: `"Full"`, `"NoQuery"` o
    /// `"ConfigOnly"`.
    ///
    /// Define las fuentes que intervienen en la negociación del idioma para el renderizado de los
    /// documentos y la generación de URLs. Ver [`LangNegotiation`] para los modos disponibles.
    #[default(LangNegotiation::Full)]
    pub lang_negotiation: LangNegotiation,
    /// Zona horaria predeterminada de la aplicación (p. ej. `"UTC"` o `"Europe/Madrid"`).
    ///
    /// Se usa como zona horaria efectiva para las peticiones de usuarios anónimos o sin zona
    /// horaria propia, y para todos si [`timezone_per_user`] es *false*. Ver [`Timezone`] y
    /// [`CurrentUser::timezone()`].
    ///
    /// Si es `None` o no contiene un valor válido, se aplica `UTC`.
    ///
    /// [`timezone_per_user`]: Self::timezone_per_user
    /// [`Timezone`]: crate::datetime::Timezone
    /// [`CurrentUser::timezone()`]: crate::auth::CurrentUser::timezone
    pub timezone: Option<String>,
    /// Regiones de zonas horarias que se ofrecen para elegir, separadas por comas (p. ej.
    /// `"Europe, America"`); da igual escribirlas en mayúsculas o minúsculas.
    ///
    /// Limita las zonas horarias de [`datetime::Timezone::supported_by_region()`] a las de esas
    /// regiones (ver [`TzRegion`]): `"Africa"`, `"America"`, `"Antarctica"`, `"Arctic"`, `"Asia"`,
    /// `"Atlantic"`, `"Australia"`, `"Europe"`, `"Indian"` y `"Pacific"`. Los nombres desconocidos
    /// se ignoran con un aviso al arrancar. El grupo `"Etc"`, sólo con `Etc/UTC`, se ofrece
    /// siempre, se indique o no; por eso `"Etc"` como único valor deja `Etc/UTC` como la única zona
    /// horaria disponible. Si está vacío se ofrecen todas, y también si ninguna de las indicadas es
    /// válida, con un aviso al arrancar. Se avisa igualmente si la región de [`timezone`] queda
    /// fuera de las ofrecidas.
    ///
    /// Es el valor por defecto de [`form::select::Timezone`], que puede cambiarse para un
    /// componente concreto con `with_regions()`.
    ///
    /// Restringir las regiones no cambia las zonas horarias que los usuarios ya tengan asignadas:
    /// se les siguen aplicando ([`CurrentUser::timezone()`]) aunque queden fuera, y
    /// [`form::select::Timezone`] las sigue mostrando como zona horaria actual para que volver a
    /// guardar el formulario no las descarte. Sólo dejan de ofrecerse para nuevas elecciones; quien
    /// valide el valor recibido contra [`datetime::Timezone::supported_by_region()`] debe aceptar
    /// también, sin cambios, el que ya estuviera guardado.
    ///
    /// [`datetime::Timezone::supported_by_region()`]: crate::datetime::Timezone::supported_by_region
    /// [`TzRegion`]: crate::datetime::TzRegion
    /// [`CurrentUser::timezone()`]: crate::auth::CurrentUser::timezone
    /// [`form::select::Timezone`]: crate::base::component::form::select::Timezone
    /// [`timezone`]: Self::timezone
    pub timezone_regions: String,
    /// Orden de las regiones de zonas horarias que se ofrecen para elegir: `"Nearest"`,
    /// `"Alphabetical"` o `"Listed"`.
    ///
    /// Ver [`TimezoneOrder`] para los criterios disponibles. Es el valor por defecto de
    /// [`form::select::Timezone`], que puede cambiarse para un componente concreto con
    /// `with_order()`.
    ///
    /// [`form::select::Timezone`]: crate::base::component::form::select::Timezone
    #[default(TimezoneOrder::Nearest)]
    pub timezone_order: TimezoneOrder,
    /// Si cada usuario puede tener su propia zona horaria (*true*) o se usa siempre la de la
    /// aplicación (*false*).
    ///
    /// Con *false*, [`CurrentUser::timezone()`] devuelve siempre la zona horaria de la aplicación
    /// ([`timezone`](Self::timezone)), aunque el usuario tenga otra guardada, y las extensiones que
    /// gestionan usuarios no deben ofrecer elegirla; la zona guardada se conserva por si se vuelve
    /// a activar. Es el equivalente de [`LangNegotiation::ConfigOnly`] para el idioma.
    ///
    /// Sólo tiene efecto con una extensión que guarde la zona horaria de cada usuario y la asigne
    /// con [`CurrentUser::with_timezone()`] (como `pagetop-user`); sin ella, ningún usuario tiene
    /// zona horaria propia.
    ///
    /// [`CurrentUser::timezone()`]: crate::auth::CurrentUser::timezone
    /// [`CurrentUser::with_timezone()`]: crate::auth::CurrentUser::with_timezone
    #[default = true]
    pub timezone_per_user: bool,
    /// Tema predeterminado: `"Basic"` o el de una extensión enlazada por la aplicación, sin
    /// distinguir mayúsculas y minúsculas. Si no está habilitado se usa `"Basic"`, con un aviso al
    /// arrancar. Ver [`default_theme()`](crate::core::theme::default_theme).
    ///
    /// Se usa para las peticiones de usuarios anónimos o sin tema propio, y para todos si
    /// [`theme_per_user`](Self::theme_per_user) es *false*.
    #[default = "Basic"]
    pub theme: String,
    /// Si cada usuario puede tener su propio tema (*true*) o se usa siempre el de la aplicación
    /// (*false*, por defecto).
    ///
    /// Con *false*, [`CurrentUser::theme()`] devuelve siempre `None`, aunque el usuario tenga uno
    /// guardado, así que todas las páginas se renderizan con [`theme`](Self::theme); y las
    /// extensiones que gestionan usuarios no deben ofrecer elegirlo. El tema guardado se conserva
    /// por si se activa. No afecta al tema que fije el código de una página concreta.
    ///
    /// Sólo tiene efecto con una extensión que guarde el tema de cada usuario y lo asigne con
    /// [`CurrentUser::with_theme()`] (como `pagetop-user`); sin ella, ningún usuario tiene tema
    /// propio.
    ///
    /// [`CurrentUser::theme()`]: crate::auth::CurrentUser::theme
    /// [`CurrentUser::with_theme()`]: crate::auth::CurrentUser::with_theme
    #[default = false]
    pub theme_per_user: bool,
    /// Ruta raíz del panel de administración (p. ej. `"/admin"` o `"/manage"`).
    ///
    /// Las secciones y páginas del panel se declaran con rutas relativas a ella, y
    /// [`admin_path()`](crate::admin::admin_path) devuelve la ruta completa. Debe empezar por `/`,
    /// sin `/` final, y cada tramo sólo puede tener letras y dígitos ASCII, `-`, `_`, `.` y `~`,
    /// sin ser `.` ni `..`; si no, la aplicación no arranca.
    #[default = "/admin"]
    #[serde(deserialize_with = "admin_path")]
    pub admin_path: String,
    /// Muestra al iniciar un *banner* ASCII con el nombre de la aplicación (*true*) o no (*false*).
    #[default = true]
    pub startup_banner: bool,
    /// Modo de ejecución, dado por la variable de entorno `PAGETOP_RUN_MODE`, o `"default"` si no
    /// está definida o está vacía. Con la *feature* `testing` activa es siempre `"test"`.
    pub run_mode: String,
}

/// Sección **`[dev]`** de la configuración. Forma parte de [`Settings`].
#[settings(section = "dev")]
pub struct DevSettings {
    /// Directorio raíz de `static/` para servir los archivos estáticos propios de PageTop.
    ///
    /// Si se indica una ruta válida, absoluta o relativa al directorio del proyecto (o, al ejecutar
    /// el binario, al directorio de trabajo actual), los archivos estáticos se servirán desde
    /// disco. Útil para poder modificar los archivos estáticos mientras la aplicación está en
    /// ejecución, sin necesidad de recompilar.
    ///
    /// Si la cadena está vacía, se ignora este ajuste.
    pub pagetop_static_dir: String,
}

/// Sección **`[log]`** de la configuración. Forma parte de [`Settings`].
#[settings(section = "log")]
pub struct LogSettings {
    /// Gestión de trazas y registro de eventos activada (*true*) o desactivada (*false*).
    #[default = true]
    pub enabled: bool,
    /// Opciones, o combinación de opciones separadas por comas, para filtrar las trazas: `"Error"`,
    /// `"Warn"`, `"Info"`, `"Debug"` o `"Trace"`.
    /// Ejemplo: `"Error,tower_http=Debug,axum::rejection=trace"`. Si no es válido se usa `"Info"`,
    /// con un aviso al arrancar.
    #[default = "Info"]
    pub tracing: String,
    /// Muestra los mensajes de traza en el terminal (`"Stdout"`) o los vuelca en archivos con
    /// rotación: `"Daily"`, `"Hourly"`, `"Minutely"` o `"Endless"`.
    #[default(LogRolling::Stdout)]
    pub rolling: LogRolling,
    /// Directorio para los archivos de traza (si [`rolling`](Self::rolling) ≠ `"Stdout"`).
    #[default = "log"]
    pub path: String,
    /// Prefijo para los archivos de traza (si [`rolling`](Self::rolling) ≠ `"Stdout"`).
    #[default = "tracing.log"]
    pub prefix: String,
    /// Formato de salida de las trazas. Opciones: `"Full"`, `"Compact"`, `"Pretty"` o `"Json"`.
    #[default(LogFormat::Full)]
    pub format: LogFormat,
}

/// Sección **`[server]`** de la configuración. Forma parte de [`Settings`].
#[settings(section = "server")]
pub struct ServerSettings {
    /// Dirección de enlace para el servidor web.
    #[default = "localhost"]
    pub bind_address: String,
    /// Puerto de escucha del servidor web, que atiende HTTPS si lo activa [`tls`](Self::tls).
    #[default = 8080]
    pub bind_port: u16,
    /// Tamaño máximo en bytes del cuerpo de una petición que se lee entero en memoria (por defecto
    /// 2 MiB, el mismo que aplica Axum). Con *0* no hay límite.
    ///
    /// Se aplica a los extractores que leen el cuerpo completo, como [`Form`], [`RawForm`] o
    /// [`Json`], y también a la suma de los campos de texto de un formulario con archivos recibido
    /// con [`Upload::receive()`]. Los envíos `multipart/form-data` completos, con sus archivos, los
    /// limita en cambio [`max_request_size`] de `[upload]`, porque los archivos se escriben en
    /// disco a medida que llegan. Una petición mayor se rechaza con `413 Payload Too Large`.
    ///
    /// [`Form`]: crate::web::Form
    /// [`RawForm`]: crate::web::RawForm
    /// [`Json`]: crate::response::Json
    /// [`Upload::receive()`]: crate::web::Upload::receive
    /// [`max_request_size`]: UploadSettings::max_request_size
    #[default = 2_097_152]
    pub max_body_size: usize,
    /// Cabecera con la dirección IP del cliente, cuando la aplicación está detrás de un *proxy*
    /// inverso o de un balanceador (p. ej. `"X-Forwarded-For"` o `"X-Real-IP"`). Vacía, la
    /// dirección es la de la conexión. Ver [`HttpRequest::client_ip()`].
    ///
    /// Si la cabecera tiene varias direcciones, vale la última, la que añade el *proxy* más cercano
    /// a la aplicación. Con varios *proxies* encadenados, esa última sería la del anterior: usa
    /// entonces una cabecera con una única dirección que escriba el primero, el que recibe la
    /// conexión del cliente.
    ///
    /// Configúrala sólo si todas las peticiones pasan por el *proxy* y éste escribe siempre la
    /// cabecera, sustituyendo o completando la que llegue: si no, cualquiera podría enviarla con la
    /// dirección que quisiera.
    ///
    /// Debe ser un nombre de cabecera HTTP válido; si no, la aplicación no arranca. Tampoco admite
    /// `Forwarded` (RFC 7239), cuyos valores (`for=...;proto=...`) no son sólo direcciones.
    ///
    /// [`HttpRequest::client_ip()`]: crate::web::HttpRequest::client_ip
    #[default = ""]
    #[serde(deserialize_with = "header_name")]
    pub client_ip_header: String,
    /// Otros orígenes desde los que un navegador puede enviar peticiones que cambian estado
    /// (`POST`, `PUT`, `PATCH`, `DELETE`...), p. ej. `["https://app.example.com"]`.
    ///
    /// PageTop rechaza con `403 Forbidden` esas peticiones cuando el navegador indica que llegan
    /// desde otro origen, también desde otro subdominio del mismo sitio, para proteger la
    /// aplicación frente a CSRF (*Cross-Site Request Forgery*). Esta lista sólo hace falta si otra
    /// aplicación propia, servida desde otro origen, envía formularios o peticiones `fetch` a ésta.
    /// Las peticiones que no hace un navegador (`curl`, otros servidores...) no se ven afectadas.
    ///
    /// Cada origen es `esquema://servidor[:puerto]`, sin ruta. Uno no válido impide arrancar.
    #[serde(deserialize_with = "origins")]
    pub trusted_origins: Vec<String>,
    /// Prefijo de los nombres de las *cookies* de la aplicación (p. ej. `"inventory"`). Vacío, se
    /// deriva del nombre de la aplicación, [`name`](AppSettings::name) de `[app]`.
    ///
    /// El navegador no distingue puertos: a cada aplicación de un mismo servidor le envía también
    /// las *cookies* de las demás. Con prefijos distintos, cada una usa sólo las suyas, y entrar en
    /// una no cierra la sesión de la otra. El que se deriva del nombre ya lo es casi siempre; hace
    /// falta indicar uno en dos instancias de la misma aplicación en un servidor (producción y
    /// pruebas), en dos aplicaciones cuyos nombres sólo se diferencian en tildes, mayúsculas o
    /// signos, y si el nombre no tiene letras latinas ni cifras (se usaría `"pagetop"`, con un
    /// aviso al arrancar). También permite cambiar el nombre de la aplicación sin cerrar las
    /// sesiones abiertas.
    ///
    /// Sólo admite minúsculas ASCII y cifras, con `_` entre ellas, y hasta 32 caracteres; si no, la
    /// aplicación no arranca. Cambiar el prefijo cambia el nombre de todas las *cookies*, así que
    /// cierra las sesiones abiertas. Ver [*Cookies*](crate::web#cookies).
    #[default = ""]
    #[serde(deserialize_with = "cookie_prefix")]
    pub cookie_prefix: String,
    /// Marca las *cookies* de la aplicación como `Secure`, para que el navegador sólo las envíe por
    /// HTTPS.
    ///
    /// Debe activarse cuando la aplicación se sirve por HTTPS, aunque el HTTPS lo atienda un
    /// *proxy* inverso: si no, la *cookie* de una sesión iniciada viajaría también en cualquier
    /// petición por HTTP sin cifrar. Afecta a las *cookies* de PageTop y a las de las extensiones
    /// que usan [`web::cookie_header()`](crate::web::cookie_header), como la sesión de
    /// `pagetop-user`.
    ///
    /// Las *cookies* de toda la aplicación, como la de la sesión o la de los mensajes, llevan
    /// además `__Host-` delante del nombre (ver [`web::cookie_name()`](crate::web::cookie_name)):
    /// así otro servidor del mismo dominio (otro subdominio) no puede colocar las suyas en su
    /// lugar. Como cambia el nombre de esas *cookies*, activarlo o desactivarlo cierra las sesiones
    /// abiertas.
    ///
    /// No debe activarse si la aplicación se sirve por HTTP: el navegador no guardaría las
    /// *cookies* (algunos, como Chrome o Firefox, sí en `localhost`) y dejarían de funcionar el
    /// inicio de sesión, los mensajes tras una redirección y los filtros recordados de los
    /// listados.
    ///
    /// Si el propio servidor atiende HTTPS ([`tls`](Self::tls)), las *cookies* se marcan siempre
    /// como `Secure`, aunque valga `false`. Con `false`, activar o desactivar ese HTTPS también
    /// cierra las sesiones abiertas.
    #[default = false]
    pub secure_cookies: bool,
    /// HTTPS sin *proxy* inverso, en la subsección `[server.tls]`. Ver [`TlsSettings`].
    pub tls: TlsSettings,
}

impl ServerSettings {
    /// Devuelve la URL de la dirección de escucha del servidor, p. ej. `http://localhost:8080`.
    ///
    /// Se compone con [`bind_address`](Self::bind_address) y [`bind_port`](Self::bind_port), con
    /// `https://` si el propio servidor atiende HTTPS ([`tls`](Self::tls)) y con `localhost` si
    /// escucha en todas las interfaces (`0.0.0.0` o `::`). Una dirección IPv6 va entre corchetes.
    ///
    /// **No es la URL pública de la aplicación.** Detrás de un *proxy* inverso, o si un contenedor
    /// publica otro puerto, los usuarios entran por otra URL que PageTop no conoce, y que no debe
    /// deducirse de la cabecera `Host`, porque la elige el cliente. Sirve como valor de reserva en
    /// desarrollo, como hace `pagetop-mail` si no se configura `base_url`.
    pub fn listen_url(&self) -> String {
        let scheme = match self.tls.mode {
            TlsMode::Off => "http://",
            _ => "https://",
        };
        // `0.0.0.0` no abre en todos los sistemas y navegadores, y con `::` la URL no sería válida.
        let address = self.bind_address.as_str();
        let host = match address
            .trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<IpAddr>()
        {
            Ok(ip) if ip.is_unspecified() => "localhost".to_owned(),
            Ok(IpAddr::V6(ip)) => util::join!("[", ip.to_string(), "]"),
            _ => address.to_owned(),
        };
        util::join!(scheme, host, ":", self.bind_port.to_string())
    }
}

// Orígenes para `trusted_origins`, tal y como los envía un navegador en la cabecera `Origin`: en
// minúsculas, sin `/` final y sin el puerto por defecto del esquema. Un origen con ruta, consulta,
// fragmento o credenciales nunca coincidiría con esa cabecera, y quedaría sin efecto sin que nada
// lo indicase.
fn origins<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    Vec::<String>::deserialize(deserializer)?
        .iter()
        .map(|raw| {
            let origin = raw.trim().trim_end_matches('/').to_ascii_lowercase();
            let Some(uri) = origin.parse::<Uri>().ok().filter(|uri| {
                matches!(uri.scheme_str(), Some("http" | "https"))
                    && uri.authority().is_some_and(|a| !a.as_str().contains('@'))
                    && uri.path_and_query().is_none_or(|pq| pq.as_str() == "/")
                    && !origin.contains('#')
            }) else {
                return Err(D::Error::custom(format!(
                    "invalid origin \"{raw}\", expected scheme://host[:port] (e.g. \
                     \"https://app.example.com\")"
                )));
            };
            match (uri.scheme_str(), uri.port_u16()) {
                (Some("http"), Some(80)) | (Some("https"), Some(443)) => Ok(origin
                    .rsplit_once(':')
                    .map_or(origin.clone(), |(o, _)| o.to_owned())),
                _ => Ok(origin),
            }
        })
        .collect()
}

// Prefijo para `cookie_prefix`: vacío, para derivarlo del nombre de la aplicación, o uno válido
// (minúsculas ASCII y cifras, con `_` entre ellas), sin espacios en los extremos. Así cualquier
// nombre compuesto con él es válido, también con `__Host-` delante.
fn cookie_prefix<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let raw = String::deserialize(deserializer)?;
    let prefix = raw.trim();
    if !prefix.is_empty() && !cookie::is_valid_prefix(prefix) {
        return Err(D::Error::custom(format!(
            "invalid cookie prefix \"{raw}\", expected lowercase ASCII letters and digits, with \
             `_` only between them, up to {} characters (e.g. \"inventory\")",
            cookie::PREFIX_MAX_LEN
        )));
    }
    Ok(prefix.to_owned())
}

// Ruta para `admin_path`: absoluta, sin `/` final ni tramos vacíos, `.` o `..` (el navegador los
// resolvería antes de pedirla), y sin caracteres que el enrutador interprete (`{`, `}`, `*`...) o
// que haya que codificar en una URL.
fn admin_path<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let raw = String::deserialize(deserializer)?;
    let path = raw.trim();
    let valid = path.strip_prefix('/').is_some_and(|rest| {
        rest.split('/').all(|segment| {
            !matches!(segment, "" | "." | "..")
                && segment
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.~".contains(&b))
        })
    });
    if !valid {
        return Err(D::Error::custom(format!(
            "invalid admin path \"{raw}\", expected an absolute path without a trailing slash \
             (e.g. \"/admin\")"
        )));
    }
    Ok(path.to_owned())
}

// Nombre de cabecera para `client_ip_header`: vacío o un nombre de cabecera HTTP válido, sin
// espacios en los extremos. Un nombre que no lo fuera nunca encontraría la cabecera, y
// `HttpRequest::client_ip()` devolvería siempre `None` sin que nada lo indicase.
fn header_name<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let raw = String::deserialize(deserializer)?;
    let name = raw.trim();
    if name.eq_ignore_ascii_case("forwarded") {
        return Err(D::Error::custom(
            "the Forwarded header (RFC 7239) is not supported; use one with only addresses, such \
             as X-Forwarded-For or X-Real-IP",
        ));
    }
    if !name.is_empty() && HeaderName::from_bytes(name.as_bytes()).is_err() {
        return Err(D::Error::custom(format!(
            "invalid HTTP header name \"{name}\""
        )));
    }
    Ok(name.to_owned())
}

/// Subsección **`[server.tls]`** de la configuración: HTTPS sin *proxy* inverso.
///
/// Por defecto, el servidor atiende HTTP, y el HTTPS, si hace falta, lo pone delante un *proxy*
/// inverso. Con [`mode`](Self::mode) en `"files"` o en `"self-signed"`, el propio servidor atiende
/// HTTPS en [`bind_port`](ServerSettings::bind_port), con TLS 1.2 o 1.3, y las *cookies* se marcan
/// siempre como `Secure` (ver [`secure_cookies`](ServerSettings::secure_cookies)). Necesita la
/// *feature* `tls` de PageTop; sin ella, un modo distinto de `"off"` impide arrancar:
///
/// ```toml
/// [dependencies]
/// pagetop = { version = "...", features = ["tls"] }
/// ```
///
/// | Caso                                                       | `mode`          | Ajustes         |
/// |------------------------------------------------------------|-----------------|-----------------|
/// | Sólo HTTP, o detrás de un *proxy* con HTTPS (por defecto)  | `"off"`         | -               |
/// | Con el certificado de una autoridad, pública o propia      | `"files"`       | `cert` y `key`  |
/// | Desarrollo, pruebas o una red interna sin autoridad propia | `"self-signed"` | `names` y `dir` |
///
/// En los dos modos, [`redirect_port`](Self::redirect_port) puede atender además HTTP en otro
/// puerto sólo para redirigir a HTTPS, y [`hsts_max_age_secs`](Self::hsts_max_age_secs) pedir al
/// navegador que no vuelva a entrar por HTTP.
///
/// # Certificado autofirmado
///
/// Con `"self-signed"`, PageTop genera al arrancar un certificado para `localhost`, `127.0.0.1`,
/// `::1` y los nombres de [`names`](Self::names), válido 825 días, y lo guarda con su clave en
/// [`dir`](Self::dir): `self-signed.pem` es el certificado y `self-signed.key`, la clave, que en
/// Unix sólo puede leer su dueño. En los arranques siguientes lo reutiliza mientras cubra todos
/// esos nombres y le queden más de 30 días; si no, genera otro, con otra clave, en su lugar.
///
/// Como no lo firma ninguna autoridad, el navegador avisa de que la conexión no es de confianza
/// hasta que se acepta la excepción o se instala `self-signed.pem` como certificado de confianza en
/// el equipo, y cada certificado nuevo hay que volver a instalarlo. Quien obtenga la clave puede
/// suplantar el servidor, pero no a otros: el certificado no está autorizado a firmar certificados,
/// como lo estaría una autoridad.
#[settings]
pub struct TlsSettings {
    /// Cómo atiende HTTPS el servidor: `"off"` (por defecto), `"files"` o `"self-signed"`. Ver
    /// [`TlsMode`].
    pub mode: TlsMode,
    /// Archivo PEM con el certificado del servidor seguido de los intermedios de su cadena (el que
    /// muchas autoridades llaman `fullchain.pem`), absoluto o relativo al directorio de trabajo.
    /// Obligatorio con `"files"`.
    ///
    /// La aplicación lo lee al arrancar: al renovar el certificado, hay que reiniciarla.
    #[default = ""]
    pub cert: String,
    /// Archivo PEM con la clave privada del certificado, en PKCS#8, PKCS#1 o SEC1, absoluto o
    /// relativo al directorio de trabajo. Obligatorio con `"files"`. Si no corresponde al
    /// certificado, la aplicación no arranca.
    #[default = ""]
    pub key: String,
    /// Nombres de servidor o direcciones IP del certificado autofirmado, además de `localhost`,
    /// `127.0.0.1` y `::1`, p. ej. `["inventory.intranet", "192.168.1.20"]`. Sólo con
    /// `"self-signed"`. Uno no válido impide arrancar.
    pub names: Vec<String>,
    /// Directorio del certificado autofirmado, absoluto o relativo al directorio de trabajo. Sólo
    /// con `"self-signed"`. Se crea si no existe, y PageTop sustituye en él `self-signed.pem` y
    /// `self-signed.key` cada vez que genera otro certificado.
    #[default = "tls"]
    pub dir: String,
    /// Puerto HTTP que sólo redirige las peticiones a HTTPS, p. ej. `80` con `bind_port = 443`.
    /// Con *0* (por defecto), no se atiende HTTP. Sólo con HTTPS y distinto de
    /// [`bind_port`](ServerSettings::bind_port); si no, la aplicación no arranca.
    ///
    /// La redirección es temporal (`307 Temporary Redirect`), para que el navegador no la recuerde
    /// si ese puerto vuelve a servir la aplicación por HTTP.
    #[default = 0]
    pub redirect_port: u16,
    /// Segundos durante los que el navegador recuerda que en este servidor sólo se entra por HTTPS
    /// (cabecera `Strict-Transport-Security`, HSTS), p. ej. `2592000` (30 días). Con *0* (por
    /// defecto), no se envía. Sólo con HTTPS; si no, la aplicación no arranca.
    ///
    /// Tras la primera respuesta por HTTPS, el navegador cambia él mismo `http://` por `https://`
    /// antes de enviar nada a ese nombre, así que nadie puede quedarse con una primera petición por
    /// HTTP sin cifrar y hacerse pasar por la aplicación. Vale para el nombre con el que se entra,
    /// en cualquier puerto, pero no para sus subdominios; si se entra por una dirección IP, el
    /// navegador no lo recuerda. No se envía por [`redirect_port`](Self::redirect_port).
    ///
    /// Es difícil de deshacer: hasta que pasa ese tiempo, el navegador no vuelve a entrar en ese
    /// nombre por HTTP, y ante un certificado que no es de confianza no deja aceptar la excepción.
    /// Con `"self-signed"`, el navegador sólo lo recuerda en los equipos que han instalado el
    /// certificado, y en ellos no se podrá entrar en cuanto PageTop genere otro, hasta instalarlo o
    /// hasta que pase ese tiempo.
    ///
    /// Al activarlo, conviene subirlo por etapas, como recomienda
    /// [hstspreload.org](https://hstspreload.org/): `300` (5 minutos), `604800` (una semana) y
    /// `2592000` (30 días), comprobando en cada una que nada falla. Cada respuesta renueva el
    /// plazo, así que en una aplicación que se usa a diario un mes protege casi como un año
    /// (`31536000`), que sólo compensa en una web que se visita de tarde en tarde, con un
    /// certificado de una autoridad que se renueve a tiempo.
    #[default = 0]
    pub hsts_max_age_secs: u64,
}

// Comprueba lo que no se puede comprobar en cada ajuste de `[server.tls]` por separado.
fn check_tls(server: &ServerSettings) -> Result<(), StartupError> {
    let tls = &server.tls;
    let problem = if tls.mode != TlsMode::Off && !cfg!(feature = "tls") {
        "HTTPS needs the `tls` feature of pagetop; enable it or set mode = \"off\""
    } else if tls.mode == TlsMode::Files
        && (tls.cert.trim().is_empty() || tls.key.trim().is_empty())
    {
        "mode = \"files\" needs the cert and key files"
    } else if tls.redirect_port != 0 && tls.mode == TlsMode::Off {
        "redirect_port needs HTTPS; set mode to \"files\" or \"self-signed\""
    } else if tls.redirect_port != 0 && tls.redirect_port == server.bind_port {
        "redirect_port must differ from bind_port of [server]"
    } else if tls.hsts_max_age_secs != 0 && tls.mode == TlsMode::Off {
        "hsts_max_age_secs needs HTTPS; set mode to \"files\" or \"self-signed\""
    } else {
        return Ok(());
    };
    Err(StartupError::InvalidSettings {
        section: "server.tls",
        source: problem.into(),
    })
}

/// Sección **`[upload]`** de la configuración. Forma parte de [`Settings`].
///
/// Ajustes para guardar en el servidor los archivos subidos con [`Upload`](crate::web::Upload).
#[settings(section = "upload")]
pub struct UploadSettings {
    /// Directorio donde se guardan los archivos subidos, absoluto o relativo al directorio de
    /// trabajo. Se crea, junto con sus subdirectorios, al guardar el primer archivo.
    #[default = "uploads"]
    pub dir: String,
    /// Tamaño máximo en bytes de una petición `multipart/form-data` completa, con todos sus
    /// archivos y campos (por defecto 32 MiB). Con *0* no hay límite.
    ///
    /// Sustituye a [`max_body_size`](ServerSettings::max_body_size) de `[server]` en las peticiones
    /// con ese tipo de contenido. Para admitir varios archivos en un envío debe ser varias veces
    /// mayor que [`max_file_size`](Self::max_file_size). Una petición mayor se rechaza con
    /// `413 Payload Too Large`.
    #[default = 33_554_432]
    pub max_request_size: usize,
    /// Tamaño máximo en bytes de cada archivo (por defecto 8 MiB). Con *0* sólo limita
    /// [`max_request_size`](Self::max_request_size), que acota además la suma de todos los archivos
    /// de un mismo envío.
    ///
    /// Es el valor por defecto de [`Upload`](crate::web::Upload), que puede cambiarse para una
    /// subida concreta con `with_max_size()`.
    #[default = 8_388_608]
    pub max_file_size: u64,
    /// Número máximo de archivos de un mismo envío (por defecto 20). Con *0* no se limita.
    ///
    /// Lo aplica [`Upload::receive()`](crate::web::Upload::receive) para que un envío con cientos
    /// de archivos diminutos, que cabrían en `max_request_size`, no llene el disco de archivos.
    /// Puede cambiarse para una subida concreta con `with_max_files()`.
    #[default = 20]
    pub max_files: usize,
}

#[cfg(test)]
mod tests {
    use super::{AppSettings, DevSettings, LogSettings, ServerSettings, UploadSettings, config};
    use super::{TlsMode, check_tls};

    // `reference.toml` documents every option; with unknown keys rejected, loading it proves that
    // it only documents keys that exist, with values of the right type.
    const REFERENCE: &str = include_str!("../config/reference.toml");

    #[test]
    fn reference_toml_documents_only_existing_keys() {
        config::load_from_str::<AppSettings>(REFERENCE).unwrap();
        config::load_from_str::<DevSettings>(REFERENCE).unwrap();
        config::load_from_str::<LogSettings>(REFERENCE).unwrap();
        config::load_from_str::<ServerSettings>(REFERENCE).unwrap();
        config::load_from_str::<UploadSettings>(REFERENCE).unwrap();
    }

    #[test]
    fn tls_mode_is_read_without_case() {
        let server =
            config::load_from_str::<ServerSettings>("[server.tls]\nmode = \"Self-Signed\"")
                .unwrap();
        assert_eq!(server.tls.mode, TlsMode::SelfSigned);
        assert!(config::load_from_str::<ServerSettings>("[server.tls]\nmode = \"on\"").is_err());
    }

    #[test]
    fn tls_settings_that_cannot_work_stop_the_startup() {
        let mut server = ServerSettings::default();
        assert!(check_tls(&server).is_ok());
        // Redirecting to HTTPS needs HTTPS.
        server.tls.redirect_port = 8081;
        assert!(check_tls(&server).is_err());
        // And so does HSTS.
        server.tls.redirect_port = 0;
        server.tls.hsts_max_age_secs = 300;
        assert!(check_tls(&server).is_err());
        server.tls.redirect_port = 8081;

        // Without the `tls` feature, any mode other than "off" stops the startup.
        server.tls.mode = TlsMode::SelfSigned;
        assert_eq!(check_tls(&server).is_ok(), cfg!(feature = "tls"));
        server.tls.redirect_port = server.bind_port;
        assert!(check_tls(&server).is_err());

        server.tls.redirect_port = 0;
        server.tls.mode = TlsMode::Files;
        server.tls.cert = "cert.pem".to_owned();
        assert!(check_tls(&server).is_err());
        server.tls.key = "key.pem".to_owned();
        assert_eq!(check_tls(&server).is_ok(), cfg!(feature = "tls"));
    }
}
