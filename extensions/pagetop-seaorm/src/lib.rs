/*!
<div align="center">

<h1>PageTop SeaORM</h1>

<p>Proporciona a <strong>PageTop</strong> acceso basado en <a href="https://www.sea-ql.org/SeaORM">SeaORM</a> a bases de datos relacionales.</p>

[![Doc API](https://img.shields.io/docsrs/pagetop-seaorm?label=Doc%20API&style=for-the-badge&logo=Docs.rs)](https://docs.rs/pagetop-seaorm)
[![Crates.io](https://img.shields.io/crates/v/pagetop-seaorm.svg?style=for-the-badge&logo=ipfs)](https://crates.io/crates/pagetop-seaorm)
[![Descargas](https://img.shields.io/crates/d/pagetop-seaorm.svg?label=Descargas&style=for-the-badge&logo=transmission)](https://crates.io/crates/pagetop-seaorm)
[![Licencia](https://img.shields.io/badge/license-MIT%2FApache-blue.svg?label=Licencia&style=for-the-badge)](https://git.cillero.es/manuelcillero/pagetop/src/branch/main/extensions/pagetop-seaorm#licencia)

</div>

## Sobre PageTop

[PageTop](https://docs.rs/pagetop) es un entorno de desarrollo que reivindica la esencia de la web
clásica para crear soluciones web SSR (*renderizadas en el servidor*) modulares, extensibles y
configurables, basadas en HTML, CSS y JavaScript.

## Guía rápida

**Añade la dependencia** a tu `Cargo.toml`:

- Si estás desarrollando una **aplicación**, activa el motor de base de datos que necesites:

  ```toml
  [features]
  default  = ["postgres"]
  mysql    = ["pagetop-seaorm/mysql"]
  postgres = ["pagetop-seaorm/postgres"]
  sqlite   = ["pagetop-seaorm/sqlite"]

  [dependencies]
  pagetop-seaorm = { version = "..." }
  ```

  Las *features* disponibles son `mysql`, `postgres` y `sqlite`. Gracias a la unificación de
  *features* de Cargo, activar el motor aquí lo propaga a todos los *crates* del árbol de
  dependencias que usen esta extensión; no es necesario que cada uno lo reexporte.

- Si estás escribiendo una **extensión**, declara la dependencia sin *features*:

  ```toml
  [dependencies]
  pagetop-seaorm = { version = "..." }
  ```

  La selección del motor es responsabilidad de la aplicación que use la extensión, no de la
  extensión misma.

**Configura la conexión** en el archivo de configuración de la aplicación:

```toml
[database]
db_type = "sqlite"
db_name = "my_app.db"
max_pool_size = 5
```

Para MySQL o PostgreSQL añade también `db_user`, `db_pass` y `db_host`. El campo `db_port` es
opcional; si se omite se usa el puerto predeterminado del motor. Con `migration_user` y
`migration_pass`, las migraciones se aplican con otro usuario, dueño de las tablas, y la aplicación
puede conectarse con uno que sólo tenga acceso a los datos; si se omiten, se usan `db_user` y
`db_pass`.

**Declara la extensión** en tu aplicación o en la extensión que la requiera:

```rust,ignore
use pagetop::prelude::*;
use pagetop_seaorm::install_migrations;

mod migration;

struct MyApp;

#[async_trait]
impl Extension for MyApp {
    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![
            &pagetop_seaorm::SeaORM,
        ]
    }

    async fn initialize(&self) -> Result<(), BoxError> {
        install_migrations!(m20240101_000001_create_users)?;
        Ok(())
    }
}

#[pagetop::main]
async fn main() -> std::io::Result<()> {
    Application::prepare(&MyApp).await.run().await
}
```

**Escribe las migraciones** usando la API de [`migration`]:

```rust,no_run
// src/migration/m20240101_000001_create_users.rs
use pagetop_seaorm::migration::*;

pub struct Migration;

#[pagetop::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                table_auto(Users::Table)
                    .col(pk_auto(Users::Id))
                    .col(string_uniq(Users::Email))
                    .col(string(Users::Name))
                    .to_owned(),
            )
            .await
    }
}

#[derive(DeriveIden)]
enum Users {
    Table,
    Id,
    Email,
    Name,
}
```

**Define las entidades** en un módulo `entity/` usando las macros de derivación de [`db`]:

```rust,no_run
// src/entity/user.rs
use pagetop_seaorm::db::*;

#[derive(Clone, Debug, DeriveEntityModel, PartialEq)]
#[sea_orm(table_name = "users")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    pub email: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, DeriveRelation, EnumIter)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}
```

**Opera con la base de datos** pasando la conexión [`dbconn()`](db::dbconn) a cada consulta:

```rust,ignore
use pagetop_seaorm::db::*;

// Asumiendo que existe un módulo `user` con la entidad definida arriba.
async fn example() -> Result<(), DbErr> {
    // Listar todos los registros:
    let users = user::Entity::find().all(dbconn()).await?;

    // Buscar por clave primaria:
    let found = user::Entity::find_by_id(1).one(dbconn()).await?;

    // Insertar un registro:
    let new_user = user::ActiveModel {
        email: Set("alice@example.com".to_owned()),
        name: Set("Alice".to_owned()),
        ..Default::default()
    };
    user::Entity::insert(new_user).exec(dbconn()).await?;
    Ok(())
}
```

**Escribe en una transacción** abierta con [`transaction_write()`](db::transaction_write) o
[`begin_write()`](db::begin_write) cuando varias escrituras deben aplicarse todas o ninguna, o
cuando lo que escribes depende de lo que lees; las que sólo leen se abren con
[`begin_read()`](db::begin_read). Así el mismo código funciona igual en los tres motores, también
en SQLite, que bloquea toda la base de datos al escribir: la transacción espera su turno en lugar
de fallar (ver «Transacciones que escriben» en [`db`]).

**Audita los cambios** con el módulo [`db::audit`]: las extensiones que escriben datos (como los
registros de `pagetop-catalog`, los ajustes de `pagetop-admin`, o las cuentas y los roles de
`pagetop-user`) entregan cada cambio, dentro de su transacción, a los auditores que declara la
aplicación, que deciden dónde guardar quién cambió qué, cuándo y de qué valor a cuál. Si un auditor
falla, el cambio se deshace; sin auditores, no se entrega nada. La aplicación puede además exigir
que algunos cambios, como los de un catálogo, se confirmen antes de guardarlos, con su motivo o con
la firma de quien los hace ([`db::audit::Confirmation`]), y los auditores reciben con ellos lo que
se confirmó. El módulo llega con `use pagetop_seaorm::db::*;` y se usa con su prefijo
(`audit::Change`, `audit::deliver()`).
*/

#![doc(
    html_favicon_url = "https://git.cillero.es/manuelcillero/pagetop/raw/branch/main/assets/favicon.ico"
)]

use pagetop::prelude::*;

include_locales!(LOCALES_SEAORM);

use sea_orm::{ConnectOptions, Database, DatabaseConnection, DbErr};
use url::Url;

use std::sync::OnceLock;
use std::time::Duration;

pub mod config;

pub mod db;

pub mod migration;

static DBCONN: OnceLock<DatabaseConnection> = OnceLock::new();

// Conexión para aplicar las migraciones, sólo si se configura un usuario propio para ellas.
static MIGRATION_CONN: OnceLock<DatabaseConnection> = OnceLock::new();

/// Errores que detienen el arranque de la aplicación.
///
/// Se producen al conectar con la base de datos o al aplicar las migraciones.
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    /// No se ha configurado el motor de base de datos (`database.db_type`).
    #[error("database.db_type is not configured: use \"mysql\", \"postgres\" or \"sqlite\"")]
    TypeNotConfigured,
    /// No se puede construir la URL de conexión con los ajustes de la sección `[database]`.
    #[error("invalid database URL: check db_host and db_name in config")]
    InvalidUrl,
    /// No se puede conectar con la base de datos.
    #[error("cannot connect to database \"{name}\"")]
    Connection {
        /// Nombre de la base de datos (`database.db_name`).
        name: String,
        /// Error devuelto al conectar.
        #[source]
        source: DbErr,
    },
    /// Una migración, o su reversión, ha fallado, o no se ha podido crear la tabla de migraciones.
    #[error("migration failed")]
    Migration(#[source] DbErr),
    /// Un ajuste numérico de la sección `[database]` está fuera del rango admitido.
    #[error("{key} is {value}, not between 0 and {max}")]
    OutOfRange {
        /// Clave del ajuste, p. ej. `"database.lock_timeout_secs"`.
        key: &'static str,
        /// Valor indicado.
        value: u32,
        /// Valor máximo admitido.
        max: u32,
    },
}

/// Implementa la extensión.
pub struct SeaORM;

#[async_trait]
impl Extension for SeaORM {
    fn name(&self) -> Lc {
        t!("extension_name")
    }

    fn description(&self) -> Lc {
        t!("extension_description")
    }

    fn settings(&self) -> Option<&'static dyn LoadSettings> {
        Some(&config::SETTINGS)
    }

    async fn initialize(&self) -> Result<(), BoxError> {
        // Preparar la aplicación varias veces en el mismo proceso (las pruebas lo hacen) reutiliza
        // la conexión ya abierta.
        let settings = &*config::SETTINGS;
        if DBCONN.get().is_none() {
            let pool_size = pool_size(settings);
            trace::info!(
                "Connecting to database \"{}\" using a pool of {} connections",
                settings.db_name,
                pool_size
            );
            let mut options =
                ConnectOptions::new(db_uri(&settings.db_user, settings.db_pass.expose())?);
            options.max_connections(pool_size);
            wait_limits(&mut options, settings)?;
            keep_memory_database(&mut options, settings);
            // Si otra preparación simultánea se adelanta, se queda la suya y se descarta ésta.
            let _ = DBCONN.set(connect(options).await?);
            db::create_write_lock_table(db::dbconn())
                .await
                .map_err(DbError::Migration)?;
        }
        if settings.has_migration_user() && MIGRATION_CONN.get().is_none() {
            let user = settings
                .migration_user
                .as_deref()
                .and_then(util::non_blank)
                .unwrap_or_default();
            trace::info!(
                "Applying migrations to database \"{}\" as user \"{user}\"",
                settings.db_name
            );
            let pass = settings
                .migration_pass
                .as_ref()
                .map_or("", util::SecretStr::expose);
            // Una sola conexión, que se cierra sola cuando las migraciones terminan: la aplicación
            // no conserva abierta una conexión con los permisos del dueño de las tablas.
            let mut options = ConnectOptions::new(db_uri(user, pass)?);
            options
                .max_connections(1)
                .min_connections(0)
                .idle_timeout(Duration::from_secs(30));
            let _ = MIGRATION_CONN.set(connect(options).await?);
        }
        Ok(())
    }
}

// Tope de los límites de espera, en segundos (un día): muy por debajo de lo que admiten los motores
// (`lock_timeout` de PostgreSQL y `busy_timeout` de SQLite son milisegundos en un `i32`, unos 24
// días; sqlx provoca un `panic!` al conectar con un `busy_timeout` mayor).
const MAX_WAIT_SECS: u32 = 86_400;

// Límites de espera de las conexiones del pool de la aplicación, que se fijan al abrir cada una,
// sin consultas adicionales. La conexión del usuario de migración no los aplica; sin él, las
// migraciones usan este pool y también los aplican.
#[cfg_attr(
    not(any(feature = "postgres", feature = "sqlite")),
    allow(unused_variables)
)]
fn wait_limits(
    options: &mut ConnectOptions,
    settings: &config::DatabaseSettings,
) -> Result<(), DbError> {
    let lock = settings.lock_timeout_secs;
    let idle = settings.idle_txn_timeout_secs;
    for (key, value) in [
        ("database.lock_timeout_secs", lock),
        ("database.idle_txn_timeout_secs", idle),
    ] {
        if let Some(value) = value.filter(|v| *v > MAX_WAIT_SECS) {
            return Err(DbError::OutOfRange {
                key,
                value,
                max: MAX_WAIT_SECS,
            });
        }
    }
    match settings.db_type {
        #[cfg(feature = "postgres")]
        config::DbType::Postgres if lock.is_some() || idle.is_some() => {
            // `0` es sin límite en los dos parámetros, como en los ajustes.
            let mut params = Vec::new();
            if let Some(secs) = lock {
                params.push(("lock_timeout", util::join!(secs.to_string(), "s")));
            }
            if let Some(secs) = idle {
                params.push((
                    "idle_in_transaction_session_timeout",
                    util::join!(secs.to_string(), "s"),
                ));
            }
            options.map_sqlx_postgres_opts(move |opts| opts.options(params.clone()));
        }
        #[cfg(feature = "sqlite")]
        config::DbType::Sqlite => {
            if let Some(secs) = lock {
                // En SQLite `0` es no esperar; sin límite es el máximo que admite (unos 24 días).
                let wait = match secs {
                    0 => Duration::from_millis(i32::MAX as u64),
                    secs => Duration::from_secs(secs.into()),
                };
                options.map_sqlx_sqlite_opts(move |opts| opts.busy_timeout(wait));
            }
        }
        config::DbType::Mysql if lock.is_some() || idle.is_some() => {
            trace::warn!(
                "lock_timeout_secs and idle_txn_timeout_secs are not applied with \
                 MySQL; use innodb_lock_wait_timeout and wait_timeout of the server"
            );
        }
        _ => {}
    }
    Ok(())
}

// Conexiones del pool: las de `max_pool_size` o, si se omite, 5. Con SQLite en memoria, siempre
// una, porque cada conexión tendría su propia base de datos.
fn pool_size(settings: &config::DatabaseSettings) -> u32 {
    if !sqlite_in_memory(settings) {
        return settings.max_pool_size.unwrap_or(5);
    }
    match settings.max_pool_size {
        Some(1) => {}
        None => trace::warn!(
            "database.max_pool_size is not set, so it is 1: with an in-memory SQLite database, \
             each connection would have its own database"
        ),
        Some(size) => trace::warn!(
            "database.max_pool_size = {size} is forced to 1: with an in-memory SQLite database, \
             each connection would have its own database"
        ),
    }
    1
}

// Una base de datos SQLite en memoria vive en su conexión: si el pool la cerrara (por defecto, tras
// diez minutos sin usarla o treinta desde que se abrió), la siguiente empezaría vacía. SeaORM 1.1
// sólo admite límites con duración, así que se fijan tan largos que nunca se alcanzan (sqlx suma el
// menor al instante actual, y con `Duration::MAX` provocaría un `panic!`).
fn keep_memory_database(options: &mut ConnectOptions, settings: &config::DatabaseSettings) {
    const NEVER: Duration = Duration::from_secs(u32::MAX as u64);
    if sqlite_in_memory(settings) {
        options.idle_timeout(NEVER).max_lifetime(NEVER);
    }
}

// Si la base de datos es SQLite en memoria: `db_name` lleva el parámetro `mode=memory`. sqlx
// reconoce también `:memory:`, pero con él no se llega a conectar: SeaORM no admite
// `sqlite://:memory:`.
fn sqlite_in_memory(settings: &config::DatabaseSettings) -> bool {
    matches!(settings.db_type, config::DbType::Sqlite)
        && settings
            .db_name
            .split_once('?')
            .is_some_and(|(_, query)| query.split('&').any(|param| param == "mode=memory"))
}

// Conexión con la que se aplican las migraciones: la del usuario de migración si se configura, si
// no, la de la aplicación.
pub(crate) fn migration_conn() -> &'static DatabaseConnection {
    MIGRATION_CONN.get().unwrap_or_else(|| db::dbconn())
}

// URL de conexión con los ajustes de la sección `[database]` y el usuario indicado.
fn db_uri(user: &str, pass: &str) -> Result<String, DbError> {
    let settings = &*config::SETTINGS;
    Ok(match settings.db_type {
        config::DbType::Unset => return Err(DbError::TypeNotConfigured),
        config::DbType::Mysql | config::DbType::Postgres => {
            let scheme = if matches!(settings.db_type, config::DbType::Mysql) {
                "mysql"
            } else {
                "postgres"
            };
            let mut uri = Url::parse(&format!(
                "{}://{}/{}",
                scheme, settings.db_host, settings.db_name
            ))
            .map_err(|_| DbError::InvalidUrl)?;
            // Sin servidor en la URL (p. ej. con `db_host` vacío) no se pueden fijar el usuario,
            // la contraseña ni el puerto.
            uri.set_username(user).map_err(|()| DbError::InvalidUrl)?;
            // https://github.com/launchbadge/sqlx/issues/1624
            uri.set_password(Some(pass))
                .map_err(|()| DbError::InvalidUrl)?;
            if let Some(port) = settings.db_port {
                uri.set_port(Some(port)).map_err(|()| DbError::InvalidUrl)?;
            }
            uri.to_string()
        }
        config::DbType::Sqlite => format!("sqlite://{}", settings.db_name),
    })
}

async fn connect(options: ConnectOptions) -> Result<DatabaseConnection, DbError> {
    let settings = &*config::SETTINGS;
    Database::connect(options)
        .await
        .map_err(|source| DbError::Connection {
            name: settings.db_name.clone(),
            source,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sea_orm::{ConnectionTrait, Statement};

    fn sqlite(limits: &str) -> config::DatabaseSettings {
        pagetop::config::load_from_str(&format!("[database]\ndb_type = \"sqlite\"\n{limits}"))
            .unwrap()
    }

    // The `busy_timeout` of a connection opened with the limits, in milliseconds.
    async fn busy_timeout(limits: &str) -> i64 {
        let mut options = ConnectOptions::new("sqlite::memory:");
        wait_limits(&mut options, &sqlite(limits)).unwrap();
        let db = Database::connect(options).await.unwrap();
        db.query_one(Statement::from_string(
            db.get_database_backend(),
            "PRAGMA busy_timeout",
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get_by_index::<i64>(0)
        .unwrap()
    }

    #[pagetop::test]
    async fn sqlite_waits_as_configured_and_zero_is_no_limit() {
        // Without a value, the one of sqlx; `0` is no limit, not "do not wait" as in SQLite.
        assert_eq!(busy_timeout("").await, 5_000);
        assert_eq!(busy_timeout("lock_timeout_secs = 1").await, 1_000);
        assert_eq!(
            busy_timeout("lock_timeout_secs = 0").await,
            i64::from(i32::MAX)
        );
    }

    #[pagetop::test]
    async fn limits_out_of_range_stop_the_startup() {
        let mut options = ConnectOptions::new("sqlite::memory:");
        assert!(wait_limits(&mut options, &sqlite("lock_timeout_secs = 86400")).is_ok());
        for limits in [
            "lock_timeout_secs = 86401",
            "idle_txn_timeout_secs = 4000000",
        ] {
            let err = wait_limits(&mut options, &sqlite(limits)).unwrap_err();
            assert!(
                matches!(err, DbError::OutOfRange { max: 86_400, .. }),
                "{err}"
            );
            assert!(err.to_string().starts_with("database."), "{err}");
        }
    }

    fn database_settings(db_type: &str, db_name: &str, pool: &str) -> config::DatabaseSettings {
        pagetop::config::load_from_str(&format!(
            "[database]\ndb_type = \"{db_type}\"\ndb_name = \"{db_name}\"\n{pool}"
        ))
        .unwrap()
    }

    // Each connection to an in-memory database has its own, so the pool has a single one whatever
    // the settings say; any other database keeps the configured size or the default.
    #[pagetop::test]
    async fn in_memory_sqlite_uses_one_connection() {
        for (db_type, db_name, pool, size) in [
            ("sqlite", "app?mode=memory", "", 1),
            ("sqlite", "app?mode=memory", "max_pool_size = 1", 1),
            ("sqlite", "app?mode=memory", "max_pool_size = 4", 1),
            ("sqlite", "app.db?mode=rwc", "", 5),
            ("sqlite", "app.db?mode=rwc", "max_pool_size = 4", 4),
            ("postgres", "app?mode=memory", "max_pool_size = 4", 4),
        ] {
            let settings = database_settings(db_type, db_name, pool);
            assert_eq!(pool_size(&settings), size, "{db_type} {db_name} {pool}");
        }
    }

    // An in-memory database is lost if the pool closes its connection, so only then are the idle
    // timeout and the maximum lifetime set out of reach.
    #[pagetop::test]
    async fn in_memory_sqlite_keeps_its_connection() {
        for (db_type, db_name, kept) in [
            ("sqlite", "app-tests?mode=memory", true),
            ("sqlite", "app?cache=shared&mode=memory", true),
            ("sqlite", "app.db", false),
            ("sqlite", "app.db?mode=rwc", false),
            ("sqlite", "memory.db", false),
            ("postgres", "app?mode=memory", false),
        ] {
            let settings = database_settings(db_type, db_name, "");
            let mut options = ConnectOptions::new("sqlite::memory:");
            keep_memory_database(&mut options, &settings);
            assert_eq!(options.get_idle_timeout().is_some(), kept, "{db_name}");
            assert_eq!(options.get_max_lifetime().is_some(), kept, "{db_name}");
        }
    }
}
