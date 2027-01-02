/*!
<div align="center">

<h1>PageTop Catalog</h1>

<p>Catálogos administrables para aplicaciones <strong>PageTop</strong>.</p>

[![Doc API](https://img.shields.io/docsrs/pagetop-catalog?label=Doc%20API&style=for-the-badge&logo=Docs.rs)](https://docs.rs/pagetop-catalog)
[![Crates.io](https://img.shields.io/crates/v/pagetop-catalog.svg?style=for-the-badge&logo=ipfs)](https://crates.io/crates/pagetop-catalog)
[![Descargas](https://img.shields.io/crates/d/pagetop-catalog.svg?label=Descargas&style=for-the-badge&logo=transmission)](https://crates.io/crates/pagetop-catalog)
[![Licencia](https://img.shields.io/badge/license-MIT%2FApache-blue.svg?label=Licencia&style=for-the-badge)](https://git.cillero.es/manuelcillero/pagetop/src/branch/main/extensions/pagetop-catalog#licencia)

<br>
</div>

## Sobre PageTop

[PageTop](https://docs.rs/pagetop) es un entorno de desarrollo que reivindica la esencia de la web
clásica para crear soluciones web SSR (*renderizadas en el servidor*) modulares, extensibles y
configurables, basadas en HTML, CSS y JavaScript.

## Descripción general

Casi toda aplicación tiene **catálogos**: listas que administran sus usuarios y que el resto de la
aplicación usa (tipos de cliente, motivos de devolución, almacenes, colores...). Cada uno necesita
lo mismo: un listado con búsqueda, filtro y orden, un formulario de alta y edición, poder retirar
un registro sin perder los datos que lo usan, no poder borrar uno que esté en uso, quién cambió
qué, y permisos para consultarlo y para gestionarlo.

Con esta extensión todo eso se escribe una sola vez. Cada catálogo tiene **su propia tabla**, con
sus tipos, restricciones y claves foráneas, y se declara con un [`Catalog`]: el nombre, la sección
del panel en la que aparece, el título y sus columnas propias ([`Field`]). La extensión genera el
resto:

- **Listado** paginado en el panel de administración, con búsqueda por código o nombre (`*` como
  comodín), filtro por estado (activos, inactivos o todos) y por los campos que se indiquen, y orden
  por código, por nombre, por los campos que se indiquen o puesto a mano; se actualiza con HTMX sin
  recargar la página.
- **Alta y edición** con un formulario generado a partir de las columnas, con su ayuda y su
  validación. El código no cambia una vez creado. Dos usuarios que editan a la vez no se pisan: la
  versión del registro (`row_version`) rechaza el cambio que llega en segundo lugar.
- **Desactivar y reactivar**: un registro inactivo no se ofrece para registros nuevos, pero sigue
  valiendo en los que ya lo usan: su formulario lo ofrece marcado como inactivo, con un aviso
  bajo el campo, y lo acepta sin cambiar; una vez cambiado, ya no se puede volver a elegir. Un
  registro sólo se reactiva con sus referencias activas, como uno nuevo.
- **Borrado protegido**: sólo se borra un registro que nadie usa, lo que garantizan las claves
  foráneas de la base de datos también frente a extensiones que el catálogo no conoce.
- **Salvaguardas** ([`DeclareDeactivationGuards`]): reglas de otras extensiones que impiden
  desactivar o borrar un registro mientras se usa.
- **Auditoría de los cambios** ([`pagetop_seaorm::db::audit`]): cada alta, modificación,
  desactivación, reactivación, borrado o importación se entrega a los auditores de la aplicación
  dentro de su misma transacción, con quién la hizo y qué columnas cambiaron (en un borrado, los
  valores que tenía). La entidad es la tabla del catálogo; la clave, el `id` del registro; y el
  código, el suyo (o su nombre, si no lo tiene). Si la aplicación declara también una fuente del
  historial, cada registro muestra el suyo en el panel.
- **Confirmación de los cambios** ([`Catalog::with_confirmation()`]), en los catálogos que la pidan:
  antes de guardar se exige algo más, como el motivo del cambio o la firma de quien lo hace, que
  llega a los auditores con los cambios. Lo que se pide lo decide la aplicación, y aparece en los
  propios formularios del catálogo y en la importación; desactivar, reactivar y borrar un registro
  pasan a hacerse desde una página que lo muestra.
- **Permisos**: uno para consultar el catálogo y otro para gestionarlo, declarados en el catálogo
  de permisos de PageTop (`<prefijo>:view_<catálogo>` y `<prefijo>:manage_<catálogo>`).
- **Traducciones** del nombre a los idiomas de la aplicación, si el catálogo las admite
  ([`Catalog::with_translations()`]). Cada registro guarda en qué idioma está su nombre, así que
  cambiar después el idioma predeterminado no pierde ninguna traducción.
- **Exportación e importación en CSV**: la importación muestra antes qué hará cada fila y se aplica
  entera o no se aplica.

Cada catálogo se ajusta a su caso: puede no dar un código a sus registros
([`Catalog::with_code(false)`](Catalog::with_code)), que se identifican entonces por su nombre o por
un conjunto de columnas únicas ([`Catalog::with_unique()`]), calificar el nombre con el de otro
registro donde no basta ([`Catalog::with_qualifier()`], como «ubicación - sede»), usar los permisos
de la aplicación en lugar de los suyos ([`Catalog::with_permissions()`]) o un mensaje propio para
las restricciones únicas de otras tablas ([`Catalog::with_constraint_message()`]). Si sus registros
se buscan por el nombre, puede prescindir del orden puesto a mano
([`Catalog::with_display_order(false)`](Catalog::with_display_order)). Las columnas propias pueden
ser texto, texto largo, sí o no, enteros, decimales, fechas, una o varias opciones fijas o
referencias a otro catálogo ([`FieldKind`]), y un texto puede ofrecer, mientras se escribe, los
valores que ya tiene su columna ([`Field::with_suggestions()`]).

El listado se puede ordenar también por las columnas propias que lo pidan ([`Field::with_sort()`]):
los textos de una línea, los números, las fechas y los campos de sí o no. Las opciones y las que
guardan el `id` de otro registro no lo admiten, porque se ordenarían por el valor guardado y no por
lo que se ve.

Un catálogo puede ser **jerárquico** ([`Catalog::with_parent()`]): cada registro puede depender de
otro del mismo catálogo, sin ciclos, opcionalmente del mismo ámbito
([`Catalog::with_parent_scope()`], como la misma sede); no se puede desactivar ni borrar un
registro mientras tenga otros activos por debajo, ni reactivar uno bajo otro inactivo. Y otra
extensión puede aportar un **grupo de columnas** que se piden y se comprueban juntas con un
componente propio ([`FieldGroup`], con [`Catalog::with_group()`]), como una dirección postal.

Y una columna puede guardar el `id` de un registro de **otra tabla que no es un catálogo**. Por
ejemplo, en un catálogo de sedes, `manager_id` guarda la cuenta de usuario de quien dirige cada
una. La extensión no conoce esa tabla: se declara como un número entero, y eso es lo que muestra.
Con [`Field::with_records()`] se le indica qué nombre y qué clave corresponden a cada número:

| Dónde aparece | Sin `with_records()` | Con `with_records()`  |
|---------------|----------------------|-----------------------|
| Listado       | 17                   | Ana Pérez             |
| Historial     | 17 -> 23             | Ana Pérez -> Luis Gil |
| CSV           | 17                   | ana.perez             |

El formulario sigue pidiendo el número, salvo que la columna vaya en un grupo cuyo componente
ofrezca los registros por su nombre.

## Uso

**Añade la dependencia** a tu `Cargo.toml`:

```toml
[dependencies]
pagetop-catalog = "..."
```

Crea la tabla en una migración con [`schema::catalog_table()`], que añade las columnas comunes, y
añade las propias:

```rust,no_run
use pagetop_catalog::schema::{CommonColumns, catalog_table};
use pagetop_seaorm::migration::*;

pub struct Migration;

#[pagetop::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                catalog_table(
                    Colors::Table,
                    CommonColumns {
                        translations: true,
                        ..Default::default()
                    },
                )
                .col(string_len_null(Colors::Hex, 7))
                .to_owned(),
            )
            .await
    }
}

#[derive(DeriveIden)]
enum Colors {
    Table,
    Hex,
}
```

Y declara el catálogo, con la sección del panel en la que aparece:

```rust,no_run
use pagetop::prelude::*;
use pagetop_catalog::{Catalog, CatalogBag, DeclareCatalogs, Field};

fn declare_sections(bag: &mut AdminSectionBag) {
    bag.add(AdminSection::new("shop", Lc::n("Shop")));
}

fn declare_catalogs(bag: &mut CatalogBag) {
    bag.add(
        Catalog::new("colors", "shop", Lc::n("Colors"))
            .with_permission_prefix("shop")
            .with_translations(true)
            .with_field(
                Field::text("hex", Lc::n("Hex code"))
                    .with_help(Lc::n("Optional. Six hexadecimal digits after #."))
                    .with_max_len(7)
                    .with_in_list(true),
            ),
    );
}

struct Shop;

#[async_trait]
impl Extension for Shop {
    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![&pagetop_catalog::Catalogs]
    }

    fn actions(&self) -> Vec<ActionBox> {
        actions![
            action::admin::DeclareAdminSections::new(declare_sections),
            DeclareCatalogs::new(declare_catalogs),
        ]
    }
}
```

El listado queda en `/admin/shop/colors`. Para leer los registros desde el resto de la aplicación,
cada extensión usa su propia entidad de SeaORM sobre la misma tabla.
*/

#![doc(
    html_favicon_url = "https://git.cillero.es/manuelcillero/pagetop/raw/branch/main/assets/favicon.ico"
)]

use pagetop::prelude::*;

use std::collections::HashMap;

include_locales!(LOCALES_CATALOG);

pub mod config;
pub mod csv;
pub mod import;
pub mod schema;

mod catalog;
pub use catalog::{Catalog, Field, FieldKind, FnQualify, FnValidate};

mod field_records;
pub use field_records::{FieldRecord, FieldRecords};

mod group;
pub use group::FieldGroup;

mod record;
pub use record::{FieldValue, Record, localized};

mod declare;
pub use declare::{
    CatalogBag, DeclareCatalogs, DeclareDeactivationGuards, FnDeclareCatalogs, FnDeclareGuards,
    Guard, GuardBag, GuardResult, catalog, catalogs,
};

mod handlers;
mod service;

// **< Panel y permisos >***************************************************************************

fn declare_pages(bag: &mut AdminPageBag) {
    for catalog in catalogs() {
        bag.add(
            AdminPage::new(
                catalog.path(),
                catalog.section(),
                catalog.title().clone(),
                catalog.view_permission(),
            )
            .with_description(catalog.description().clone())
            .with_weight(catalog.weight())
            .with_icon(catalog.icon().cloned()),
        );
    }
}

fn declare_permissions(registry: &mut PermissionRegistry) {
    // Los permisos propios de la aplicación (`with_permissions()`) los declara ella.
    for catalog in catalogs().iter().filter(|c| c.has_own_permissions()) {
        registry.register(catalog.view_permission());
        registry.register(catalog.manage_permission());
    }
}

// **< Extensión >**********************************************************************************

/// Implementa la extensión.
pub struct Catalogs;

#[async_trait]
impl Extension for Catalogs {
    fn name(&self) -> Lc {
        t!("extension-name")
    }

    fn description(&self) -> Lc {
        t!("extension-description")
    }

    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![&pagetop_seaorm::SeaORM, &pagetop_htmx::Htmx]
    }

    fn settings(&self) -> Option<&'static dyn LoadSettings> {
        Some(&config::SETTINGS)
    }

    fn actions(&self) -> Vec<ActionBox> {
        actions![
            action::auth::DeclarePermissions::new(declare_permissions),
            action::admin::DeclareAdminPages::new(declare_pages),
        ]
    }

    async fn initialize(&self) -> Result<(), BoxError> {
        let errors = &declare::REGISTRY.errors;
        if !errors.is_empty() {
            return Err(errors.join("; ").into());
        }
        // Tras cambiar el idioma predeterminado, los nombres pasan a él. Si no se puede (una base
        // de datos de sólo lectura), los registros siguen siendo válidos, y se intenta de nuevo en
        // el siguiente arranque.
        for catalog in catalogs() {
            match service::relocate_names(catalog).await {
                Ok(0) => {}
                Ok(count) => trace::info!(
                    "Moved {count} names of the catalog \"{}\" to the default language",
                    catalog.name()
                ),
                Err(err) => trace::warn!(
                    "Cannot move the names of the catalog \"{}\" to the default language: {err}",
                    catalog.name()
                ),
            }
        }
        Ok(())
    }

    fn configure_router(&self, routes: Routes) -> Routes {
        catalogs().iter().fold(routes, mount)
    }
}

// Monta las rutas de un catálogo, relativas a la raíz del panel. Todas exigen el permiso para
// consultarlo (el de su página); las que lo cambian comprueban además el permiso para gestionarlo.
fn mount(routes: Routes, catalog: &'static Catalog) -> Routes {
    use handlers::ListQuery;
    use service::RowAction;
    use web::{Form, Path, Query};

    type Fields = Form<HashMap<String, String>>;
    let p = catalog.path();
    // Desde el listado o, si el catálogo pide confirmar los cambios, desde su propia página.
    let row_action = |action: RowAction| {
        if catalog.confirmation().is_some() {
            web::get(move |r: HttpRequest, Path(id): Path<i32>| {
                handlers::confirm_get(catalog, r, action, id)
            })
            .post(
                move |r: HttpRequest, Path(id): Path<i32>, Form(f): Fields| {
                    handlers::confirm_post(catalog, r, action, id, f)
                },
            )
        } else {
            web::post(
                move |r: HttpRequest, Path(id): Path<i32>, Query(q): Query<ListQuery>| {
                    handlers::row_action_post(catalog, r, action, id, q)
                },
            )
        }
    };
    routes
        .admin_route(
            p,
            web::remember_query(web::get(
                move |r: HttpRequest, Query(q): Query<ListQuery>| handlers::list_get(catalog, r, q),
            )),
        )
        .admin_route(
            &util::join!(p, "/new"),
            web::get(move |r: HttpRequest| handlers::new_get(catalog, r))
                .post(move |r: HttpRequest, Form(f): Fields| handlers::new_post(catalog, r, f)),
        )
        .admin_route(
            &util::join!(p, "/{id}/edit"),
            web::get(move |r: HttpRequest, Path(id): Path<i32>| handlers::edit_get(catalog, r, id))
                .post(
                    move |r: HttpRequest, Path(id): Path<i32>, Form(f): Fields| {
                        handlers::edit_post(catalog, r, id, f)
                    },
                ),
        )
        .admin_route(
            &util::join!(p, "/{id}/deactivate"),
            row_action(RowAction::Deactivate),
        )
        .admin_route(
            &util::join!(p, "/{id}/reactivate"),
            row_action(RowAction::Reactivate),
        )
        .admin_route(
            &util::join!(p, "/{id}/delete"),
            row_action(RowAction::Delete),
        )
        .admin_route(
            &util::join!(p, "/export.csv"),
            web::get(move |r: HttpRequest, Query(q): Query<ListQuery>| {
                handlers::export_get(catalog, r, q)
            }),
        )
        .admin_route(
            &util::join!(p, "/import"),
            web::get(move |r: HttpRequest| handlers::import_get(catalog, r)).post(
                move |r: HttpRequest, m: web::Multipart| handlers::import_post(catalog, r, m),
            ),
        )
        .admin_route(
            &util::join!(p, "/import/confirm"),
            web::post(move |r: HttpRequest, m: web::Multipart| {
                handlers::import_confirm_post(catalog, r, m)
            }),
        )
        .admin_route(
            &util::join!(p, "/{id}/history"),
            web::get(move |r: HttpRequest, Path(id): Path<i32>| {
                handlers::history_get(catalog, r, id)
            }),
        )
}
