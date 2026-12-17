/*!
<div align="center">

<h1>PageTop User</h1>

<p>Gestión de usuarios, autenticación, roles y permisos para <strong>PageTop</strong>.</p>

[![Doc API](https://img.shields.io/docsrs/pagetop-user?label=Doc%20API&style=for-the-badge&logo=Docs.rs)](https://docs.rs/pagetop-user)
[![Crates.io](https://img.shields.io/crates/v/pagetop-user.svg?style=for-the-badge&logo=ipfs)](https://crates.io/crates/pagetop-user)
[![Descargas](https://img.shields.io/crates/d/pagetop-user.svg?label=Descargas&style=for-the-badge&logo=transmission)](https://crates.io/crates/pagetop-user)
[![Licencia](https://img.shields.io/badge/license-MIT%2FApache-blue.svg?label=Licencia&style=for-the-badge)](https://git.cillero.es/manuelcillero/pagetop/src/branch/main/extensions/pagetop-user#licencia)

</div>

## Sobre PageTop

[PageTop](https://docs.rs/pagetop) es un entorno de desarrollo que reivindica la esencia de la web
clásica para crear soluciones web SSR (*renderizadas en el servidor*) modulares, extensibles y
configurables, basadas en HTML, CSS y JavaScript.

## Descripción general

Añade cuentas de usuario a una aplicación PageTop proporcionando registro, inicio de sesión con
sesiones en la base de datos, perfil propio, recuperación de contraseña y verificación del email por
correo, además de control de acceso con roles y permisos. Incluye las páginas de administración de
usuarios, roles, bloques de permisos y permisos en el panel de administración del núcleo.

## Guía rápida

**Añade la dependencia** a tu `Cargo.toml`:

```toml
[dependencies]
pagetop-user = "..."
```

Los usuarios y las sesiones se guardan con [`pagetop_seaorm`]: la aplicación elige el motor de base
de datos con su *feature* (`postgres`, `mysql` o `sqlite`) y configura la conexión en la sección
`[database]`.

**Declara la extensión** como dependencia de tu aplicación o de la extensión que la requiera
(`&pagetop_user::User`, como en el ejemplo de más abajo). Al arrancar crea sus tablas y, si no hay
ninguna cuenta, el primer administrador, con los datos de `[user.seed]`:

```toml
[user.seed]
admin_username = "admin"
admin_email    = "admin@example.com"
# Sin 'admin_password', se genera una aleatoria y se muestra una sola vez al crearlo.
```

**Protege tus rutas** con su acceso (`Access`): PageTop lo comprueba antes de llegar al *handler*
con los permisos que concede esta extensión, y a un usuario anónimo sin acceso le ofrece el inicio
de sesión. Dentro del *handler*, el usuario actual está en el contexto de cada [`Page`] al crearla
con [`Page::new()`], y funciones del núcleo como [`has_permission()`] lo consultan para las
comprobaciones más concretas:

```rust,no_run
use pagetop::prelude::*;
use pagetop_user::prelude::*;

#[derive(Clone, Copy, Debug)]
enum MyPermission {
    SeeDashboard,
}

impl Permission for MyPermission {
    fn key(&self) -> CowStr {
        match self {
            Self::SeeDashboard => "myapp:see_dashboard".into(),
        }
    }
}

struct MyApp;

#[async_trait]
impl Extension for MyApp {
    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![&pagetop_user::User]
    }

    fn configure_router(&self, routes: Routes) -> Routes {
        routes.route(
            "/dashboard",
            Access::Permission(&MyPermission::SeeDashboard),
            web::get(dashboard),
        )
    }
}

async fn dashboard(request: HttpRequest) -> Result<Markup, ErrorPage> {
    Page::new(request)
        .with_child(Html::with(|_| html! { h1 { "Panel" } }))
        .render().await
}
```

## Páginas

| Ruta                      | Uso                                                          |
|---------------------------|--------------------------------------------------------------|
| `/user/login`             | Inicio de sesión, con el nombre de usuario o el email.       |
| `/user/switch`            | Cambio de usuario sin salir, si lo permite `switch_user`.    |
| `/user/register`          | Registro, si lo permite `allow_registration`.                |
| `/user`                   | Perfil propio: editarlo, cambiar la contraseña o el email.   |
| `/user/signing`           | Clave de firma propia, si se usan claves de firma.           |
| `/user/password/reset`    | Recuperación de la contraseña por correo.                    |
| `/admin/user/users`       | Administración de usuarios: alta, edición, roles, bloqueo... |
| `/admin/user/roles`       | Administración de roles y de sus permisos.                   |
| `/admin/user/bundles`     | Bloques de permisos, para incluirlos en los roles.           |
| `/admin/user/permissions` | Catálogo de los permisos que declaran las extensiones.       |

## Nombres de usuario y email

Cada cuenta tiene un nombre de usuario y un email, obligatorios y únicos; se puede iniciar sesión
con cualquiera de los dos. Qué nombres de usuario se aceptan lo decide `identity_policy` en la
sección `[user]`:

```toml
[user]
identity_policy = "unicode"     # "strict" (por defecto), "unicode" o "permissive".
```

Con cualquier política, un nombre de usuario nunca contiene `@`, no se distinguen mayúsculas (`Ana`
y `ana` son el mismo usuario) y no se admiten nombres que se confunden a simple vista con otro
existente (`rnaria` si existe `maria`, o `аdmin` con una `а` cirílica). Las reglas completas de
cada política, y las del email, están en [`IdentityPolicy`](config::IdentityPolicy).

## Proveedores de autenticación

Otras extensiones pueden comprobar las credenciales del inicio de sesión con un servicio externo,
como un directorio LDAP o Active Directory. Cada una declara su proveedor con la acción
[`DeclareAuthProviders`](provider::DeclareAuthProviders), y la configuración decide con qué
fuentes, y en qué orden, se comprueban las credenciales. Por ejemplo, las dos, primero el
directorio y después la contraseña local:

```toml
[user.login]
sources = ["ldap", "local"]
```

O sólo el directorio, salvo los administradores, que conservan su contraseña local como acceso de
emergencia por si el directorio no responde (`local_fallback` sólo se aplica cuando `"local"` no
está en `sources`):

```toml
[user.login]
sources        = ["ldap"]
local_fallback = "admins"
```

Los límites de intentos, el bloqueo de cuentas, el estado de cada cuenta y las sesiones son los de
esta extensión para todas las fuentes. Una cuenta vinculada a un proveedor sólo se autentica con él,
y lo que su titular puede cambiar (contraseña, email, datos del perfil, roles) lo decide el
proveedor. La contraseña tecleada nunca se guarda ni se escribe en las trazas: el proveedor sólo la
recibe para comprobarla ([`pagetop::util::SecretStr`]).

Las operaciones que crean cuentas, las vinculan con su identidad externa o cambian sus roles no son
funciones públicas: son métodos de un [`ProviderHandle`](provider::ProviderHandle) que sólo esta
extensión construye y que entrega a cada proveedor activo. Así sus reglas viven en un único sitio:
un proveedor sólo actúa sobre sus propias cuentas, una cuenta existente sólo se vincula si un
administrador lo ha permitido en su ficha (y nunca la de un administrador), y nadie puede conceder
el acceso total. Protege de errores en un proveedor, no de código malicioso compilado en la misma
aplicación. Cada operación sobre una cuenta es una transacción
([`AccountTransaction`](provider::AccountTransaction)) en la que el proveedor guarda también sus
propios datos de la cuenta: se aplica todo o nada, y la auditoría la recibe como un solo cambio. Los
detalles están en el módulo [`provider`].

## Correos

La recuperación de contraseña, la confirmación de una nueva dirección y, con
`require_email_verification`, la verificación de las cuentas nuevas, envían un correo con un enlace
de un solo uso mediante `pagetop-mail`. También se avisa a la dirección de la cuenta cuando cambia
su contraseña (la cambie el usuario o un administrador), cuando pide cambiar su dirección y cuando
se crea o cambia su clave de firma. Hay que configurar el envío en la sección `[mail]`, incluidos el
remitente (`mail.from`), que estos correos no indican, y la URL pública de los enlaces
(`mail.base_url`). Si no se configura, los correos se escriben en las trazas en lugar de enviarse.

La recuperación de contraseña sólo se envía a cuentas activas. Mientras una dirección no está
verificada podría ser de otra persona, así que sus correos no incluyen nada que elija quien creó
la cuenta, ni el nombre de usuario ni el nombre visible. Una dirección queda verificada al
confirmarla desde el enlace del correo de verificación (abrirlo no basta: hay que pulsar un botón,
porque los servidores de correo abren los enlaces para analizarlos) o cuando la fija un
administrador.

Para cambiar su dirección, el usuario indica la nueva y su contraseña actual. La nueva no se aplica
hasta que se confirma desde el enlace que se le envía, y entonces queda verificada; mientras tanto,
la cuenta conserva la anterior, que recibe un aviso. Restablecer la contraseña descarta el cambio
pendiente: es lo que el aviso pide hacer a quien no lo ha pedido. También lo descarta un
administrador que fije otra dirección. Cada enlace sirve sólo para la dirección a la que se envió,
y los enlaces sin usar de recuperación y de verificación dejan de valer cuando cambia la dirección
de la cuenta; los de recuperación, también cuando cambia su contraseña.

Cambiar la contraseña o el email exige la contraseña actual, y sus fallos cuentan para el bloqueo
por intentos fallidos (`max_failed_logins`), como los del inicio de sesión. Una aplicación puede
pedirla igual para confirmar sus propias operaciones delicadas, con
[`password::confirm_password()`], o hacer que se firmen (ver «Firma de operaciones»).

Para que nadie pueda usar la aplicación para enviar correos a direcciones ajenas, las recuperaciones
de contraseña y los cambios de dirección se limitan por cuenta (`max_password_resets` y
`max_email_changes`), y ellos y los registros, también por dirección IP (`max_ip_requests`).

Los inicios de sesión fallidos se limitan también por dirección IP (`max_ip_failed_logins`), para
frenar a quien prueba unas pocas contraseñas habituales en muchas cuentas sin llegar a bloquear
ninguna. Detrás de un *proxy* inverso, los límites por IP requieren configurar
`server.client_ip_header`.

## Auditoría

Si la aplicación declara un auditor (ver [`pagetop_seaorm::db::audit`]), cada cambio de una cuenta,
de un rol o de un bloque de permisos le llega dentro de la transacción que lo escribe, con quién lo
hizo: si el auditor falla, el cambio se deshace. De una cuenta se entregan su alta, sus datos, su
estado (bloquearla es una desactivación, y volver a activarla, una reactivación), el acceso total,
sus roles (por su nombre técnico) y sus vínculos con proveedores de autenticación; de su contraseña
y de su clave de firma, sólo si la tiene y si cambia, nunca su *hash*. De un rol, sus datos, sus
permisos, sus bloques de permisos (por su nombre técnico) y los campos que le añaden otras
extensiones; de un bloque, sus datos y sus permisos. Los inicios de sesión, las sesiones, los
enlaces de un solo uso y el recuento de intentos no son cambios de la cuenta y no se entregan.

Lo que hace un administrador queda a su nombre; lo que hace la propia cuenta (registrarse, su
perfil, su contraseña, un enlace que confirma), al de la cuenta; y lo que trae un proveedor de
autenticación, al del sistema (sin usuario), salvo desvincular una cuenta o devolvérsela al
proveedor, que decide un administrador. El primer administrador, el de `[user.seed]`, no se entrega:
se crea al arrancar, cuando la pista de auditoría de la aplicación puede no existir todavía.

Con una fuente del historial declarada, la ficha de cada cuenta, de cada rol y de cada bloque en el
panel lleva el botón «Historial».

## Bloques de permisos

Un bloque de permisos agrupa los que suelen concederse juntos («Gestión de pedidos», «Consulta de
informes»), para incluirlo en varios roles en lugar de marcar en cada uno los mismos permisos. Un
rol tiene sus propios permisos y los de los bloques que incluye, y a los usuarios sólo se les
asignan roles; un bloque no incluye otros bloques. Cambiar los permisos de un bloque cambia los de
todos los roles que lo incluyen: su página avisa de a cuántos roles y usuarios alcanza, y sólo se
borra si ningún rol lo incluye. Si un rol incluye bloques, su ficha dice de dónde viene cada uno de
sus permisos.

Los bloques se gestionan en `/admin/user/bundles` con `user:admin_permissions`, el mismo permiso que
pide incluir uno en un rol (además de `user:admin_roles`). Los permisos de cada rol, por una vía o
por otra, se calculan al guardar, así que comprobarlos en cada petición cuesta lo mismo que sin
bloques.

## Datos públicos de las cuentas

[`account::accounts_subquery()`] no consulta la base de datos ni devuelve una lista, sino una
consulta SQL (un `query::SelectStatement`) que la aplicación usa como una tabla más junto a las
suyas. Da una fila por cuenta, también las bloqueadas, con su identificador, el nombre que se
muestra y su estado, en las columnas de [`account::Column`]. Así la aplicación lee en una sola
consulta sus propias tablas junto con el nombre o el estado de las cuentas a las que apuntan, sin
escribir los nombres de la tabla de cuentas ni de sus columnas: si la extensión los cambia, la
consulta de la aplicación sigue igual.

El nombre es el visible o, si la cuenta no tiene, el nombre de usuario:

| `username` | `display_name` | `name`      |
|------------|----------------|-------------|
| `aperez`   | `Ana Pérez`    | `Ana Pérez` |
| `zoe`      | `NULL`         | `zoe`       |

En el ejemplo, la tabla `comments` de la aplicación guarda en `user_id` la cuenta que escribió cada
comentario. La consulta enlaza las cuentas con el alias `authors`, lee cada comentario con el nombre
de su autor y deja fuera los comentarios de las cuentas bloqueadas. Las condiciones van fuera de la
subconsulta, con las columnas de `account::Column`:

```rust,no_run
use pagetop::prelude::*;
use pagetop_seaorm::db::*;
use pagetop_user::prelude::*;

fn comments_query() -> query::SelectStatement {
    let comments = query::Alias::new("comments");
    let authors = query::Alias::new("authors");
    query::Query::select()
        .column((comments.clone(), query::Alias::new("body")))
        .column((authors.clone(), account::Column::Id))
        .column((authors.clone(), account::Column::Name))
        .from(comments.clone())
        .join_subquery(
            query::JoinType::InnerJoin,
            account::accounts_subquery(),
            authors.clone(),
            query::Expr::col((authors.clone(), account::Column::Id))
                .equals((comments, query::Alias::new("user_id"))),
        )
        .and_where(
            query::Expr::col((authors, account::Column::Status))
                .ne(account::Status::Blocked.as_i16()),
        )
        .to_owned()
}
```

Con las cuentas de la tabla anterior, la columna `name` trae `Ana Pérez` o `zoe`, junto al `id` que
pide [`UserName`](component::UserName) para mostrar el nombre enlazado a su perfil.

PostgreSQL y MySQL integran la subconsulta en la consulta de la aplicación, así que cuesta lo mismo
que enlazar la tabla. SQLite también, salvo en dos casos. Con `DISTINCT`, si la subconsulta puede
quedar sin fila (como en un `LEFT JOIN`), copia antes todas las cuentas en una tabla temporal. A la
derecha de un `RIGHT JOIN` o de un `FULL JOIN` también las copia, y además recorre la copia entera
por cada fila de la otra tabla, así que con unos miles de cuentas tarda segundos; basta con
escribirlo al revés, con la subconsulta a la izquierda de un `LEFT JOIN` o de un `FULL JOIN`.

## Roles de una cuenta

[`account::role_ids_subquery()`] devuelve también una consulta, la de los identificadores de los
roles de una cuenta. Son los asignados a la cuenta más «authenticated» (que tienen siempre todas las
cuentas), y nunca «anonymous»; es decir, los mismos de los que la sesión saca los permisos.

Sirve para que la aplicación cruce, en una sola consulta, los roles de la cuenta con datos que
guarda en sus propias tablas. En el ejemplo, la tabla `approval_limits` guarda el importe máximo de
un pedido que puede aprobar cada rol («Comercial», 1.000 €; «Jefe de ventas», 10.000 €). La consulta
toma las filas de los roles de la cuenta (`in_subquery()`) y se queda con el mayor importe:

```rust,no_run
use pagetop::prelude::*;
use pagetop_seaorm::db::*;
use pagetop_user::prelude::*;

// El mayor importe que pueden aprobar los roles de la cuenta `user_id`.
fn max_amount_query(user_id: i32) -> query::SelectStatement {
    query::Query::select()
        .expr(query::Expr::col(query::Alias::new("max_amount")).max())
        .from(query::Alias::new("approval_limits"))
        .and_where(
            query::Expr::col(query::Alias::new("role_id"))
                .in_subquery(account::role_ids_subquery(user_id)),
        )
        .to_owned()
}
```

Una cuenta con los dos roles puede aprobar hasta 10.000 €; si ninguno de sus roles tiene importe, el
resultado es `NULL`.

## Campos de otras extensiones

Una extensión que guarda datos propios de cada rol, como el importe máximo de `approval_limits` del
ejemplo anterior, o de cada cuenta, puede pedirlos en el formulario del rol o de la cuenta en el
panel, en lugar de en una pantalla aparte, implementando [`fields::RecordFields`]. Se comprueban
antes de escribir nada y se guardan en la misma transacción que el registro, así que un fallo no
deja nada a medias; se auditan como columnas del propio registro, y aparecen con sus datos en su
consulta y en su historial. La extensión puede exigir un permiso propio para cambiarlos. Ver el
módulo [`fields`].

## Datos de sesión

Otras extensiones pueden guardar en la sesión valores pequeños que acompañan al usuario mientras
dure, como el centro en el que trabaja. Se guardan con [`session::set_value()`] desde un *handler*
`POST`, que antes comprueba que el usuario puede elegir ese valor, y se leen con
[`Account::session_value()`](account::Account::session_value) en cada petición de esa sesión.
También desde la acción [`AfterSessionResolved`](actions::AfterSessionResolved), por ejemplo para
llevar al usuario a elegirlo si aún no lo ha hecho:

```rust,no_run
use pagetop::prelude::*;
use pagetop_user::prelude::*;

// En Extension::actions(): pagetop_user::actions::AfterSessionResolved::new(require_site)
fn require_site(request: &HttpRequest, account: &Account) -> Option<Response> {
    if request.method() != web::http::Method::GET
        || request.path() == "/site"
        || account.session_value::<i32>("myapp.site").is_some()
    {
        return None;
    }
    Some(Redirect::see_other("/site"))
}
```

Duran lo que la sesión y se borran con ella, y cada inicio de sesión empieza sin ellos. Se guardan
con la sesión en la base de datos, hasta 4 KiB en JSON, nunca en la *cookie*.

## Cambio de usuario

En un equipo que comparten varias personas, `switch_user` de `[user.login]` añade «Cambiar de
usuario» al menú de la cuenta: el formulario de inicio de sesión, sin cerrar antes la sesión
abierta y sin «Recuérdame». Si las credenciales son correctas, se cierra la sesión anterior, con
sus datos, y el nuevo usuario entra en la portada, no en la página en la que estaba el anterior:
podría no tener acceso a ella, y vería sin pedirlo lo que el otro tenía abierto. Lo que éste
hubiera escrito sin guardar en esa pestaña se pierde, porque no se le puede atribuir al nuevo. Las
demás pestañas del navegador siguen mostrando lo que tenían, pero no se acepta nada que se envíe
desde ellas, porque sus páginas se pintaron para el usuario anterior (ver «Páginas de otro
usuario» en [`pagetop::web`]): un formulario recibe una página que pide volver atrás, copiar lo
que no se haya guardado y recargar, y una petición HTMX recarga la página. Si el anterior vuelve a
entrar, sus pestañas siguen valiendo. Si las credenciales no son correctas, la sesión anterior
sigue abierta. «Cancelar» vuelve a la página de la que se venía.

```toml
[user.login]
switch_user = true
```

Iniciar sesión cierra siempre la sesión que ya tuviera el navegador. Un formulario de inicio de
sesión que se abrió en otra pestaña antes de que alguien entrara ya no se acepta, porque se pintó
sin sesión. Los filtros que recuerdan los listados
([`pagetop::web::remember_query()`]) son del usuario que los guardó: quien entra después no los ve.

## Firma de operaciones

Algunas operaciones deben quedar firmadas por quien las hace, y en un equipo compartido la sesión
abierta puede no ser de quien está delante. El campo [`SigningField`](component::SigningField) va al
final del formulario de la operación, en lugar de su botón de guardar: muestra quién firma («Firma:
Ana García, responsable de la entrevista») y pide su contraseña o, con las claves de firma
activadas, una clave de firma más fácil de teclear, de 4 a 16 letras (A-Z) o cifras (0-9), sin
distinguir mayúsculas (el mínimo se puede subir con `min_length`). El *handler* confirma la firma
con [`signing::confirm()`] antes de guardar nada.

```toml
[user.signing]
enabled = true
```

Cada usuario crea o cambia su clave desde el perfil, con su contraseña, o la crea al firmar por
primera vez. Tras `max_failures` fallos seguidos (3 por defecto) se desactiva, y el campo pide la
contraseña y una clave nueva; esos fallos no cuentan para el bloqueo de la cuenta. Un acierto los
pone a cero y avisa a quien firma de los que había, por si no son suyos; hasta que acierte o elija
otra clave, se le avisa también cada vez que inicia sesión. La clave no depende de la contraseña:
cambiar o restablecer una no cambia la otra.

Con «No soy Ana García», firma otra persona, Luis por ejemplo, con su usuario y su contraseña, que
cuentan como un inicio de sesión: si Luis puede hacer la operación, se guarda con su firma y la
sesión pasa a ser de Luis; si no, no se guarda nada y la sesión no cambia. La clave también puede
pedirse una sola vez, para entrar en una pantalla: lo que se hace dentro se atribuye a la sesión, y
lo que deba firmarse sigue pidiéndola. Y las operaciones más críticas pueden pedir siempre la
contraseña, aunque haya claves de firma ([`signing::Credential::Password`]). Los cambios de un
catálogo de `pagetop-catalog` también pueden firmarse, en las pantallas que genera esa extensión. El
módulo [`signing`] lo explica con ejemplos y con los niveles de comprobación que se pueden combinar.

## Cookies

Al iniciar sesión se crea la *cookie* de sesión, `<prefijo>_session`, con el prefijo de las
*cookies* de la aplicación ([`pagetop::web::cookie_name()`]). Es propia, `HttpOnly` y con un
identificador aleatorio que la aplicación guarda en la base de datos. Se borra al cerrar sesión. Con
`secure_cookies` de `[server]` activado, como debe estar si la aplicación se sirve por HTTPS, sólo
viaja por HTTPS y lleva `__Host-` delante del nombre, para que otro subdominio no pueda
suplantarla.

Sin marcar «Recuérdame», el navegador la borra al cerrarse, y la sesión deja de valer tras
`idle_secs` sin uso. Es una *cookie* de autenticación para un servicio que el propio usuario pide,
así que en España y en la Unión Europea no requiere su aceptación: las normas y guías en que se basa
están en [*Cookies*](pagetop::web#cookies), en el módulo `web` de PageTop.

Con «Recuérdame», la sesión se conserva aunque se cierre el navegador, hasta `remember_idle_secs`
sin uso (14 días por defecto). El dictamen 04/2012 del Grupo de Trabajo del Artículo 29 (WP194) no
exime estas *cookies* de inicio de sesión persistente, pero considera suficiente que sea el usuario
quien la pida marcando expresamente la casilla, siempre que sepa que se usa una *cookie*. Por eso el
formulario de acceso lo indica en el texto de ayuda de la casilla, que además desaconseja marcarla
en un equipo compartido. La aplicación sólo tiene que declararla también en su política de
*cookies*.
*/

use pagetop::prelude::*;
use pagetop_seaorm::install_migrations;

use std::sync::LazyLock;

pub mod account;
pub mod actions;
pub mod config;
pub mod error;
pub mod fields;
pub mod password;
pub mod permission;
pub mod provider;
pub mod session;
pub mod signing;

pub(crate) mod auth;
pub(crate) mod entity;
pub(crate) mod handlers;
pub(crate) mod identity;
pub(crate) mod mail;
pub(crate) mod middleware;
pub(crate) mod migration;
pub(crate) mod service;
pub(crate) mod throttle;
pub(crate) mod token;
pub(crate) mod trail;

pub mod component;

include_locales!(LOCALES_USER);

/// *Prelude* de la extensión.
pub mod prelude {
    pub use crate::account;
    pub use crate::account::Account;
    pub use crate::component::LoginForm;
    pub use crate::component::SigningField;
    pub use crate::component::UserName;
    pub use crate::component::{AccountMenu, account_menu};
    pub use crate::error::AuthError;
}

// **< Rutas HTTP (fijas) >*************************************************************************

// Declaradas en la raíz del crate: un ítem privado aquí ya es visible desde cualquier módulo del
// crate (todos son descendientes de la raíz), así que `pub(crate)` sería redundante.

// GET - muestra el formulario de inicio de sesión.
// POST - valida las credenciales y abre la sesión.
const LOGIN_PATH: &str = "/user/login";
// POST - cierra la sesión activa y redirige al formulario de login.
const LOGOUT_PATH: &str = "/user/logout";
// GET - muestra el formulario para entrar con otra cuenta sin cerrar antes la sesión (si lo permite
//       `[user.login] switch_user`).
// POST - valida las credenciales, abre la nueva sesión y cierra la anterior.
const SWITCH_PATH: &str = "/user/switch";
// GET - muestra el formulario de registro.
// POST - crea la cuenta de usuario.
const REGISTER_PATH: &str = "/user/register";
// GET - perfil del usuario autenticado; redirige a LOGIN_PATH si no hay sesión activa.
const PROFILE_PATH: &str = "/user";
// Con el sufijo `/{id}`: GET - perfil público del usuario (requiere `user:view_profiles`, salvo el
//                            propio).
// GET - muestra el formulario de edición del perfil propio (requiere `user:edit_own_profile`).
// POST - guarda los cambios.
const PROFILE_EDIT_PATH: &str = "/user/edit";
// GET - muestra el formulario de cambio de la contraseña propia (requiere
//       `user:change_own_password`).
// POST - aplica la nueva contraseña tras comprobar la actual.
const PROFILE_PASSWORD_PATH: &str = "/user/password";
// GET - muestra el formulario para crear o cambiar la clave de firma propia (si lo permite
//       `[user.signing] enabled`).
// POST - la guarda tras comprobar la contraseña.
const PROFILE_SIGNING_PATH: &str = "/user/signing";
// GET - muestra el formulario de cambio del email propio (requiere `user:edit_own_profile`).
// POST - comprueba la contraseña y envía el enlace de confirmación a la nueva dirección.
// Con el sufijo `/{uid}/{token}`: GET - pide confirmar la nueva dirección.
//                                 POST - la aplica.
const EMAIL_PATH: &str = "/user/email";
// GET - muestra el formulario de solicitud de restablecimiento.
// POST - inicia el flujo (envío del token).
// Con el sufijo `/{uid}/{token}`: GET - muestra el formulario de nueva contraseña.
//                                 POST - la aplica.
const PASSWORD_RESET_PATH: &str = "/user/password/reset";
// Con el sufijo `/{uid}/{token}`: GET - pide confirmar la dirección de email del usuario.
//                                 POST - la confirma.
const VERIFY_PATH: &str = "/user/verify";

// **< Rutas de administración >********************************************************************

// Relativas a la raíz del panel de administración, como se declaran sus páginas, y completas (ver
// `admin_path()`), para montar las rutas y enlazar.

// Listado, alta, edición, asignación de roles, bloqueo/activación, restablecimiento de contraseña e
// historial de usuarios.
const ADMIN_USERS: &str = "user/users";
static ADMIN_USERS_PATH: LazyLock<String> = LazyLock::new(|| admin_path(ADMIN_USERS));
// Listado, alta, edición, eliminación, asignación de permisos e historial de roles.
const ADMIN_ROLES: &str = "user/roles";
static ADMIN_ROLES_PATH: LazyLock<String> = LazyLock::new(|| admin_path(ADMIN_ROLES));
// Listado, alta, edición, eliminación e historial de bloques de permisos.
const ADMIN_BUNDLES: &str = "user/bundles";
static ADMIN_BUNDLES_PATH: LazyLock<String> = LazyLock::new(|| admin_path(ADMIN_BUNDLES));
// Catálogo de permisos registrados, agrupado por extensión (sólo lectura).
const ADMIN_PERMISSIONS: &str = "user/permissions";

// Ruta del perfil público del usuario `id`: `{PROFILE_PATH}/{id}`.
fn profile_path(id: i32) -> String {
    util::join!(PROFILE_PATH, "/", id.to_string())
}

// Ruta de una acción sobre el usuario `id`: `{ADMIN_USERS_PATH}/{id}/{tail}`.
fn user_path(id: i32, tail: &str) -> String {
    util::join!(ADMIN_USERS_PATH.as_str(), "/", id.to_string(), "/", tail)
}

// Ruta de una acción sobre el rol `id`: `{ADMIN_ROLES_PATH}/{id}/{tail}`.
fn role_path(id: i32, tail: &str) -> String {
    util::join!(ADMIN_ROLES_PATH.as_str(), "/", id.to_string(), "/", tail)
}

// Ruta de una acción sobre el bloque de permisos `id`: `{ADMIN_BUNDLES_PATH}/{id}/{tail}`.
fn bundle_path(id: i32, tail: &str) -> String {
    util::join!(ADMIN_BUNDLES_PATH.as_str(), "/", id.to_string(), "/", tail)
}

// **< Páginas del panel de administración >********************************************************

// Declara las páginas de usuarios, roles, bloques de permisos y permisos en el panel de
// administración, bajo la sección integrada `"people"`. Las rutas y sus handlers ya están
// registrados en `configure_router()`; esta declaración sólo aporta el metadato (título, sección,
// permiso) para que aparezcan en el panel. Los bloques exigen el permiso de administrar permisos:
// incluir uno en un rol o cambiar los suyos concede permisos.
fn declare_admin_pages(bag: &mut AdminPageBag) {
    bag.add(
        AdminPage::new(
            ADMIN_USERS,
            "people",
            Lc::t("title-admin-users", &LOCALES_USER),
            &permission::UserPermission::AdminUsers,
        )
        .with_description(Lc::t("description-admin-users", &LOCALES_USER))
        .with_icon(Icon::with(icon::Core::Person)),
    );
    bag.add(
        AdminPage::new(
            ADMIN_ROLES,
            "people",
            Lc::t("title-admin-roles", &LOCALES_USER),
            &permission::UserPermission::AdminRoles,
        )
        .with_description(Lc::t("description-admin-roles", &LOCALES_USER))
        .with_weight(10)
        .with_icon(Icon::with(icon::Core::Shield)),
    );
    bag.add(
        AdminPage::new(
            ADMIN_BUNDLES,
            "people",
            Lc::t("title-admin-bundles", &LOCALES_USER),
            &permission::UserPermission::AdminPermissions,
        )
        .with_description(Lc::t("description-admin-bundles", &LOCALES_USER))
        .with_weight(15)
        .with_icon(Icon::with(icon::Core::Layers)),
    );
    bag.add(
        AdminPage::new(
            ADMIN_PERMISSIONS,
            "people",
            Lc::t("title-admin-permissions", &LOCALES_USER),
            &permission::UserPermission::AdminPermissions,
        )
        .with_description(Lc::t("description-admin-permissions", &LOCALES_USER))
        .with_weight(20)
        .with_icon(Icon::with(icon::Core::Key)),
    );
}

// **< Roles de sistema (fijos) >*******************************************************************

// Sembrados con id fijo en `migration/m20260629_000002_create_roles.rs` y bloqueados (`locked`);
// no se borran ni cambian de id. Ninguno se asigna en `user_role` (ver `is_system_role()`).

// Implícito para las peticiones sin sesión; sus permisos no se aplican a ninguna cuenta.
const ANONYMOUS_ROLE_ID: i32 = 1;
// Implícito para toda cuenta autenticada; sus permisos se aplican a todas ellas.
const AUTHENTICATED_ROLE_ID: i32 = 2;

// Un rol de sistema no se asigna a ningún usuario: si «anonymous» llegara a `user_role`, esa cuenta
// recibiría los permisos pensados sólo para peticiones sin sesión.
fn is_system_role(role_id: i32) -> bool {
    role_id == ANONYMOUS_ROLE_ID || role_id == AUTHENTICATED_ROLE_ID
}

// Etiqueta visible de un rol. Las de los roles de sistema se traducen: la migración las guarda en
// inglés y, al estar bloqueados, no se pueden editar.
fn role_label(role_id: i32, label: &str) -> Lc {
    match role_id {
        ANONYMOUS_ROLE_ID => Lc::t("role-anonymous", &LOCALES_USER),
        AUTHENTICATED_ROLE_ID => Lc::t("role-authenticated", &LOCALES_USER),
        _ => Lc::n(label.to_owned()),
    }
}

// **< Extension >**********************************************************************************

/// Implementa la extensión.
pub struct User;

#[async_trait]
impl Extension for User {
    fn name(&self) -> Lc {
        Lc::t("extension_name", &LOCALES_USER)
    }

    fn description(&self) -> Lc {
        Lc::t("extension_description", &LOCALES_USER)
    }

    fn settings(&self) -> Option<&'static dyn LoadSettings> {
        Some(&config::SETTINGS)
    }

    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![
            &pagetop_seaorm::SeaORM,
            &pagetop_htmx::Htmx,
            &pagetop_mail::Mail,
        ]
    }

    fn actions(&self) -> Vec<ActionBox> {
        actions![
            // Comprueba permisos mediante el modelo RBAC almacenado en BD.
            action::auth::CheckPermission::new(middleware::check_rbac_permission),
            // Ofrece el inicio de sesión a un usuario anónimo sin acceso a una ruta.
            action::auth::AnonymousDenied::new(handlers::account::offer_login),
            // Registra los permisos propios de la extensión.
            action::auth::DeclarePermissions::new(permission::declare_builtin_permissions),
            // Declara las páginas de usuarios, roles, bloques y permisos en el panel.
            action::admin::DeclareAdminPages::new(declare_admin_pages),
            // Declara las vistas previas de los correos de recuperación y verificación.
            pagetop_mail::DeclareMailPreviews::new(mail::declare_previews),
        ]
    }

    async fn initialize(&self) -> Result<(), BoxError> {
        install_migrations!(
            m20260629_000001_create_users,
            m20260629_000002_create_roles,
            m20260629_000003_create_user_roles,
            m20260629_000004_create_role_permissions,
            m20260629_000005_create_sessions,
            m20260629_000006_create_user_tokens,
            m20261111_000007_create_user_identities,
            m20261207_000008_create_permission_bundles,
            m20261207_000009_create_bundle_permissions,
            m20261207_000010_create_role_bundles,
            m20261207_000011_create_role_effective_permissions,
        )?;
        signing::check_settings()?;
        provider::initialize()?;
        // Los permisos de «anonymous» en memoria sobreviven a una nueva preparación en el mismo
        // proceso (las pruebas lo hacen), que puede usar otra base de datos.
        session::invalidate_anonymous_permissions();
        auth::seed_initial_data().await?;
        Ok(())
    }

    fn configure_router(&self, routes: Routes) -> Routes {
        let edit_own_profile = Access::Permission(&permission::UserPermission::EditOwnProfile);
        let change_own_password =
            Access::Permission(&permission::UserPermission::ChangeOwnPassword);
        routes
            .public_route(
                LOGIN_PATH,
                web::get(handlers::auth::login_get).post(handlers::auth::login_post),
            )
            .public_route(LOGOUT_PATH, web::post(handlers::auth::logout_post))
            .public_route(
                SWITCH_PATH,
                web::get(handlers::auth::switch_get).post(handlers::auth::switch_post),
            )
            .public_route(
                REGISTER_PATH,
                web::get(handlers::auth::register_get).post(handlers::auth::register_post),
            )
            .route(
                PROFILE_PATH,
                Access::Authenticated,
                web::get(handlers::account::profile_get),
            )
            .public_route(
                &format!("{}/{{id}}", PROFILE_PATH),
                web::get(handlers::account::public_profile_get),
            )
            .route(
                PROFILE_EDIT_PATH,
                edit_own_profile,
                web::get(handlers::account::profile_edit_get)
                    .post(handlers::account::profile_edit_post),
            )
            .route(
                PROFILE_PASSWORD_PATH,
                change_own_password,
                web::get(handlers::account::password_get).post(handlers::account::password_post),
            )
            .route(
                PROFILE_SIGNING_PATH,
                Access::Authenticated,
                web::get(handlers::account::signing_get).post(handlers::account::signing_post),
            )
            .route(
                EMAIL_PATH,
                edit_own_profile,
                web::get(handlers::account::email_get).post(handlers::account::email_post),
            )
            .public_route(
                &format!("{}/{{uid}}/{{token}}", EMAIL_PATH),
                web::get(handlers::account::email_confirm_get)
                    .post(handlers::account::email_confirm_post),
            )
            .public_route(
                PASSWORD_RESET_PATH,
                web::get(handlers::auth::password_reset_get)
                    .post(handlers::auth::password_reset_post),
            )
            .public_route(
                &format!("{}/{{uid}}/{{token}}", PASSWORD_RESET_PATH),
                web::get(handlers::auth::password_reset_confirm_get)
                    .post(handlers::auth::password_reset_confirm_post),
            )
            .public_route(
                &format!("{}/{{uid}}/{{token}}", VERIFY_PATH),
                web::get(handlers::auth::verify_email_get).post(handlers::auth::verify_email_post),
            )
            .admin_route(
                ADMIN_USERS,
                web::remember_query(web::get(handlers::admin::users::list_get)),
            )
            .admin_route(
                &format!("{ADMIN_USERS}/new"),
                web::get(handlers::admin::users::new_get).post(handlers::admin::users::new_post),
            )
            .admin_route(
                &format!("{ADMIN_USERS}/{{id}}/edit"),
                web::get(handlers::admin::users::edit_get).post(handlers::admin::users::edit_post),
            )
            .admin_route(
                &format!("{ADMIN_USERS}/{{id}}/view"),
                web::get(handlers::admin::users::view_get),
            )
            .admin_route(
                &format!("{ADMIN_USERS}/{{id}}/history"),
                web::get(handlers::admin::users::history_get),
            )
            .admin_route(
                &format!("{ADMIN_USERS}/{{id}}/status"),
                web::post(handlers::admin::users::status_post),
            )
            .admin_route(
                &format!("{ADMIN_USERS}/{{id}}/admin"),
                web::post(handlers::admin::users::admin_post),
            )
            .admin_route(
                &format!("{ADMIN_USERS}/{{id}}/identity"),
                web::post(handlers::admin::users::identity_post),
            )
            .admin_route(
                &format!("{ADMIN_USERS}/{{id}}/password"),
                web::get(handlers::admin::users::password_get)
                    .post(handlers::admin::users::password_post),
            )
            .admin_route(
                ADMIN_ROLES,
                web::remember_query(web::get(handlers::admin::roles::list_get)),
            )
            .admin_route(
                &format!("{ADMIN_ROLES}/new"),
                web::get(handlers::admin::roles::new_get).post(handlers::admin::roles::new_post),
            )
            .admin_route(
                &format!("{ADMIN_ROLES}/{{id}}/edit"),
                web::get(handlers::admin::roles::edit_get).post(handlers::admin::roles::edit_post),
            )
            .admin_route(
                &format!("{ADMIN_ROLES}/{{id}}/view"),
                web::get(handlers::admin::roles::view_get),
            )
            .admin_route(
                &format!("{ADMIN_ROLES}/{{id}}/history"),
                web::get(handlers::admin::roles::history_get),
            )
            .admin_route(
                &format!("{ADMIN_ROLES}/{{id}}/delete"),
                web::post(handlers::admin::roles::delete_post),
            )
            .admin_route(
                &format!("{ADMIN_ROLES}/{{id}}/permissions"),
                web::get(handlers::admin::roles::permissions_get)
                    .post(handlers::admin::roles::permissions_post),
            )
            .admin_route(
                ADMIN_BUNDLES,
                web::remember_query(web::get(handlers::admin::bundles::list_get)),
            )
            .admin_route(
                &format!("{ADMIN_BUNDLES}/new"),
                web::get(handlers::admin::bundles::new_get)
                    .post(handlers::admin::bundles::new_post),
            )
            .admin_route(
                &format!("{ADMIN_BUNDLES}/{{id}}/edit"),
                web::get(handlers::admin::bundles::edit_get)
                    .post(handlers::admin::bundles::edit_post),
            )
            .admin_route(
                &format!("{ADMIN_BUNDLES}/{{id}}/view"),
                web::get(handlers::admin::bundles::view_get),
            )
            .admin_route(
                &format!("{ADMIN_BUNDLES}/{{id}}/history"),
                web::get(handlers::admin::bundles::history_get),
            )
            .admin_route(
                &format!("{ADMIN_BUNDLES}/{{id}}/delete"),
                web::post(handlers::admin::bundles::delete_post),
            )
            .admin_route(
                ADMIN_PERMISSIONS,
                web::get(handlers::admin::permissions::list_get),
            )
    }

    fn configure_middleware(&self, layers: Layers) -> Layers {
        layers.layer(web::middleware::from_fn(middleware::session_middleware))
    }
}
