/*!
<div align="center">

<img src="https://git.cillero.es/manuelcillero/pagetop/raw/branch/main/assets/banner.png" />

<h1>PageTop</h1>

<p>Un entorno para el desarrollo de soluciones web modulares, extensibles y configurables.</p>

[![Doc API](https://img.shields.io/docsrs/pagetop?label=Doc%20API&style=for-the-badge&logo=Docs.rs)](https://docs.rs/pagetop)
[![Crates.io](https://img.shields.io/crates/v/pagetop.svg?style=for-the-badge&logo=ipfs)](https://crates.io/crates/pagetop)
[![Descargas](https://img.shields.io/crates/d/pagetop.svg?label=Descargas&style=for-the-badge&logo=transmission)](https://crates.io/crates/pagetop)
[![Licencia](https://img.shields.io/badge/license-MIT%2FApache-blue.svg?label=Licencia&style=for-the-badge)](https://git.cillero.es/manuelcillero/pagetop#licencia)

<br>
</div>

PageTop reivindica la esencia de la web clásica usando [Rust](https://www.rust-lang.org/es) para la
creación de soluciones web SSR (*renderizadas en el servidor*) basadas en HTML, CSS y JavaScript.
Ofrece un conjunto de herramientas que los desarrolladores pueden implementar, extender o adaptar
según las necesidades de cada proyecto, incluyendo:

  * **Acciones** (*actions*): alteran la lógica interna de una funcionalidad interceptando su flujo
    de ejecución.
  * **Componentes** (*components*): encapsulan HTML, CSS y JavaScript en unidades funcionales,
    configurables y reutilizables.
  * **Extensiones** (*extensions*): añaden, extienden o personalizan funcionalidades usando las APIs
    de PageTop o de terceros.
  * **Temas** (*themes*): son extensiones que permiten modificar la apariencia de páginas y
    componentes.

## Guía rápida

La aplicación más sencilla de PageTop se ve así:

```rust,no_run
use pagetop::prelude::*;

#[pagetop::main]
async fn main() -> std::io::Result<()> {
    Application::new().await.run().await
}
```

Este código arranca el servidor de PageTop. Con la configuración por defecto, muestra una página de
bienvenida accesible desde un navegador local en la dirección `http://localhost:8080`.

Para personalizar el servicio, puedes crear una extensión de PageTop de la siguiente manera:

```rust,no_run
use pagetop::prelude::*;

struct HelloWorld;

#[async_trait]
impl Extension for HelloWorld {
    fn configure_router(&self, routes: Routes) -> Routes {
        routes.public_route("/", web::get(hello_world))
    }
}

async fn hello_world(request: HttpRequest) -> Result<Markup, ErrorPage> {
    Page::new(request)
        .with_child(Html::with(|_| html! { h1 { "Hello World!" } }))
        .render().await
}

#[pagetop::main]
async fn main() -> std::io::Result<()> {
    Application::prepare(&HelloWorld).await.run().await
}
```

Este programa implementa una extensión llamada `HelloWorld` que sirve una página web en la ruta raíz
(`/`) mostrando el texto «Hello World!» dentro de un elemento HTML `<h1>`.
*/

#![cfg_attr(docsrs, feature(doc_cfg))]
#![doc(
    html_favicon_url = "https://git.cillero.es/manuelcillero/pagetop/raw/branch/main/assets/favicon.ico"
)]

// Alias para que las rutas absolutas `::pagetop::...` generadas por las macros funcionen en el
// propio *crate*, en *crates* externos y en *doctests*.
extern crate self as pagetop;

use std::collections::HashMap;
use std::ops::Deref;

// **< RE-EXPORTED >********************************************************************************

/// Versión de PageTop, obtenida en tiempo de compilación (`CARGO_PKG_VERSION`).
///
/// Útil para versionar recursos estáticos de PageTop desde otros *crates*. Por ejemplo:
///
/// ```rust,no_run
/// use pagetop::prelude::*;
///
/// pub struct MyTheme;
///
/// #[async_trait]
/// impl Extension for MyTheme {
///     fn theme(&self) -> Option<ThemeRef> {
///         Some(&Self)
///     }
/// }
///
/// #[async_trait]
/// impl Theme for MyTheme {
///     fn before_render_page_body(&self, page: &mut Page) {
///         page
///             .alter_assets(
///                 StyleSheet::from("/pagetop/css/basic.min.css").with_version(PAGETOP_VERSION),
///             )
///             .alter_assets(
///                 StyleSheet::from("/mytheme/styles.css").with_version(env!("CARGO_PKG_VERSION")),
///             );
///     }
/// }
/// ```
/// Donde `PAGETOP_VERSION` identifica la versión de PageTop y `env!("CARGO_PKG_VERSION")` hace
/// referencia a la versión del *crate* que lo usa.
pub const PAGETOP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Re-exporta el atributo [`async_trait`] para implementar traits con métodos `async`.
///
/// Si en el ámbito se declara `use pagetop::prelude::*` o `use pagetop::async_trait;` basta con
/// usar el nombre corto `#[async_trait]`. Otra opción es usar su forma cualificada
/// `#[pagetop::async_trait]`.
///
/// Al estar incluido en PageTop, no hace falta añadir la dependencia `async-trait` en el
/// `Cargo.toml` del proyecto.
///
/// En proyectos que crean extensiones de PageTop, su uso es necesario cuando se sobrescribe
/// [`initialize()`], [`start()`] o [`shutdown()`] en un bloque [`impl Extension`].
///
/// [`async_trait`]: https://docs.rs/async-trait
/// [`initialize()`]: crate::core::extension::Extension::initialize
/// [`start()`]: crate::core::extension::Extension::start
/// [`shutdown()`]: crate::core::extension::Extension::shutdown
/// [`impl Extension`]: crate::core::extension::Extension
pub use async_trait::async_trait;

pub use pagetop_macros::{AutoDefault, builder_fn, builder_impl, html, main, settings, test};

// Lo usa el código que genera `#[settings]`, para que las extensiones no necesiten declarar `serde`
// como dependencia sólo para sus ajustes.
#[doc(hidden)]
pub use serde;

pub use pagetop_statics::{StaticFile, resource};

pub use getter_methods::Getters;

/// Contenedor para un paquete de recursos embebidos.
#[derive(AutoDefault)]
pub struct StaticResources {
    bundle: HashMap<&'static str, StaticFile>,
}

impl StaticResources {
    /// Crea un contenedor para un paquete de recursos generado por `build.rs` (consultar
    /// [`pagetop_build`](https://docs.rs/pagetop-build)).
    pub fn new(bundle: HashMap<&'static str, StaticFile>) -> Self {
        Self { bundle }
    }
}

impl Deref for StaticResources {
    type Target = HashMap<&'static str, StaticFile>;

    fn deref(&self) -> &Self::Target {
        &self.bundle
    }
}

/// Alias para un error cualquiera, `Box<dyn std::error::Error + Send + Sync>`.
///
/// Lo devuelven [`Extension::initialize()`](crate::core::extension::Extension::initialize) y
/// [`Extension::start()`](crate::core::extension::Extension::start) para que cada extensión pueda
/// propagar con `?` sus propios tipos de error sin convertirlos.
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Alias para `Cow<'static, str>`.
///
/// Es un puntero inteligente con semántica *copy-on-write* para cadenas. Permite reutilizar
/// literales estáticos sin asignación de memoria adicional y, al mismo tiempo, aceptar cadenas
/// dinámicas representadas como `String`.
pub type CowStr = std::borrow::Cow<'static, str>;

/// Identificador único de un tipo estático durante la ejecución de la aplicación.
///
/// **Nota:** El valor es único sólo dentro del proceso actual y cambia en cada compilación.
pub type UniqueId = std::any::TypeId;

/// Representa el peso lógico de una instancia en una colección ordenada por pesos.
///
/// Las instancias con pesos **más bajos**, incluyendo valores negativos, se situarán antes en la
/// ordenación. Acepta valores `i8` de -128 a 127.
pub type Weight = i8;

// **< API >****************************************************************************************

// Macros y funciones útiles.
pub mod util;
// Carga las opciones de configuración.
pub mod config;
// Opciones de configuración globales.
pub mod global;
// Gestión de trazas y registro de eventos de la aplicación.
pub mod trace;
// HTML en código.
pub mod html;
// Localización.
pub mod locale;
// Traducciones de PageTop, en la raíz para que `t!` las encuentre también en el núcleo.
include_locales!(LOCALES_PAGETOP);
// Soporte a fechas y horas.
pub mod datetime;
// Tipos y funciones esenciales para crear acciones, componentes, extensiones y temas.
pub mod core;
// Identidad del usuario y sistema de autorización extensible.
pub mod auth;
// Secciones y páginas del panel de administración que declaran las extensiones.
pub mod admin;
// Respuestas a peticiones web en sus diferentes formatos.
pub mod response;
// Gestión del servidor y rutas web.
pub mod web;
// Reúne acciones, componentes, extensiones y temas predefinidos.
pub mod base;
// Prepara y ejecuta la aplicación.
pub mod app;

// **< PRELUDE >************************************************************************************

pub mod prelude;
