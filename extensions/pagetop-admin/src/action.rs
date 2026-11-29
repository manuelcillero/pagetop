//! Acciones de `pagetop-admin`: páginas de ajustes que pinta y guarda por sí solo, y registradores
//! de los cambios de los ajustes.

use pagetop::prelude::*;

use std::collections::BTreeMap;
use std::sync::{LazyLock, OnceLock};

use crate::settings::{SettingsRecorder, SettingsSchema};

// **< ConfigFormPage >*****************************************************************************

/// Página de ajustes del panel: una [`AdminPage`] y el esquema de su formulario.
///
/// `pagetop-admin` la añade al registro del panel como cualquier otra página, monta su ruta y
/// responde a su `GET` (el formulario con los valores guardados) y a su `POST` (los guarda en la
/// base de datos). La extensión que la declara no registra ninguna ruta.
#[derive(Clone)]
pub struct ConfigFormPage {
    /// Página del panel, con su ruta relativa a la raíz del panel.
    pub page: AdminPage,
    /// Esquema del formulario.
    pub schema: SettingsSchema,
}

/// Bolsa de páginas de ajustes para [`DeclareConfigForms`].
pub struct ConfigFormBag {
    forms: Vec<ConfigFormPage>,
}

impl ConfigFormBag {
    /// Añade una página de ajustes.
    pub fn add(&mut self, form: ConfigFormPage) {
        self.forms.push(form);
    }
}

// **< DeclareConfigForms >*************************************************************************

/// Tipo de función para declarar páginas de ajustes.
pub type FnActionDeclareConfigForms = fn(bag: &mut ConfigFormBag);

/// Acción para declarar páginas de ajustes que gestiona `pagetop-admin` (ver [`ConfigFormPage`]).
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
/// use pagetop_admin::prelude::*;
///
/// #[derive(Clone, Copy, Debug)]
/// enum MyPermission {
///     Config,
/// }
///
/// impl Permission for MyPermission {
///     fn key(&self) -> CowStr {
///         "myapp:config".into()
///     }
/// }
///
/// fn declare_forms(bag: &mut ConfigFormBag) {
///     bag.add(ConfigFormPage {
///         page: AdminPage::new("config/myapp", "config", Lc::n("My App"), &MyPermission::Config)
///             .with_description(Lc::n("Configure My App.")),
///         schema: SettingsSchema::new("myapp.config").with_field(
///             SettingField::text("site_name", Lc::n("Site name")).with_required(true),
///         ),
///     });
/// }
/// // En Extension::actions():
/// // DeclareConfigForms::new(declare_forms)
/// ```
pub struct DeclareConfigForms {
    f: FnActionDeclareConfigForms,
    weight: Weight,
}

impl ActionDispatcher for DeclareConfigForms {
    fn weight(&self) -> Weight {
        self.weight
    }
}

impl DeclareConfigForms {
    /// Registra una nueva acción para declarar páginas de ajustes.
    pub fn new(f: FnActionDeclareConfigForms) -> Self {
        DeclareConfigForms { f, weight: 0 }
    }

    /// Opcional. Acciones con pesos más bajos se aplican antes. Se pueden usar valores negativos.
    pub fn with_weight(mut self, value: Weight) -> Self {
        self.weight = value;
        self
    }
}

// **< Registro de las páginas de ajustes >*********************************************************

// Esquemas de las páginas de ajustes, por su ruta relativa a la raíz del panel.
static CONFIG_FORMS: OnceLock<BTreeMap<String, SettingsSchema>> = OnceLock::new();

// Añade las páginas de ajustes al registro del panel. `pagetop-admin` lo registra como una acción
// `DeclareAdminPages`, así que se ejecuta una sola vez, cuando el núcleo construye el registro.
pub(crate) fn declare_config_form_pages(bag: &mut AdminPageBag) {
    let mut forms = ConfigFormBag { forms: Vec::new() };
    dispatch_actions(|action: &DeclareConfigForms| (action.f)(&mut forms));
    let mut schemas = BTreeMap::new();
    for form in forms.forms {
        schemas.insert(form.page.path().to_owned(), form.schema);
        bag.add(form.page);
    }
    let _ = CONFIG_FORMS.set(schemas);
}

// Esquemas de las páginas de ajustes, por su ruta relativa a la raíz del panel.
pub(crate) fn config_forms() -> &'static BTreeMap<String, SettingsSchema> {
    static EMPTY: BTreeMap<String, SettingsSchema> = BTreeMap::new();
    CONFIG_FORMS.get().unwrap_or(&EMPTY)
}

// **< DeclareSettingsRecorders >*******************************************************************

/// Tipo de función que declara registradores de cambios en un [`RecorderBag`].
pub type FnActionDeclareSettingsRecorders = fn(bag: &mut RecorderBag);

/// Registradores de los cambios de los ajustes declarados por las extensiones. Ver
/// [`DeclareSettingsRecorders`].
#[derive(AutoDefault)]
pub struct RecorderBag {
    recorders: Vec<&'static dyn SettingsRecorder>,
}

impl RecorderBag {
    /// Añade un registrador.
    pub fn add(&mut self, recorder: &'static dyn SettingsRecorder) {
        self.recorders.push(recorder);
    }
}

/// Acción para declarar los registradores de los cambios de los ajustes, normalmente la pista de
/// auditoría de la aplicación. Ver [`SettingsRecorder`].
///
/// # Ejemplo
///
/// ```rust,no_run
/// use pagetop::prelude::*;
/// use pagetop_admin::prelude::*;
/// use pagetop_seaorm::db::{DatabaseTransaction, DbErr};
///
/// struct AuditLog;
///
/// #[async_trait]
/// impl SettingsRecorder for AuditLog {
///     async fn record(
///         &self,
///         txn: &DatabaseTransaction,
///         set: &SettingChangeSet<'_>,
///     ) -> Result<(), DbErr> {
///         // Inserta una fila por cambio en la tabla de auditoría, con `txn`...
///         Ok(())
///     }
/// }
///
/// fn declare_recorders(bag: &mut RecorderBag) {
///     bag.add(&AuditLog);
/// }
///
/// // En Extension::actions():
/// // actions![DeclareSettingsRecorders::new(declare_recorders)]
/// ```
pub struct DeclareSettingsRecorders {
    f: FnActionDeclareSettingsRecorders,
    weight: Weight,
}

impl ActionDispatcher for DeclareSettingsRecorders {
    fn weight(&self) -> Weight {
        self.weight
    }
}

impl DeclareSettingsRecorders {
    /// Registra una función que declara registradores de cambios.
    pub fn new(f: FnActionDeclareSettingsRecorders) -> Self {
        DeclareSettingsRecorders { f, weight: 0 }
    }

    /// Opcional. Las acciones de menor peso se aplican antes. Se pueden usar valores negativos.
    pub fn with_weight(mut self, value: Weight) -> Self {
        self.weight = value;
        self
    }
}

// Registradores declarados por todas las extensiones, recogidos la primera vez que se guarda un
// valor, cuando las acciones ya están publicadas.
static RECORDERS: LazyLock<Vec<&'static dyn SettingsRecorder>> = LazyLock::new(|| {
    let mut bag = RecorderBag::default();
    dispatch_actions(|action: &DeclareSettingsRecorders| (action.f)(&mut bag));
    bag.recorders
});

pub(crate) fn recorders() -> &'static [&'static dyn SettingsRecorder] {
    &RECORDERS
}
