//! Definición de entidades y acceso a la base de datos.
//!
//! Agrupa los traits, macros y tipos del sistema de entidades de SeaORM, junto con las funciones
//! [`dbconn`], [`execute`], [`fetch_all`], [`fetch_one`] y [`paginate`], en una sola importación:
//!
//! ```rust,no_run
//! use pagetop_seaorm::db::*;
//! ```
//!
//! El sistema de entidades (`Entity::find()`, `Entity::insert()`, transacciones) es el camino
//! recomendado para la mayoría de operaciones. Las funciones [`execute`], [`fetch_all`] y
//! [`fetch_one`] ofrecen vías alternativas para cuando ese sistema no es suficiente, como consultas
//! sin entidad concreta, SQL específico para el motor de base de datos utilizado o sentencias
//! puntuales.
//!
//! [`fetch_all`] y [`fetch_one`] envían los valores de la sentencia aparte del SQL, como
//! parámetros, igual que el sistema de entidades, así que admiten datos del usuario. [`execute`]
//! envía el texto tal cual; para SQL escrito a mano con parámetros, se puede construir un
//! [`sea_orm::Statement`] con [`sea_orm::Statement::from_sql_and_values`].
//!
//! # Tipos esenciales
//!
//! Destacan los siguientes elementos de uso más frecuente:
//!
//! - **Acceso**: [`DatabaseConnection`], [`dbconn`] (para obtener el pool de conexiones).
//! - **Consultas**: [`EntityTrait`], [`QueryFilter`], [`QueryOrder`], [`QuerySelect`].
//! - **Búsquedas**: [`contains_pattern`] y [`starts_pattern`] (patrones `LIKE` que buscan el texto
//!   tal cual, también sus `%` y `_`).
//! - **Transacciones**: [`TransactionTrait`], [`DatabaseTransaction`], [`flatten_txn_err`]
//!   (para convertir [`TransactionError<E>`] a `E`), [`begin_write`] y [`transaction_write`]
//!   (para abrir las que escriben; ver [Transacciones que escriben](#transacciones-que-escriben))
//!   y [`begin_read`] (para las que sólo leen).
//! - **Modelos activos**: [`ActiveModelTrait`], [`ActiveValue`] ([`ActiveValue::Set`],
//!   [`ActiveValue::Unchanged`], [`ActiveValue::NotSet`]), [`IntoActiveModel`] (para modificar un
//!   modelo leído: `model.into_active_model()`).
//! - **Macros de derivación**: [`DeriveEntityModel`], [`DeriveColumn`], [`DerivePrimaryKey`],
//!   [`DeriveRelation`], [`EnumIter`].
//! - **Errores**: [`DbErr`], [`TransactionError`], [`DbErrExt`] (para reconocer la violación de
//!   una restricción única o de clave ajena) y [`SqlErr`] (el detalle, con [`DbErr::sql_err()`]).
//! - **Fechas**: [`DateTime`] es el de PageTop ([`pagetop::datetime::DateTime`]), no el alias de
//!   `NaiveDateTime` que exporta SeaORM con ese nombre, para que `db::*` y el preludio de PageTop
//!   puedan importarse juntos. Para las columnas de fecha y hora de una entidad se usa
//!   [`DateTimeUtc`] o [`DateTimeWithTimeZone`] (con zona horaria) o
//!   [`pagetop::datetime::NaiveDateTime`] (sin ella).
//! - **Resultados**: [`QueryResult`] (filas sin tipar), [`ExecResult`] (INSERT/UPDATE/DELETE),
//!   [`Paginated`] (página de resultados).
//! - **Auditoría**: el módulo [`audit`], que llega con `db::*` y se usa con su prefijo
//!   (`audit::deliver()`, `audit::Change`).
//!
//! # Definir una entidad
//!
//! ```rust,no_run
//! use pagetop_seaorm::db::*;
//!
//! #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
//! #[sea_orm(table_name = "users")]
//! // El struct debe llamarse `Model`: es un requisito de `DeriveEntityModel`.
//! pub struct Model {
//!     #[sea_orm(primary_key)]
//!     pub id: i32,
//!     pub email: String,
//!     pub name: String,
//! }
//!
//! #[derive(Clone, Copy, Debug, DeriveRelation, EnumIter)]
//! pub enum Relation {}
//!
//! // `DeriveEntityModel` genera también `ActiveModel`, `Entity`, `Column` y `PrimaryKey`.
//! impl ActiveModelBehavior for ActiveModel {}
//! ```
//!
//! # Operaciones CRUD
//!
//! ```rust,ignore
//! use pagetop_seaorm::db::*;
//!
//! // El código asume que existe un módulo `user` con una entidad SeaORM definida.
//!
//! async fn example() -> Result<(), DbErr> {
//!     // Buscar todos los registros.
//!     let users = user::Entity::find().all(dbconn()).await?;
//!
//!     // Buscar con filtro.
//!     let alices = user::Entity::find()
//!         .filter(user::Column::Name.eq("Alice"))
//!         .all(dbconn())
//!         .await?;
//!
//!     // Buscar por clave primaria.
//!     let found = user::Entity::find_by_id(1).one(dbconn()).await?;
//!
//!     // Insertar.
//!     let model = user::ActiveModel {
//!         name: ActiveValue::Set("Alice".into()),
//!         ..Default::default()
//!     };
//!     user::Entity::insert(model).exec(dbconn()).await?;
//!
//!     // Actualizar: campos con `ActiveValue::Set`, clave primaria con `ActiveValue::Unchanged`.
//!     let patch = user::ActiveModel {
//!         id: ActiveValue::Unchanged(1),
//!         name: ActiveValue::Set("Bob".into()),
//!         ..Default::default()
//!     };
//!     patch.update(dbconn()).await?;
//!
//!     // Eliminar por clave primaria.
//!     user::Entity::delete_by_id(1).exec(dbconn()).await?;
//!
//!     // Transacción que escribe; el cierre devuelve el futuro con `Box::pin`.
//!     transaction_write::<_, _, DbErr>(|txn| Box::pin(async move {
//!         user::Entity::insert(
//!             user::ActiveModel { name: ActiveValue::Set("Carol".into()), ..Default::default() }
//!         ).exec(txn).await?;
//!         user::Entity::delete_by_id(2).exec(txn).await?;
//!         Ok(())
//!     })).await.map_err(flatten_txn_err)?;
//!     Ok(())
//! }
//! ```
//!
//! Para migraciones y definición de esquemas usa [`migration`](crate::migration).
//!
//! # Transacciones que escriben
//!
//! Toda transacción que escribe se abre con [`begin_write()`] o [`transaction_write()`], y las que
//! sólo leen, con [`begin_read()`]. Así el mismo código se comporta igual en los tres motores:
//!
//! - En PostgreSQL y MySQL son lo mismo que `dbconn().begin()` y `dbconn().transaction()`: la
//!   transacción y los bloqueos de fila ([`QuerySelect::lock_exclusive()`]) protegen lo leído.
//! - SQLite no bloquea filas, sino toda la base de datos al escribir. Nunca escribe sobre lo que
//!   otra transacción ha cambiado entretanto, pero una transacción que ya ha leído no espera a otra
//!   que escriba a la vez: falla al escribir con `SQLITE_BUSY` («database is locked»). Abierta con
//!   estas funciones, toma la escritura al empezar y espera su turno, como cualquier escritura,
//!   hasta agotar `lock_timeout_secs`.
//!
//! Lo que se gana con SQLite no es integridad, que el motor ya garantiza, sino que las operaciones
//! simultáneas no fallen: con cuatro conexiones que leen un valor y lo escriben a la vez, fallaba
//! hasta un 15 % de esas transacciones con el diario por defecto, y casi todas con WAL; abiertas
//! así, ninguna por esa causa.
//!
//! El coste, sólo con SQLite, es una sentencia más al abrir cada transacción que escribe, que no
//! cambia ninguna fila: en una base de datos en un archivo queda por debajo del ruido de la medida
//! frente a la confirmación, que espera a que los datos lleguen al disco, y en una en memoria es
//! alrededor de un 15 % más por transacción. Tomar antes la escritura no hace esperar a las
//! lecturas de las demás conexiones, y las escrituras ya iban de una en una. Con PostgreSQL y MySQL
//! no cuesta nada.
//!
//! # Paginación
//!
//! [`paginate`] ejecuta una consulta paginada sobre una entidad y devuelve un [`Paginated`] con los
//! elementos de la página junto con su metadata (`total`, `page`, `per_page`, `total_pages`). Es el
//! camino habitual para listados administrables (usuarios, roles...).
//!
//! Cuando cada elemento necesita enriquecerse con datos de otra tabla que no vienen incluidos en
//! la propia consulta paginada (una colección asociada, un conteo relacionado...),
//! [`Paginated::map_items`] aplica esa transformación de forma asíncrona y falible sin perder la
//! metadata de paginación ya calculada.
//!
//! # Acceso completo a SeaORM
//!
//! Este módulo re-exporta el crate `sea_orm` íntegro, que llega con `db::*`. Lo que no esté
//! expuesto directamente en `db::*` se usa con el prefijo `sea_orm::`:
//!
//! ```rust,no_run
//! use pagetop_seaorm::db::*;
//!
//! // Tipos o utilidades no incluidos en db::*:
//! let stmt = sea_orm::Statement::from_string(DbBackend::Sqlite, "SELECT 1");
//! ```
//!
//! # Construcción de consultas en tiempo de ejecución
//!
//! El módulo [`query`] re-exporta `sea_query` para construir las sentencias SQL que se pasan a
//! [`fetch_all`] y [`fetch_one`]. Es el compañero natural de esas funciones dentro del módulo `db`,
//! y también llega con `db::*`: sus tipos se escriben con el prefijo `query::`.
//!
//! ```rust,no_run
//! use pagetop_seaorm::db::*;
//!
//! async fn example() -> Result<(), DbErr> {
//!     let stmt = query::Query::select()
//!         .column(query::Asterisk)
//!         .from("users")
//!         .to_owned();
//!     let rows = fetch_all(&stmt).await?;
//!     Ok(())
//! }
//! ```

pub mod audit;

pub use sea_orm::prelude::*;

// Sustituye al `DateTime` del prelude de SeaORM (alias de `NaiveDateTime`): al ser el mismo
// elemento que el del preludio de PageTop, el nombre no es ambiguo al importar ambos con `*`.
#[doc(no_inline)]
pub use pagetop::datetime::DateTime;

// Sustituye al `ChronoDateTime` del prelude de SeaORM (reexportación de `NaiveDateTime`) por un
// alias del mismo tipo, sólo por la documentación: rustdoc copia del preludio los elementos cuyo
// tipo sigue reexportado aquí, sin mirar el nombre, así que con `NaiveDateTime` reexportado
// listaría también el `DateTime` de SeaORM, aunque en el código lo tape el de PageTop.
/// Fecha y hora sin zona horaria.
///
/// Alias de [`NaiveDateTime`](pagetop::datetime::NaiveDateTime), con el nombre que le da SeaORM.
pub type ChronoDateTime = pagetop::datetime::NaiveDateTime;

// Re-exporta el crate `sea_orm` íntegro como puerta de acceso a su API completa.
//
// Útil para tipos o utilidades que no están expuestos directamente en `db::*`; la inmensa mayoría
// de operaciones no necesitan este módulo, `db::*` cubre los casos habituales.
//
// Por otro lado, este re-export es funcionalmente necesario para que los derive de `sea-orm-macros`
// (`DeriveEntityModel`, `DeriveRelation`...) compilen sin declarar `sea-orm` como dependencia
// directa en el `Cargo.toml` de la extensión o aplicación. Los derive generan rutas `sea_orm::...`
// (vía `quote!`, sin `Span::mixed_site()`), que resuelven contra cualquier item `sea_orm` visible
// en el módulo que invoca la macro. Basta con declarar `use pagetop_seaorm::db::*;` en cada entidad
// para compilar sin errores.
#[doc(hidden)]
pub use sea_orm;

pub use sea_orm::{
    ActiveValue, Condition, DatabaseTransaction, DbBackend, ExecResult, IntoActiveModel, NotSet,
    Order, QueryOrder, QuerySelect, Set, TransactionError, TransactionTrait, Unchanged,
};

/// Re-exporta `sea_query` para construir sentencias SQL en tiempo de ejecución.
///
/// Proporciona los constructores de consultas (`Query`, `Expr`, `Alias`, ...) que se pasan a
/// [`fetch_all`] y [`fetch_one`]. Aunque [`migration`](crate::migration) expone las mismas
/// herramientas en el contexto de la definición de esquemas, `query` las sitúa donde corresponde
/// cuando se trata del acceso a la base de datos en tiempo de ejecución.
#[doc(inline)]
pub use sea_orm::sea_query as query;

/// Devuelve una referencia estática al pool de conexiones.
///
/// El pool se inicializa una sola vez al arrancar la aplicación; las llamadas posteriores devuelven
/// la misma referencia sin coste apreciable. Se puede invocar tantas veces como sea necesario sin
/// penalización.
///
/// ```rust,no_run
/// use pagetop_seaorm::db::*;
///
/// let _conn: &DatabaseConnection = dbconn();
/// ```
#[inline]
pub fn dbconn() -> &'static DatabaseConnection {
    super::DBCONN
        // La inicialización requiere async (`Database::connect().await`). OnceLock asigna el valor
        // con `.set()` en `Extension::initialize()` (contra LazyLock que sólo admite uso síncrono).
        .get()
        // Este texto no se multiplica al hacer `#[inline]`, es un `&'static str` que el compilador
        // almacena una vez. Sólo se duplica una comprobación de nulo y un salto condicional.
        .expect("Database not initialized: SeaORM extension must be listed as a dependency")
}

/// Ejecuta una sentencia SQL en crudo y devuelve su resultado.
///
/// No construye la sentencia (INSERT, UPDATE, DELETE), sino que la recibe como una cadena ya
/// formada. Útil para SQL que el sistema de entidades no cubre. El [`ExecResult`] devuelto expone
/// [`rows_affected`](ExecResult::rows_affected) y [`last_insert_id`](ExecResult::last_insert_id)
/// (fiable en MySQL y SQLite; en PostgreSQL devuelve `0`, usa `RETURNING` con el sistema de
/// entidades si necesitas el id insertado).
///
/// > **Nota:** no sirve para SELECT porque no devuelve filas. Para leer datos usa [`fetch_all`] o
/// > [`fetch_one`].
///
/// > **Advertencia:** nunca interpoles valores externos en la cadena SQL directamente. Para
/// > sentencias con parámetros de usuario usa el sistema de entidades.
///
/// ```rust,no_run
/// use pagetop_seaorm::db::*;
///
/// async fn example() -> Result<(), DbErr> {
///     let result = execute("DELETE FROM sessions WHERE expired = 1").await?;
///     println!("Filas eliminadas: {}", result.rows_affected());
///     Ok(())
/// }
/// ```
pub async fn execute(stmt: impl Into<String>) -> Result<ExecResult, DbErr> {
    let conn = dbconn();
    let backend = conn.get_database_backend();
    conn.execute(sea_orm::Statement::from_string(backend, stmt.into()))
        .await
}

/// Ejecuta una consulta para devolver todas las filas resultantes.
///
/// Acepta cualquier tipo que implemente [`query::QueryStatementWriter`] (p. ej.
/// [`query::SelectStatement`]) y serializa la sentencia para el motor de base de datos usado antes
/// de ejecutarla. Cada fila se devuelve como un [`QueryResult`] sin tipar; extrae los valores con
/// [`QueryResult::try_get`].
///
/// Usa esta función cuando la consulta SELECT no mapea una entidad concreta (JOINs, agregaciones,
/// proyecciones parciales) o cuando necesitas control total sobre el SQL generado. Para sentencias
/// que modifican datos (INSERT, UPDATE, DELETE), usa [`execute`]. Para consultas que sí mapean a
/// una entidad, es preferible `Entity::find().all(dbconn())`.
///
/// Los valores de la sentencia van aparte del SQL, como parámetros, así que la sentencia puede
/// llevar datos del usuario. Cada valor llega con su tipo: PostgreSQL no convierte un texto en una
/// fecha, un número o un JSON, así que una columna de esos tipos se compara con un valor de su tipo
/// (un `NaiveDate`, no `"2026-12-31"`).
///
/// ```rust,no_run
/// use pagetop_seaorm::db::*;
///
/// async fn example() -> Result<(), DbErr> {
///     let stmt = query::Query::select()
///         .column(query::Asterisk)
///         .from("users")
///         .to_owned();
///     let rows = fetch_all(&stmt).await?;
///     for row in rows {
///         let name: String = row.try_get("", "name")?;
///         println!("{name}");
///     }
///     Ok(())
/// }
/// ```
pub async fn fetch_all<Q: query::QueryStatementWriter>(
    stmt: &Q,
) -> Result<Vec<QueryResult>, DbErr> {
    let conn = dbconn();
    conn.query_all(statement(conn.get_database_backend(), stmt))
        .await
}

/// Ejecuta una consulta y devuelve sólo la primera fila, si existe.
///
/// Funciona igual que [`fetch_all`] pero devuelve la primera fila si existe, o `None` si la
/// consulta no produce resultados. Está diseñada para sentencias SELECT; para modificar datos sin
/// entidad mapeada, usa [`execute`].
///
/// Si la consulta puede devolver varias filas, se recomienda incluir `LIMIT 1` en la sentencia
/// para que el motor detenga la búsqueda en cuanto encuentre la primera fila y no recupere
/// resultados que se descartarán de todas formas.
///
/// Usa esta función cuando la consulta SELECT no mapea una entidad concreta (JOINs, agregaciones,
/// proyecciones parciales) o cuando necesitas control total sobre el SQL generado. Para consultas
/// que sí mapean a una entidad, es preferible `Entity::find().one(dbconn())`.
///
/// Los valores de la sentencia van aparte del SQL, como parámetros, así que la sentencia puede
/// llevar datos del usuario. Cada valor llega con su tipo: PostgreSQL no convierte un texto en una
/// fecha, un número o un JSON, así que una columna de esos tipos se compara con un valor de su tipo
/// (un `NaiveDate`, no `"2026-12-31"`).
///
/// ```rust,no_run
/// use pagetop_seaorm::db::*;
///
/// async fn example() -> Result<(), DbErr> {
///     let stmt = query::Query::select()
///         .column(query::Asterisk)
///         .from("users")
///         .and_where(query::Expr::col("id").eq(1))
///         .to_owned();
///     if let Some(row) = fetch_one(&stmt).await? {
///         let name: String = row.try_get("", "name")?;
///         println!("{name}");
///     }
///     Ok(())
/// }
/// ```
pub async fn fetch_one<Q: query::QueryStatementWriter>(
    stmt: &Q,
) -> Result<Option<QueryResult>, DbErr> {
    let conn = dbconn();
    conn.query_one(statement(conn.get_database_backend(), stmt))
        .await
}

// La sentencia para el motor de la conexión, con los valores aparte. Integrados como literales,
// SeaQuery los escaparía para el modo por defecto de cada motor: en MySQL con
// `NO_BACKSLASH_ESCAPES`, cada `\` de un valor llegaría duplicado.
fn statement<Q: query::QueryStatementWriter>(
    backend: sea_orm::DatabaseBackend,
    stmt: &Q,
) -> sea_orm::Statement {
    let (sql, values) = match backend {
        sea_orm::DatabaseBackend::MySql => stmt.build(query::MysqlQueryBuilder),
        sea_orm::DatabaseBackend::Postgres => stmt.build(query::PostgresQueryBuilder),
        sea_orm::DatabaseBackend::Sqlite => stmt.build(query::SqliteQueryBuilder),
    };
    sea_orm::Statement::from_sql_and_values(backend, sql, values)
}

/// Convierte el error de una transacción (`TransactionError<E>`) al propio tipo `E`.
///
/// [`TransactionTrait::transaction`] puede fallar de dos formas distintas:
/// [`TransactionError::Connection`] si el fallo ocurre en la propia transacción (conexión,
/// `BEGIN`/`COMMIT`/`ROLLBACK`...), o [`TransactionError::Transaction`] si el fallo es el error que
/// devolvió la clausura. `flatten_txn_err()` convierte ambos casos al mismo tipo `E` (usando
/// `From<DbErr>` para el primero), de modo que el resultado se pueda propagar con
/// `.map_err(flatten_txn_err)?` sin distinguir el origen del error.
///
/// Requiere que el tipo de error propio de la aplicación implemente `From<DbErr>`, lo habitual con
/// `#[derive(thiserror::Error)]` y `#[from]`.
///
/// Uso directo, en el punto donde se resuelve la transacción, sin nada más que declarar:
///
/// ```rust,no_run
/// use pagetop_seaorm::db::*;
///
/// async fn example() -> Result<(), DbErr> {
///     dbconn()
///         .transaction::<_, (), DbErr>(|_txn| Box::pin(async move { Ok(()) }))
///         .await
///         .map_err(flatten_txn_err)
/// }
/// ```
///
/// Si una aplicación hace transacciones en muchos puntos con su propio tipo de error, puede delegar
/// en `flatten_txn_err()` una sola vez mediante `impl From<TransactionError<E>> for E` (legal
/// porque `E` es un tipo local de la aplicación, no genérico) y despreocuparse de `.map_err()` en
/// el resto de llamadas, propagando el error con `?` directamente:
///
/// ```rust,no_run
/// use pagetop_seaorm::db::*;
///
/// #[derive(Debug)]
/// struct MyError(DbErr);
///
/// impl std::fmt::Display for MyError {
///     fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
///         write!(f, "database error: {}", self.0)
///     }
/// }
///
/// impl From<DbErr> for MyError {
///     fn from(err: DbErr) -> Self {
///         MyError(err)
///     }
/// }
///
/// impl From<TransactionError<MyError>> for MyError {
///     fn from(err: TransactionError<MyError>) -> Self {
///         flatten_txn_err(err)
///     }
/// }
///
/// async fn example() -> Result<(), MyError> {
///     dbconn()
///         .transaction::<_, (), MyError>(|_txn| Box::pin(async move { Ok(()) }))
///         .await?;
///     Ok(())
/// }
/// ```
pub fn flatten_txn_err<E: From<DbErr>>(err: TransactionError<E>) -> E {
    match err {
        TransactionError::Connection(db_err) => db_err.into(),
        TransactionError::Transaction(err) => err,
    }
}

/// Abre una transacción para escribir, sea cual sea el motor de base de datos.
///
/// Es la forma de abrir toda transacción que escribe, en lugar de `dbconn().begin()`, y con
/// PostgreSQL y MySQL es lo mismo. SQLite, en cambio, no bloquea filas (omite el
/// `SELECT ... FOR UPDATE` de [`QuerySelect::lock_exclusive()`]), sino toda la base de datos al
/// escribir, y una transacción que ya ha leído no espera a otra que escriba a la vez: falla al
/// escribir con `SQLITE_BUSY` ([`DbErrExt::is_lock_conflict()`]), sin esperar lo que fije
/// `lock_timeout_secs`, porque esperar podría interbloquearlas. Con SQLite, esta función toma la
/// escritura al abrir la transacción, como `BEGIN IMMEDIATE`: espera como cualquier otra escritura,
/// y lo que la transacción lea después ya no cambia hasta que termine.
///
/// Una transacción que sólo lee se abre con [`begin_read()`]: con SQLite, ésta impediría escribir a
/// las demás conexiones mientras dure. Para la forma con cierre, ver [`transaction_write()`].
///
/// Mientras está abierta, todo lo que escribe la operación pasa por ella. Con SQLite, una escritura
/// por otra vía (con `dbconn()` o en otra transacción) esperaría a que ésta terminase, lo que no
/// ocurre mientras la operación espera: se quedaría bloqueada hasta agotar `lock_timeout_secs`. Y
/// conviene preparar antes lo que tarda (calcular un *hash*, consultar otro servicio), para no
/// retener entretanto las escrituras de las demás conexiones.
///
/// Con SQLite, la escritura que toma el bloqueo no cambia nada en la tabla de las migraciones
/// (`seaql_migrations`), que la extensión crea al arrancar si aún no existe (salvo en una base de
/// datos de sólo lectura, donde no hace falta). En las trazas de SQL aparece como
/// `DELETE FROM "seaql_migrations" WHERE ?`, que no borra ninguna fila.
///
/// ```rust,no_run
/// use pagetop_seaorm::db::*;
/// # mod plot {
/// #     use pagetop_seaorm::db::*;
/// #     #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
/// #     #[sea_orm(table_name = "plots")]
/// #     pub struct Model {
/// #         #[sea_orm(primary_key)]
/// #         pub id: i32,
/// #         pub name: String,
/// #     }
/// #     #[derive(Clone, Copy, Debug, DeriveRelation, EnumIter)]
/// #     pub enum Relation {}
/// #     impl ActiveModelBehavior for ActiveModel {}
/// # }
///
/// // Renames a plot, if it exists, and returns its previous name.
/// async fn rename(id: i32, name: &str) -> Result<Option<String>, DbErr> {
///     let txn = begin_write().await?;
///     let Some(current) = plot::Entity::find_by_id(id).lock_exclusive().one(&txn).await? else {
///         return Ok(None);
///     };
///     plot::ActiveModel {
///         id: Unchanged(id),
///         name: Set(name.to_owned()),
///     }
///     .update(&txn)
///     .await?;
///     txn.commit().await?;
///     Ok(Some(current.name))
/// }
/// ```
pub async fn begin_write() -> Result<DatabaseTransaction, DbErr> {
    let txn = dbconn().begin().await?;
    let backend = txn.get_database_backend();
    if backend == DbBackend::Sqlite {
        let mut stmt = query::Query::delete();
        stmt.from_table(crate::migration::seaql_migrations::Entity)
            .and_where(query::Expr::value(false));
        txn.execute(backend.build(&stmt)).await?;
    }
    Ok(txn)
}

/// Ejecuta `callback` en una transacción para escribir, abierta como con [`begin_write()`].
///
/// Es la forma con cierre, en lugar de `dbconn().transaction(...)`, y funciona igual: si `callback`
/// devuelve un error, deshace la transacción, y si no, la confirma. Un fallo de la propia
/// transacción llega como [`TransactionError::Connection`] y el de `callback`, como
/// [`TransactionError::Transaction`]; [`flatten_txn_err()`] convierte los dos al mismo tipo.
///
/// ```rust,no_run
/// use pagetop_seaorm::db::*;
/// # mod plot {
/// #     use pagetop_seaorm::db::*;
/// #     #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
/// #     #[sea_orm(table_name = "plots")]
/// #     pub struct Model {
/// #         #[sea_orm(primary_key)]
/// #         pub id: i32,
/// #         pub name: String,
/// #     }
/// #     #[derive(Clone, Copy, Debug, DeriveRelation, EnumIter)]
/// #     pub enum Relation {}
/// #     impl ActiveModelBehavior for ActiveModel {}
/// # }
///
/// // Gives two plots the name of each other.
/// async fn swap_names(a: i32, b: i32) -> Result<(), DbErr> {
///     transaction_write::<_, _, DbErr>(|txn| {
///         Box::pin(async move {
///             let first = plot::Entity::find_by_id(a).lock_exclusive().one(txn).await?;
///             let second = plot::Entity::find_by_id(b).lock_exclusive().one(txn).await?;
///             let (Some(first), Some(second)) = (first, second) else {
///                 return Ok(());
///             };
///             for (id, name) in [(a, second.name), (b, first.name)] {
///                 plot::ActiveModel {
///                     id: Unchanged(id),
///                     name: Set(name),
///                 }
///                 .update(txn)
///                 .await?;
///             }
///             Ok(())
///         })
///     })
///     .await
///     .map_err(flatten_txn_err)
/// }
/// ```
pub async fn transaction_write<F, T, E>(callback: F) -> Result<T, TransactionError<E>>
where
    F: for<'c> FnOnce(
            &'c DatabaseTransaction,
        ) -> std::pin::Pin<Box<dyn Future<Output = Result<T, E>> + Send + 'c>>
        + Send,
    T: Send,
    E: std::fmt::Display + std::fmt::Debug + Send,
{
    let txn = begin_write().await.map_err(TransactionError::Connection)?;
    let result = callback(&txn).await.map_err(TransactionError::Transaction);
    if result.is_ok() {
        txn.commit().await.map_err(TransactionError::Connection)?;
    } else {
        txn.rollback().await.map_err(TransactionError::Connection)?;
    }
    result
}

/// Abre una transacción que sólo lee, sea cual sea el motor de base de datos.
///
/// Todas sus consultas ven los datos como estaban en la primera, aunque otras conexiones escriban
/// entretanto. Sirve para varias consultas que deben cuadrar entre sí, como las de un informe o una
/// exportación; una consulta suelta no necesita transacción, basta con [`dbconn()`]. Para escribir
/// se usa [`begin_write()`].
///
/// Con PostgreSQL y MySQL se abre en `REPEATABLE READ` y de sólo lectura, así que el motor rechaza
/// cualquier escritura en ella, salvo en tablas temporales; PostgreSQL rechaza también los
/// bloqueos de fila de [`QuerySelect::lock_exclusive()`]. En PostgreSQL es además lo que hace que
/// las consultas vean los mismos datos: con su nivel por defecto (`READ COMMITTED`), cada una vería
/// lo confirmado hasta ese momento. Abrirla cuesta una sentencia más. SQLite no admite esos modos
/// en una transacción: se abre como `dbconn().begin()`, que ya ve los mismos datos de principio a
/// fin, pero no rechaza una escritura.
///
/// No retrasa las escrituras de las demás conexiones, salvo con SQLite sin WAL (con el diario por
/// defecto): desde su primera consulta hasta que termina, las demás pueden escribir, pero no
/// confirmar, y esperan a que termine, como mucho hasta agotar `lock_timeout_secs`. Por eso
/// conviene que dure poco, y que la operación no escriba por otra vía mientras está abierta (con
/// `dbconn()` o en otra transacción): esa escritura esperaría a que ésta terminase, lo que no
/// ocurre mientras la operación espera, y fallaría al agotar el plazo.
///
/// Se termina con `commit()` o `rollback()`, que en una transacción que no ha escrito dan lo mismo.
///
/// ```rust,no_run
/// use pagetop_seaorm::db::*;
/// # mod plot {
/// #     use pagetop_seaorm::db::*;
/// #     #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
/// #     #[sea_orm(table_name = "plots")]
/// #     pub struct Model {
/// #         #[sea_orm(primary_key)]
/// #         pub id: i32,
/// #         pub name: String,
/// #     }
/// #     #[derive(Clone, Copy, Debug, DeriveRelation, EnumIter)]
/// #     pub enum Relation {}
/// #     impl ActiveModelBehavior for ActiveModel {}
/// # }
///
/// // Returns the first ten plots and how many there are, both from the same data.
/// async fn first_plots() -> Result<(Vec<plot::Model>, u64), DbErr> {
///     let txn = begin_read().await?;
///     let total = plot::Entity::find().count(&txn).await?;
///     let plots = plot::Entity::find().limit(10).all(&txn).await?;
///     txn.commit().await?;
///     Ok((plots, total))
/// }
/// ```
pub async fn begin_read() -> Result<DatabaseTransaction, DbErr> {
    let conn = dbconn();
    match conn.get_database_backend() {
        // Con una sola sentencia: `begin_with_config()` envía una por cada modo.
        DbBackend::Postgres => {
            let txn = conn.begin().await?;
            txn.execute_unprepared("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
                .await?;
            Ok(txn)
        }
        // MySQL fija los modos antes de abrirla, en la misma conexión.
        DbBackend::MySql => {
            conn.begin_with_config(
                Some(sea_orm::IsolationLevel::RepeatableRead),
                Some(sea_orm::AccessMode::ReadOnly),
            )
            .await
        }
        // Sin modos: SeaORM los ignoraría y avisaría en las trazas en cada transacción.
        DbBackend::Sqlite => conn.begin().await,
    }
}

// Con SQLite, crea la tabla de las migraciones si aún no existe, igual que la primera migración:
// `begin_write()` toma el bloqueo escribiendo en ella, y así existe aunque la aplicación no tenga
// migraciones. En una base de datos de sólo lectura no se puede crear, ni hace falta, porque nadie
// puede escribir en ella: se sigue sin la tabla.
pub(crate) async fn create_write_lock_table(conn: &DatabaseConnection) -> Result<(), DbErr> {
    let backend = conn.get_database_backend();
    if backend == DbBackend::Sqlite {
        let mut stmt = sea_orm::Schema::new(backend)
            .create_table_from_entity(crate::migration::seaql_migrations::Entity);
        stmt.if_not_exists();
        if let Err(err) = conn.execute(backend.build(&stmt)).await
            && !is_sqlite_read_only(&err)
        {
            return Err(err);
        }
    }
    Ok(())
}

// `SQLITE_READONLY` (8) en todas sus variantes: la base de datos se ha abierto con `mode=ro`, o el
// archivo o su directorio no admiten escritura.
#[cfg(feature = "sqlite")]
fn is_sqlite_read_only(err: &DbErr) -> bool {
    use sea_orm::sqlx;
    match err {
        DbErr::Exec(sea_orm::RuntimeErr::SqlxError(sqlx::Error::Database(e)))
        | DbErr::Query(sea_orm::RuntimeErr::SqlxError(sqlx::Error::Database(e))) => {
            let code = e.code().and_then(|c| c.parse::<i32>().ok());
            code.is_some_and(|code| code & 0xff == 8)
        }
        _ => false,
    }
}

#[cfg(not(feature = "sqlite"))]
fn is_sqlite_read_only(_err: &DbErr) -> bool {
    false
}

// **< contains_pattern / starts_pattern >**********************************************************

/// Patrón `LIKE` que encuentra el texto en cualquier parte de una columna.
///
/// Es `%texto%` con los comodines del texto (`%` y `_`) escapados, para que se busquen tal cual, y
/// con su carácter de escape declarado en el propio patrón (SQLite no tiene ninguno por defecto),
/// así que los comodines se buscan igual en los tres motores.
///
/// Las mayúsculas no cambian, y `LIKE` las distingue en PostgreSQL: para no distinguirlas en ningún
/// motor, se pasa el texto en minúsculas y se compara con la columna en minúsculas (`LOWER()`) o
/// con una que ya las guarde así. Los caracteres de control se quitan: un campo de búsqueda no los
/// envía, y PostgreSQL no admite el NUL en un texto. Un texto vacío, o que sólo tiene caracteres de
/// control, encuentra cualquier valor que no sea `NULL`.
///
/// ```rust
/// use pagetop_seaorm::db::*;
///
/// let stmt = query::Query::select()
///     .column("name")
///     .from("plots")
///     .and_where(query::Expr::col("name").like(contains_pattern("50%")))
///     .to_owned();
/// assert_eq!(
///     stmt.to_string(query::SqliteQueryBuilder),
///     r#"SELECT "name" FROM "plots" WHERE "name" LIKE '%50!%%' ESCAPE '!'"#,
/// );
/// ```
pub fn contains_pattern(text: &str) -> query::LikeExpr {
    like_pattern(true, text)
}

/// Patrón `LIKE` que encuentra el texto al principio de una columna.
///
/// Es `texto%`, con el texto tratado como en [`contains_pattern()`].
pub fn starts_pattern(text: &str) -> query::LikeExpr {
    like_pattern(false, text)
}

// Escapa con `!` y no con `\`: SeaQuery escribe `ESCAPE '\\'` en MySQL, que con
// `NO_BACKSLASH_ESCAPES` son dos caracteres y la consulta falla («Incorrect arguments to ESCAPE»);
// `!` se escribe igual en los tres motores, y con él un `\` del texto es un carácter más.
fn like_pattern(anywhere: bool, text: &str) -> query::LikeExpr {
    let mut pattern = String::with_capacity(text.len() + 2);
    if anywhere {
        pattern.push('%');
    }
    for c in text.chars().filter(|c| !c.is_control()) {
        if matches!(c, '%' | '_' | '!') {
            pattern.push('!');
        }
        pattern.push(c);
    }
    pattern.push('%');
    query::LikeExpr::new(pattern).escape('!')
}

// **< DbErrExt >***********************************************************************************

/// Reconoce en un [`DbErr`] la violación de una restricción de la base de datos.
///
/// No todo error de la base de datos es un fallo del sistema. Algunos los provocan los propios
/// datos: un índice único rechaza un valor que ya existe, o una clave ajena impide borrar un
/// registro que otros aún referencian. Son errores que conviene mostrar al usuario («ese nombre ya
/// existe», «está en uso»), no tratar como un fallo interno.
///
/// Lo habitual es comprobar estos casos antes de escribir, pero la comprobación sola no basta: si
/// dos peticiones guardan el mismo valor a la vez, las dos pueden superarla, y entonces es la
/// restricción la que rechaza la segunda. Estos métodos reconocen ese rechazo, sea cual sea el
/// motor de base de datos, para convertirlo en el mismo error que daría la comprobación.
///
/// Se importa con `use pagetop_seaorm::db::*;`.
///
/// ```rust,no_run
/// use pagetop_seaorm::db::*;
///
/// #[derive(Debug)]
/// enum TagError {
///     NameTaken,
///     Db(DbErr),
/// }
///
/// // Duplicado que la comprobación previa no vio: lo rechazó el índice único.
/// fn from_write(err: DbErr) -> TagError {
///     if err.is_unique_violation() {
///         TagError::NameTaken
///     } else {
///         TagError::Db(err)
///     }
/// }
/// ```
pub trait DbErrExt {
    /// Devuelve `true` si una restricción de unicidad (clave primaria o índice único) rechazó la
    /// escritura porque el valor ya existe.
    fn is_unique_violation(&self) -> bool;

    /// Devuelve `true` si una clave ajena rechazó la operación: al borrar o cambiar un registro que
    /// otros aún referencian, o al escribir una referencia a un registro que no existe.
    ///
    /// Con SQLite reconoce también la de una clave ajena `ON DELETE RESTRICT` u
    /// `ON UPDATE RESTRICT`, que [`DbErr::sql_err()`] no identifica.
    fn is_foreign_key_violation(&self) -> bool;

    /// Devuelve `true` si la operación falló por un conflicto con otra transacción simultánea, de
    /// modo que repetir la transacción entera suele bastar: un interbloqueo (dos transacciones
    /// esperando cada una algo que retiene la otra), un fallo de serialización, o una espera por
    /// un bloqueo que se agotó.
    ///
    /// - PostgreSQL: SQLSTATE `40P01` (interbloqueo), `40001` (serialización) y `55P03` (bloqueo
    ///   no disponible, con `lock_timeout` o `NOWAIT`).
    /// - MySQL: errores 1213 (interbloqueo), 1205 (espera de bloqueo agotada) y 3572 (`NOWAIT`).
    /// - SQLite: `SQLITE_BUSY` (5) y sus variantes (como `SQLITE_BUSY_SNAPSHOT`, 517), cuando otra
    ///   conexión retiene la base de datos, y `SQLITE_LOCKED` (6), que es como llega un
    ///   interbloqueo en una base de datos en memoria (sus conexiones comparten caché y se esperan
    ///   sin límite salvo que formen un interbloqueo). Una transacción de SQLite que lee y después
    ///   escribe mientras escribe otra conexión falla así sin esperar, salvo que se abra con
    ///   [`begin_write()`] o [`transaction_write()`].
    ///
    /// La transacción debe deshacerse entera (en MySQL una espera agotada sólo deshace la
    /// sentencia): al descartar la [`DatabaseTransaction`] se deshace sola.
    fn is_lock_conflict(&self) -> bool;
}

impl DbErrExt for DbErr {
    fn is_unique_violation(&self) -> bool {
        matches!(self.sql_err(), Some(SqlErr::UniqueConstraintViolation(_)))
    }

    fn is_foreign_key_violation(&self) -> bool {
        matches!(
            self.sql_err(),
            Some(SqlErr::ForeignKeyConstraintViolation(_))
        ) || is_sqlite_restrict_violation(self)
    }

    fn is_lock_conflict(&self) -> bool {
        is_lock_conflict(self)
    }
}

// SQLite informa de una clave ajena `ON DELETE/UPDATE RESTRICT` con `SQLITE_CONSTRAINT_TRIGGER`
// (1811), no con `SQLITE_CONSTRAINT_FOREIGNKEY` (787), y `sql_err()` de SeaORM sólo reconoce el
// segundo. El código es el mismo que el de un `RAISE(ABORT)` de un *trigger*, así que se compara
// también el mensaje.
#[cfg(feature = "sqlite")]
fn is_sqlite_restrict_violation(err: &DbErr) -> bool {
    use sea_orm::sqlx;
    match err {
        DbErr::Exec(sea_orm::RuntimeErr::SqlxError(sqlx::Error::Database(e)))
        | DbErr::Query(sea_orm::RuntimeErr::SqlxError(sqlx::Error::Database(e))) => {
            e.code().as_deref() == Some("1811") && e.message() == "FOREIGN KEY constraint failed"
        }
        _ => false,
    }
}

#[cfg(not(feature = "sqlite"))]
fn is_sqlite_restrict_violation(_err: &DbErr) -> bool {
    false
}

// Por motor, como `DbErr::sql_err()` de SeaORM: en MySQL por el número de error, porque `code()`
// es el SQLSTATE y una espera agotada (1205) sólo tiene el genérico `HY000`; en SQLite `code()` es
// el código de resultado extendido, cuyo byte bajo es el primario (5, `SQLITE_BUSY`, y 6,
// `SQLITE_LOCKED`, en todas sus variantes). Con caché compartida sqlx espera las tablas bloqueadas
// con `sqlite3_unlock_notify`, y un interbloqueo llega como `SQLITE_LOCKED` («database is
// deadlocked»), comprobado en `tests/db_err.rs`. En PostgreSQL y MySQL es la clasificación de
// Spring (`sql-error-codes.xml`: `PessimisticLockingFailureException`), y Rails distingue los
// mismos casos (`Deadlocked`, `SerializationFailure`, `LockWaitTimeout`).
#[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlite"))]
fn is_lock_conflict(err: &DbErr) -> bool {
    use sea_orm::sqlx;
    let (DbErr::Exec(sea_orm::RuntimeErr::SqlxError(sqlx::Error::Database(e)))
    | DbErr::Query(sea_orm::RuntimeErr::SqlxError(sqlx::Error::Database(e)))) = err
    else {
        return false;
    };
    #[cfg(feature = "postgres")]
    if e.try_downcast_ref::<sqlx::postgres::PgDatabaseError>()
        .is_some()
    {
        return matches!(e.code().as_deref(), Some("40P01" | "40001" | "55P03"));
    }
    #[cfg(feature = "mysql")]
    if let Some(e) = e.try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>() {
        return matches!(e.number(), 1213 | 1205 | 3572);
    }
    #[cfg(feature = "sqlite")]
    if e.try_downcast_ref::<sqlx::sqlite::SqliteError>().is_some() {
        let code = e
            .code()
            .and_then(|c| c.parse::<i32>().ok())
            .unwrap_or_default();
        return matches!(code & 0xff, 5 | 6);
    }
    false
}

#[cfg(not(any(feature = "postgres", feature = "mysql", feature = "sqlite")))]
fn is_lock_conflict(_err: &DbErr) -> bool {
    false
}

// **< Paginated / paginate >***********************************************************************

/// Página de resultados de una consulta paginada.
pub struct Paginated<T> {
    /// Elementos de esta página.
    pub items: Vec<T>,
    /// Número total de registros que cumplen la consulta, sin paginar.
    pub total: u64,
    /// Página actual, empezando en `1`.
    pub page: u64,
    /// Número de elementos por página.
    pub per_page: u64,
    /// Número total de páginas.
    pub total_pages: u64,
}

// Implementación manual en lugar de `#[derive(Default)]`, que exigiría un `T: Default` innecesario,
// ya que una página vacía no requiere que el tipo de elemento lo sea.
impl<T> Default for Paginated<T> {
    fn default() -> Self {
        Paginated {
            items: Vec::new(),
            total: 0,
            page: 1,
            per_page: 1,
            total_pages: 1,
        }
    }
}

impl<T> Paginated<T> {
    /// Transforma los elementos de la página con una función asíncrona y falible, conservando el
    /// resto de la metadata de paginación (`total`, `page`, `per_page`, `total_pages`).
    ///
    /// * `f` - función que recibe los elementos actuales (`Vec<T>`) y devuelve, de forma
    ///   asíncrona, el resultado de la transformación (`Result<Vec<U>, E>`).
    pub async fn map_items<U, E, Fut>(
        self,
        f: impl FnOnce(Vec<T>) -> Fut,
    ) -> Result<Paginated<U>, E>
    where
        Fut: std::future::Future<Output = Result<Vec<U>, E>>,
    {
        let items = f(self.items).await?;
        Ok(Paginated {
            items,
            total: self.total,
            page: self.page,
            per_page: self.per_page,
            total_pages: self.total_pages,
        })
    }
}

/// Ejecuta una consulta paginada con el sistema de entidades y retorna la página solicitada.
///
/// Añade la metadata de paginación (`total`, `total_pages`); `page` y `per_page` se ajustan a un
/// mínimo de `1`, ya que no existe la página `0` ni un tamaño de página vacío.
///
/// ```rust,no_run
/// use pagetop_seaorm::db::*;
///
/// #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
/// #[sea_orm(table_name = "users")]
/// pub struct Model {
///     #[sea_orm(primary_key)]
///     pub id: i32,
///     pub email: String,
/// }
///
/// #[derive(Clone, Copy, Debug, DeriveRelation, EnumIter)]
/// pub enum Relation {}
///
/// impl ActiveModelBehavior for ActiveModel {}
///
/// async fn example() -> Result<(), DbErr> {
///     let page = paginate(Entity::find(), 1, 20).await?;
///     println!("{} usuarios en {} páginas", page.total, page.total_pages);
///     Ok(())
/// }
/// ```
pub async fn paginate<E>(
    select: Select<E>,
    page: u64,
    per_page: u64,
) -> Result<Paginated<E::Model>, DbErr>
where
    E: EntityTrait,
    E::Model: sea_orm::FromQueryResult + Send + Sync,
{
    let per_page = per_page.max(1);
    let page = page.max(1);
    let paginator = select.paginate(dbconn(), per_page);
    let sea_orm::ItemsAndPagesNumber {
        number_of_items: total,
        number_of_pages: total_pages,
    } = paginator.num_items_and_pages().await?;
    let items = paginator.fetch_page(page.saturating_sub(1)).await?;
    Ok(Paginated {
        items,
        total,
        page,
        per_page,
        total_pages,
    })
}
