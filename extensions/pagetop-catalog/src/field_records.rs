use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use std::collections::HashMap;
use std::fmt;

/// Registros de una tabla que no es un catálogo, a los que se refiere un campo.
///
/// Si un campo guarda el `id` de un registro de otro catálogo
/// ([`Field::reference()`](crate::Field::reference)), la extensión sabe ofrecerlo y mostrarlo. Si
/// es el de un registro de cualquier otra tabla, como la cuenta de usuario del responsable de una
/// sede, sólo conoce el número: [`Field::with_records()`](crate::Field::with_records) le indica con
/// qué nombre se muestra en el listado y en el historial, y con qué clave va en el CSV.
///
/// El nombre y la clave los ve quien pueda consultar el catálogo, aunque no tenga permiso sobre
/// esos registros, así que no deben llevar nada que no pueda saber, como el email de una cuenta.
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
/// use pagetop_catalog::{Catalog, Field, FieldRecord, FieldRecords};
/// use pagetop_seaorm::db::*;
///
/// use std::collections::HashMap;
///
/// # mod gardener {
/// #     use pagetop_seaorm::db::*;
/// #
/// #     #[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
/// #     #[sea_orm(table_name = "gardeners")]
/// #     pub struct Model {
/// #         #[sea_orm(primary_key)]
/// #         pub id: i32,
/// #         pub card: String,
/// #         pub name: String,
/// #     }
/// #
/// #     #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
/// #     pub enum Relation {}
/// #
/// #     impl ActiveModelBehavior for ActiveModel {}
/// # }
/// // Los hortelanos, que en el CSV van por su número de carné.
/// struct Gardeners;
///
/// #[async_trait]
/// impl FieldRecords for Gardeners {
///     async fn by_id(&self, ids: &[i32]) -> Result<Vec<FieldRecord>, DbErr> {
///         let gardeners = gardener::Entity::find()
///             .filter(gardener::Column::Id.is_in(ids.iter().copied()))
///             .all(dbconn())
///             .await?;
///         Ok(gardeners
///             .into_iter()
///             .map(|g| FieldRecord::new(g.id, g.card, g.name))
///             .collect())
///     }
///
///     async fn by_key(&self, keys: &[String]) -> Result<HashMap<String, i32>, DbErr> {
///         let gardeners = gardener::Entity::find()
///             .filter(gardener::Column::Card.is_in(keys))
///             .all(dbconn())
///             .await?;
///         Ok(gardeners.into_iter().map(|g| (g.card, g.id)).collect())
///     }
/// }
///
/// let plots = Catalog::new("plots", "garden", Lc::n("Plots")).with_field(
///     Field::integer("gardener_id", Lc::n("Gardener"))
///         .with_records(Gardeners)
///         .with_in_list(true),
/// );
/// ```
#[async_trait]
pub trait FieldRecords: Send + Sync {
    /// Devuelve los registros con los identificadores `ids`, en cualquier orden.
    ///
    /// También los que ya no se puedan elegir, como una cuenta bloqueada, porque puede haber campos
    /// que los guarden. De los que falten se muestra el número, también en el CSV, donde al
    /// importarlo se buscaría como si fuera una clave.
    async fn by_id(&self, ids: &[i32]) -> Result<Vec<FieldRecord>, DbErr>;

    /// Devuelve el identificador que corresponde a cada una de las claves `keys` de un CSV.
    ///
    /// Las claves van como están escritas en el archivo, sin espacios a los lados, y el resultado
    /// debe llevarlas igual: si `AB` y `ab` son la misma, cada una con el mismo identificador. Las
    /// que no correspondan a ningún registro se omiten: sus filas dan error y no se importa nada.
    async fn by_key(&self, keys: &[String]) -> Result<HashMap<String, i32>, DbErr>;
}

impl fmt::Debug for dyn FieldRecords {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("FieldRecords")
    }
}

/// Registro al que se refiere un campo (ver [`FieldRecords`]).
#[derive(Clone, Debug, Getters)]
pub struct FieldRecord {
    /// Devuelve su identificador, el que guarda el campo.
    #[getters(copy)]
    id: i32,
    /// Devuelve la clave con la que va en el CSV, que no comparte con ningún otro.
    key: String,
    /// Devuelve el nombre con el que se muestra.
    name: String,
}

impl FieldRecord {
    /// Crea el registro con su identificador, su clave en el CSV y su nombre.
    pub fn new(id: i32, key: impl Into<String>, name: impl Into<String>) -> Self {
        FieldRecord {
            id,
            key: key.into(),
            name: name.into(),
        }
    }
}
