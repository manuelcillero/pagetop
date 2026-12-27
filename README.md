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

## Proyecto

El código se organiza en un *workspace* donde actualmente se incluyen los siguientes subproyectos:

  * **[pagetop](https://git.cillero.es/manuelcillero/pagetop/src/branch/main/src)**, con el código
    fuente de la librería principal. Reúne algunos de los *crates* más estables y populares del
    ecosistema Rust para proporcionar APIs y recursos para la creación avanzada de soluciones web.

### Auxiliares

  * **[pagetop-build](https://git.cillero.es/manuelcillero/pagetop/src/branch/main/helpers/pagetop-build)**,
    prepara los archivos estáticos o archivos SCSS compilados para incluirlos en el binario de las
    aplicaciones PageTop durante la compilación de los ejecutables.

  * **[pagetop-macros](https://git.cillero.es/manuelcillero/pagetop/src/branch/main/helpers/pagetop-macros)**,
    proporciona una colección de macros procedurales que mejoran la experiencia de desarrollo con
    PageTop.

  * **[pagetop-minimal](https://git.cillero.es/manuelcillero/pagetop/src/branch/main/helpers/pagetop-minimal)**,
    ofrece macros declarativas esenciales para optimizar tareas comunes como la composición de
    texto, la concatenación de cadenas y el manejo de colecciones clave-valor.

  * **[pagetop-statics](https://git.cillero.es/manuelcillero/pagetop/src/branch/main/helpers/pagetop-statics)**,
    permite incluir archivos estáticos en el ejecutable de las aplicaciones PageTop para servirlos
    de forma eficiente, con detección de cambios que optimizan el tiempo de compilación.

### Extensiones

  * **[pagetop-admin](https://git.cillero.es/manuelcillero/pagetop/src/branch/main/extensions/pagetop-admin)**,
    páginas de ajustes del panel de administración que se guardan en la base de datos y se cambian
    desde el propio panel.

  * **[pagetop-aliner](https://git.cillero.es/manuelcillero/pagetop/src/branch/main/extensions/pagetop-aliner)**,
    es un tema para demos y pruebas que muestra esquemáticamente la composición de las páginas HTML.

  * **[pagetop-bootsier](https://git.cillero.es/manuelcillero/pagetop/src/branch/main/extensions/pagetop-bootsier)**,
    tema basado en [Bootstrap](https://getbootstrap.com) para integrar su catálogo de estilos y
    componentes flexibles.

  * **[pagetop-catalog](https://git.cillero.es/manuelcillero/pagetop/src/branch/main/extensions/pagetop-catalog)**,
    genera la administración de los catálogos de una aplicación (listado, alta, edición,
    desactivación, borrado protegido, historial y exportación e importación en CSV) a partir de su
    definición.

  * **[pagetop-cron](https://git.cillero.es/manuelcillero/pagetop/src/branch/main/extensions/pagetop-cron)**,
    programa trabajos periódicos con expresiones cron o intervalos, y los ejecuta también bajo
    demanda.

  * **[pagetop-htmx](https://git.cillero.es/manuelcillero/pagetop/src/branch/main/extensions/pagetop-htmx)**,
    integra [HTMX](https://htmx.org) para enriquecer las páginas con interacciones dinámicas sin
    escribir JavaScript.

  * **[pagetop-mail](https://git.cillero.es/manuelcillero/pagetop/src/branch/main/extensions/pagetop-mail)**,
    envía correo electrónico por SMTP o *sendmail*, con plantillas traducidas, HTML y archivos
    adjuntos.

  * **[pagetop-seaorm](https://git.cillero.es/manuelcillero/pagetop/src/branch/main/extensions/pagetop-seaorm)**,
    integra [SeaORM](https://www.sea-ql.org/SeaORM) para acceder a bases de datos relacionales.

  * **[pagetop-user](https://git.cillero.es/manuelcillero/pagetop/src/branch/main/extensions/pagetop-user)**,
    gestiona usuarios, autenticación, roles y permisos, con su administración en el panel.

## Pruebas

Para simplificar el flujo de trabajo, el repositorio incluye varios **alias de Cargo** declarados en
`.cargo/config.toml`. Basta con ejecutarlos desde la raíz del proyecto:

| Comando                 | Descripción                                                     |
|-------------------------|-----------------------------------------------------------------|
| `cargo ts`              | Lanza **todos los tests** de `pagetop`                          |
| `cargo ta`              | Lanza **todos los tests** de `pagetop` con todas sus *features* |
| `cargo ts --test util`  | Lanza los tests de integración del archivo `tests/util.rs`      |
| `cargo ts --doc locale` | Lanza los *doctests* de `pagetop` cuyo *path* contiene `locale` |
| `cargo tw`              | Lanza **todos los tests** del *workspace*                       |
| `cargo td <crate>`      | Lanza los *doctests* de un *crate* concreto del *workspace*     |

> **Nota**
> * Todos los alias, excepto `cargo td`, aplican la *feature* `testing` para los *crates* que la
>   declaren; `cargo ta`, además, las opcionales de `pagetop`, como `tls`.
> * Cuando lanza **todos los tests** se incluyen las pruebas unitarias, de integración y *doctests*.
> * Los alias suprimen las trazas del registro de eventos. Para activarlas usa directamente
>   `cargo test`.

## Hoja de ruta hacia la versión 1.0

La versión **1.0.0** se liberará cuando se cumplan todos estos objetivos:

  * [ ] **Documentación en inglés.** Toda la documentación de PageTop pasa a inglés: comentarios y
    documentación del código (*rustdoc*), los README de todos los *crates*, CHANGELOG, CONTRIBUTING
    y guías de la web. Al traducir cada módulo se documenta también todo elemento público que no lo
    esté, hasta que `missing_docs` no dé ningún aviso en ningún *crate*. Los *commits* pasan a
    escribirse en inglés, porque de ellos se generan los CHANGELOG.

  * [ ] **Integración continua.** Formato, `clippy` sin avisos, pruebas de todo el *workspace* (con
    las *features* opcionales, como la cola de `pagetop-mail`), `cargo doc` sin avisos ni enlaces
    rotos y versión mínima de Rust (`rust-version`) comprobados en cada cambio.

  * [ ] **Cambios incompatibles resueltos.** Se fija una lista cerrada de los cambios de la API
    pública que romperían la compatibilidad y se aplican todos antes de la 1.0: dónde se declaran
    las acciones de las extensiones sin tapar las del preludio, los campos públicos que quedan
    (como los de `ConfigFormPage`) y `#[non_exhaustive]` en los *enums* y *structs* que puedan
    crecer. Lo que no esté en la lista se queda como está; lo que sólo añade API (como abrir a los
    autores de componentes recursos internos de `base`) puede llegar en versiones 1.x.

  * [ ] **Dependencias públicas declaradas.** Se documentan los *crates* de terceros que forman
    parte de la API pública porque se reexportan o aparecen en sus firmas (Axum, `tower-http`,
    `chrono`, `chrono-tz` y `serde` en PageTop; SeaORM en `pagetop-seaorm`): una versión nueva
    incompatible de cualquiera de ellos supondrá una nueva versión mayor del *crate* que la
    expone. Licencias y avisos de seguridad de todas las dependencias revisados con `cargo deny` y
    `cargo audit`.

  * [ ] **Bases de datos soportadas.** PostgreSQL y SQLite, con las migraciones y las pruebas de las
    extensiones comprobadas en ambas dentro de la integración continua. MySQL sigue disponible
    como *feature*, sin garantías.

  * [ ] **Seguridad.** Las escrituras pendientes de `pagetop-user` dentro de transacciones,
    `Cache-Control` adecuado en las páginas con sesión y un `SECURITY.md` con la forma de comunicar
    vulnerabilidades.

  * [ ] **Accesibilidad.** Los componentes del núcleo y los temas Basic y Bootsier cumplen las
    pautas WCAG 2.2 de nivel AA, comprobadas con una herramienta automática en las páginas de los
    ejemplos y del panel de administración, y con un lector de pantalla en formularios, listados y
    diálogos.

  * [ ] **Preparado para producción.** Comprobar la configuración sin arrancar el servidor,
    reinicio ordenado sin cortar las peticiones en curso, y una medición de referencia del
    renderizado y del envío de correo para detectar regresiones.

  * [ ] **Guías para la 1.0.** Guías de la web y ejemplos actualizados a la 1.0, incluida una guía
    de despliegue en producción y otra para desarrollar con PageTop usando Claude Code.

  * [ ] **Validación con una aplicación completa.** Al menos una aplicación construida con PageTop
    (Hemune o Zenso) funcionando sobre la API candidata, sin cambios pendientes que rompan la
    compatibilidad.

  * [ ] **Publicación.** Política de versiones escrita (versionado semántico, qué se considera
    ruptura, cuándo sube la versión mínima de Rust); decidido qué extensiones se publican como
    estables junto a la 1.0, cada una con su CHANGELOG; y un CHANGELOG de la 1.0 con una guía de
    migración desde la 0.5.

## Advertencia

**PageTop** es un proyecto personal para aprender [Rust](https://www.rust-lang.org/es) y conocer su
ecosistema. Su API está sujeta a cambios frecuentes. No se recomienda su uso en producción, al menos
hasta que se libere la versión **1.0.0** (ver la [hoja de ruta](#hoja-de-ruta-hacia-la-versión-10)).

## Licencia

El código está disponible bajo una doble licencia:

  * **Licencia MIT**
    ([LICENSE-MIT](LICENSE-MIT) o también https://opensource.org/licenses/MIT)

  * **Licencia Apache, Versión 2.0**
    ([LICENSE-APACHE](LICENSE-APACHE) o también https://www.apache.org/licenses/LICENSE-2.0)

Puedes elegir la licencia que prefieras. Este enfoque de doble licencia es el estándar de facto en
el ecosistema Rust.

## Contribuir

PageTop mantiene **un único repositorio oficial**:

  * **Repositorio oficial:** https://git.cillero.es/manuelcillero/pagetop
  * **Repositorio espejo:** https://github.com/manuelcillero/pagetop

El repositorio de GitHub actúa como espejo y punto de entrada para:

  * dar mayor visibilidad al proyecto,
  * facilitar la participación de la comunidad,
  * centralizar *issues* y *pull requests* externas.

Aunque GitHub permite abrir *pull requests*, **la integración del código se realiza únicamente en el
repositorio oficial**. El repositorio de GitHub se sincroniza posteriormente para reflejar el mismo
estado.

En todos los casos, se respeta la **autoría original** de las contribuciones integradas, tanto en el
historial como en la documentación asociada al cambio.

Para conocer el proceso completo de participación, revisión e integración de cambios, consulta el
archivo [`CONTRIBUTING.md`](CONTRIBUTING.md).

Cualquier contribución para añadir al proyecto se considerará automáticamente bajo la doble licencia
indicada arriba (MIT o Apache v2.0), sin términos o condiciones adicionales, tal y como permite la
licencia *Apache v2.0*.
