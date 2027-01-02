use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, LazyLock};

use crate::catalog::{Catalog, FieldKind};
use crate::schema::{CODE, DISPLAY_ORDER, IS_ACTIVE, NAME};

// **< DeclareCatalogs >****************************************************************************

/// Tipo de función que declara catálogos en un [`CatalogBag`].
pub type FnDeclareCatalogs = fn(bag: &mut CatalogBag);

/// Catálogos declarados por las extensiones. Ver [`DeclareCatalogs`].
#[derive(AutoDefault)]
pub struct CatalogBag {
    catalogs: Vec<Catalog>,
}

impl CatalogBag {
    /// Añade un catálogo.
    pub fn add(&mut self, catalog: Catalog) {
        self.catalogs.push(catalog);
    }
}

/// Acción para declarar catálogos.
///
/// Cada extensión registra esta acción con una función que añade sus catálogos. Se despacha una
/// sola vez, al arrancar, así que los catálogos quedan fijos durante toda la vida de la
/// aplicación. Dos catálogos con el mismo nombre o la misma ruta impiden arrancar.
///
/// La sección del panel en la que aparece cada catálogo la declara la aplicación o la extensión
/// con [`DeclareAdminSections`](pagetop::base::action::admin::DeclareAdminSections).
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
/// use pagetop_catalog::{Catalog, CatalogBag, DeclareCatalogs, Field};
///
/// fn declare_catalogs(bag: &mut CatalogBag) {
///     bag.add(
///         Catalog::new("colors", "shop", Lc::n("Colors"))
///             .with_permission_prefix("shop")
///             .with_field(Field::text("hex", Lc::n("Hex code")).with_max_len(7)),
///     );
/// }
///
/// struct Shop;
///
/// #[async_trait]
/// impl Extension for Shop {
///     fn dependencies(&self) -> Vec<ExtensionRef> {
///         vec![&pagetop_catalog::Catalogs]
///     }
///
///     fn actions(&self) -> Vec<ActionBox> {
///         actions![DeclareCatalogs::new(declare_catalogs)]
///     }
/// }
/// ```
pub struct DeclareCatalogs {
    f: FnDeclareCatalogs,
    weight: Weight,
}

impl ActionDispatcher for DeclareCatalogs {
    fn weight(&self) -> Weight {
        self.weight
    }
}

impl DeclareCatalogs {
    /// Registra una función que declara catálogos.
    pub fn new(f: FnDeclareCatalogs) -> Self {
        DeclareCatalogs { f, weight: 0 }
    }

    /// Opcional. Las acciones de menor peso se aplican antes. Se pueden usar valores negativos.
    pub fn with_weight(mut self, value: Weight) -> Self {
        self.weight = value;
        self
    }
}

// **< DeclareDeactivationGuards >******************************************************************

/// Resultado de una salvaguarda.
///
/// Es `Some(motivo)` si el registro no se puede desactivar ni borrar.
pub type GuardResult = Result<Option<Lc>, DbErr>;

type GuardFn = Arc<dyn Fn(i32) -> Pin<Box<dyn Future<Output = GuardResult> + Send>> + Send + Sync>;

/// Salvaguarda de desactivación.
///
/// Impide desactivar o borrar un registro de un catálogo mientras se usa. Ver
/// [`DeclareDeactivationGuards`].
pub struct Guard {
    catalog: &'static str,
    check: GuardFn,
}

impl Guard {
    /// Crea la salvaguarda del catálogo `catalog`. `check` recibe el `id` del registro y devuelve
    /// el motivo por el que no se puede desactivar ni borrar, o `None` si no hay ninguno.
    pub fn new<F, Fut>(catalog: &'static str, check: F) -> Self
    where
        F: Fn(i32) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = GuardResult> + Send + 'static,
    {
        Guard {
            catalog,
            check: Arc::new(move |id| Box::pin(check(id))),
        }
    }
}

/// Tipo de función que declara salvaguardas en un [`GuardBag`].
pub type FnDeclareGuards = fn(bag: &mut GuardBag);

/// Salvaguardas declaradas por las extensiones. Ver [`DeclareDeactivationGuards`].
#[derive(AutoDefault)]
pub struct GuardBag {
    guards: Vec<Guard>,
}

impl GuardBag {
    /// Añade una salvaguarda.
    pub fn add(&mut self, guard: Guard) {
        self.guards.push(guard);
    }
}

/// Acción para declarar salvaguardas de desactivación.
///
/// Una salvaguarda es una regla como «un color no se puede desactivar mientras lo use algún
/// producto activo». Las claves foráneas ya impiden **borrar** un registro que otros usan, pero no
/// **desactivarlo**, y muchas reglas dependen de datos de extensiones posteriores al catálogo, que
/// el catálogo no conoce. Con esta acción es la extensión que usa el catálogo la que declara la
/// regla, sin que el catálogo dependa de ella. Antes de desactivar o borrar un registro se
/// consultan todas las salvaguardas de su catálogo, y si alguna lo impide, se muestran sus motivos.
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
/// use pagetop_catalog::{DeclareDeactivationGuards, Guard, GuardBag};
///
/// async fn color_in_use(id: i32) -> pagetop_catalog::GuardResult {
///     // Consulta los productos activos con el color `id`...
///     # let in_use = id == 1;
///     Ok(in_use.then(|| Lc::n("Some active products use this color.")))
/// }
///
/// fn declare_guards(bag: &mut GuardBag) {
///     bag.add(Guard::new("colors", color_in_use));
/// }
///
/// // En Extension::actions():
/// // actions![DeclareDeactivationGuards::new(declare_guards)]
/// ```
pub struct DeclareDeactivationGuards {
    f: FnDeclareGuards,
    weight: Weight,
}

impl ActionDispatcher for DeclareDeactivationGuards {
    fn weight(&self) -> Weight {
        self.weight
    }
}

impl DeclareDeactivationGuards {
    /// Registra una función que declara salvaguardas.
    pub fn new(f: FnDeclareGuards) -> Self {
        DeclareDeactivationGuards { f, weight: 0 }
    }

    /// Opcional. Las acciones de menor peso se aplican antes. Se pueden usar valores negativos.
    pub fn with_weight(mut self, value: Weight) -> Self {
        self.weight = value;
        self
    }
}

// **< Registry >***********************************************************************************

// Lo declarado por todas las extensiones, recogido la primera vez que se consulta. Las acciones ya
// están publicadas cuando PageTop construye el catálogo de permisos y el registro del panel, que
// son las primeras consultas.
pub(crate) struct Registry {
    pub(crate) catalogs: Vec<Catalog>,
    pub(crate) guards: Vec<Guard>,
    // Errores de declaración, que impiden arrancar (ver `Catalogs::initialize()`).
    pub(crate) errors: Vec<String>,
}

pub(crate) static REGISTRY: LazyLock<Registry> = LazyLock::new(|| {
    let mut catalogs = CatalogBag::default();
    dispatch_actions(|action: &DeclareCatalogs| (action.f)(&mut catalogs));
    let mut guards = GuardBag::default();
    dispatch_actions(|action: &DeclareDeactivationGuards| (action.f)(&mut guards));

    let mut catalogs = catalogs.catalogs;
    let errors = check(&catalogs, &guards.guards);
    for catalog in &mut catalogs {
        catalog.build_permissions();
    }
    Registry {
        catalogs,
        guards: guards.guards,
        errors,
    }
});

// Nombres y rutas repetidos, columnas únicas o calificadores que no existen, sugerencias donde no
// valen, y referencias o salvaguardas a catálogos que no existen.
fn check(catalogs: &[Catalog], guards: &[Guard]) -> Vec<String> {
    let mut errors = Vec::new();
    for (i, catalog) in catalogs.iter().enumerate() {
        let earlier = &catalogs[..i];
        if earlier.iter().any(|c| c.name() == catalog.name()) {
            errors.push(format!("catalog \"{}\" is declared twice", catalog.name()));
        }
        if earlier.iter().any(|c| c.path() == catalog.path()) {
            errors.push(format!(
                "catalogs \"{}\" and another one use the same path \"{}\"",
                catalog.name(),
                catalog.path()
            ));
        }
        // Una columna única que no existe se compararía con `NULL` y nunca daría un duplicado.
        for column in catalog.unique().iter().flat_map(|columns| columns.iter()) {
            let common = [NAME, IS_ACTIVE].contains(column)
                || (catalog.has_display_order() && *column == DISPLAY_ORDER)
                || (catalog.has_code() && *column == CODE);
            if !common && catalog.field(column).is_none() {
                errors.push(format!(
                    "unique column \"{column}\" of catalog \"{}\" does not exist",
                    catalog.name()
                ));
            }
        }
        if let Some((column, _)) = catalog.qualifier()
            && !matches!(
                catalog.field(column).map(|f| f.kind()),
                Some(FieldKind::Reference(_))
            )
        {
            errors.push(format!(
                "qualifier \"{column}\" of catalog \"{}\" is not a reference field",
                catalog.name()
            ));
        }
        if let Some(column) = catalog.parent()
            && !matches!(
                catalog.field(column).map(|f| f.kind()),
                Some(FieldKind::Reference(target)) if *target == catalog.name()
            )
        {
            errors.push(format!(
                "parent \"{column}\" of catalog \"{}\" is not a reference to the same catalog",
                catalog.name()
            ));
        }
        if let Some(column) = catalog.parent_scope()
            && (catalog.parent().is_none() || catalog.field(column).is_none())
        {
            errors.push(format!(
                "parent scope \"{column}\" of catalog \"{}\" needs a parent and an own column",
                catalog.name()
            ));
        }
        for (i, field) in catalog.fields().iter().enumerate() {
            if catalog.fields()[..i]
                .iter()
                .any(|f| f.column() == field.column())
            {
                errors.push(format!(
                    "column \"{}\" of catalog \"{}\" is declared twice",
                    field.column(),
                    catalog.name()
                ));
            }
        }
        for (i, field) in catalog.fields().iter().enumerate() {
            if !field.suggestions() {
                continue;
            }
            // Lo escrito en el campo llega con el nombre de la columna y `_text`: el de otra
            // columna se leería como lo escrito en ésta.
            let text = util::join!(field.column(), crate::service::SUGGESTION_TEXT);
            if catalog.field(&text).is_some() {
                errors.push(format!(
                    "column \"{text}\" of catalog \"{}\" clashes with the suggestions of \"{}\"",
                    catalog.name(),
                    field.column()
                ));
            }
            // El grupo pinta sus campos con su componente, sin las sugerencias.
            if catalog.group_of(i).is_some() {
                errors.push(format!(
                    "field \"{}\" of a group of catalog \"{}\" cannot offer suggestions",
                    field.column(),
                    catalog.name()
                ));
            }
        }
        for field in catalog.fields() {
            if let FieldKind::Reference(target) = field.kind()
                && !catalogs.iter().any(|c| c.name() == *target)
            {
                errors.push(format!(
                    "field \"{}\" of catalog \"{}\" refers to unknown catalog \"{target}\"",
                    field.column(),
                    catalog.name()
                ));
            }
        }
    }
    for guard in guards {
        if !catalogs.iter().any(|c| c.name() == guard.catalog) {
            errors.push(format!(
                "a deactivation guard refers to unknown catalog \"{}\"",
                guard.catalog
            ));
        }
    }
    errors
}

/// Todos los catálogos declarados.
pub fn catalogs() -> &'static [Catalog] {
    &REGISTRY.catalogs
}

/// El catálogo declarado con el nombre `name`, si existe.
pub fn catalog(name: &str) -> Option<&'static Catalog> {
    REGISTRY.catalogs.iter().find(|c| c.name() == name)
}

// Motivos por los que las salvaguardas del catálogo impiden desactivar o borrar el registro `id`.
pub(crate) async fn guard_reasons(catalog: &Catalog, id: i32) -> Result<Vec<Lc>, DbErr> {
    let mut reasons = Vec::new();
    if let Some(reason) = crate::service::children_reason(catalog, id).await? {
        reasons.push(reason);
    }
    for guard in REGISTRY
        .guards
        .iter()
        .filter(|g| g.catalog == catalog.name())
    {
        if let Some(reason) = (guard.check)(id).await? {
            reasons.push(reason);
        }
    }
    Ok(reasons)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Field;

    fn errors(catalog: Catalog) -> Vec<String> {
        check(&[catalog], &[])
    }

    #[pagetop::test]
    async fn unique_columns_must_exist() {
        let catalog = || Catalog::new("sizes", "tests", Lc::n("Sizes")).with_code(false);
        assert!(errors(catalog().with_unique(&["name", "display_order"])).is_empty());
        let typo = errors(catalog().with_unique(&["nmae"]));
        assert_eq!(typo.len(), 1, "{typo:?}");
        assert!(typo[0].contains("\"nmae\""), "{typo:?}");
        // Without code, `code` is not a column either.
        assert_eq!(errors(catalog().with_unique(&["code"])).len(), 1);
        // Nor is `display_order` without manual order, as nobody can see nor change it.
        let unordered = catalog().with_display_order(false);
        assert_eq!(errors(unordered.with_unique(&["display_order"])).len(), 1);
    }

    #[pagetop::test]
    async fn the_parent_must_refer_to_the_same_catalog() {
        let catalog = |target| {
            Catalog::new("units", "tests", Lc::n("Units"))
                .with_field(Field::reference("parent_id", Lc::n("Parent"), target))
                .with_field(Field::text("site", Lc::n("Site")))
                .with_parent("parent_id")
        };
        assert!(errors(catalog("units")).is_empty());
        assert!(errors(catalog("units").with_parent_scope("site")).is_empty());
        // A reference to another catalog is not a hierarchy (nor a valid reference here).
        assert_eq!(errors(catalog("rooms")).len(), 2);
        assert_eq!(
            errors(catalog("units").with_parent_scope("missing")).len(),
            1
        );
        let unparented = Catalog::new("units", "tests", Lc::n("Units"))
            .with_field(Field::text("site", Lc::n("Site")))
            .with_parent_scope("site");
        assert_eq!(errors(unparented).len(), 1);
    }

    #[pagetop::test]
    async fn columns_cannot_repeat() {
        let catalog = Catalog::new("units", "tests", Lc::n("Units"))
            .with_field(Field::text("site", Lc::n("Site")))
            .with_field(Field::text("site", Lc::n("Site again")));
        assert_eq!(errors(catalog).len(), 1);
    }

    #[pagetop::test]
    async fn suggestions_need_a_free_text_name_and_no_group() {
        use crate::{FieldGroup, FieldValue};

        struct Place;

        #[async_trait]
        impl FieldGroup for Place {
            fn fields(&self) -> Vec<Field> {
                vec![Field::text("floor", Lc::n("Floor")).with_suggestions(true)]
            }

            fn control(&self, _: &[FieldValue], _: Option<&[FieldValue]>) -> Child {
                Child::with(Html::with(|_| html! {}))
            }

            async fn check(
                &self,
                _: &mut [FieldValue],
                _: Option<&[FieldValue]>,
            ) -> Result<Vec<Lc>, DbErr> {
                Ok(Vec::new())
            }
        }

        let catalog = || Catalog::new("rooms", "tests", Lc::n("Rooms"));
        let floor = || Field::text("floor", Lc::n("Floor")).with_suggestions(true);
        let text = || Field::text("floor_text", Lc::n("Floor text"));
        assert!(errors(catalog().with_field(floor())).is_empty());
        // Without suggestions, the other column does not clash with anything.
        let plain = Field::text("floor", Lc::n("Floor"));
        assert!(errors(catalog().with_field(plain).with_field(text())).is_empty());
        // The text typed in the field would arrive with the name of the other column.
        let clash = errors(catalog().with_field(floor()).with_field(text()));
        assert_eq!(clash.len(), 1, "{clash:?}");
        assert!(clash[0].contains("\"floor_text\""), "{clash:?}");
        // A group paints its own fields.
        let grouped = errors(catalog().with_group(Place));
        assert_eq!(grouped.len(), 1, "{grouped:?}");
        assert!(grouped[0].contains("of a group"), "{grouped:?}");
    }

    #[pagetop::test]
    async fn the_qualifier_must_be_a_reference() {
        let catalog = || {
            Catalog::new("rooms", "tests", Lc::n("Rooms"))
                .with_code(false)
                .with_field(Field::reference("site_id", Lc::n("Site"), "rooms"))
                .with_field(Field::text("floor", Lc::n("Floor")))
        };
        let qualify = |name: &str, _: &str| name.to_owned();
        assert!(errors(catalog().with_qualifier("site_id", qualify)).is_empty());
        assert_eq!(errors(catalog().with_qualifier("floor", qualify)).len(), 1);
        assert_eq!(
            errors(catalog().with_qualifier("missing", qualify)).len(),
            1
        );
    }
}
