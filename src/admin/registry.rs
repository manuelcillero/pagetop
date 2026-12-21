use crate::auth::{PermissionRef, PermissionRegistry};
use crate::base::action::admin::{DeclareAdminPages, DeclareAdminSections};
use crate::base::component::{Icon, icon};
use crate::core::component::{Context, Contextual};
use crate::locale::Lc;
use crate::{Getters, Weight, builder_impl, trace, util};

use super::bag::{AdminPageBag, AdminSectionBag};

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::OnceLock;

// **< AdminSection >*******************************************************************************

/// Sección del panel de administración (agrupa páginas en la navegación y en el *dashboard*).
///
/// Una sección no tiene permiso propio: se muestra a quien pueda acceder a alguna de sus páginas, o
/// a las de sus subsecciones, y se oculta si no le queda ninguna. Una sección declarada con la
/// misma clave que otra anterior la sustituye.
///
/// Una sección puede ser **subsección** de otra ([`with_parent()`](Self::with_parent)): no tiene
/// tarjeta en el *dashboard* ni desplegable en la navegación, sino que aparece dentro de los de su
/// sección, con su título y sus páginas, después de las propias de ésta. Sólo hay un nivel.
///
/// ```rust
/// # use pagetop::prelude::*;
/// let section = AdminSection::new("tools", Lc::n("Tools")).with_weight(35);
/// assert_eq!(section.path(), "tools");
/// ```
#[derive(Clone, Getters)]
pub struct AdminSection {
    /// Devuelve el identificador único de la sección (p. ej. `"config"`).
    key: String,
    /// Devuelve la ruta de la sección, relativa a la raíz del panel (p. ej. `"config"`).
    path: String,
    /// Devuelve el título visible en la navegación.
    title: Lc,
    /// Devuelve el peso para ordenar las secciones (menor = antes).
    #[getters(copy)]
    weight: Weight,
    /// Devuelve el icono que acompaña al título en el inicio del panel (si lo tiene).
    icon: Option<Icon>,
    #[getters(skip)]
    parent: Option<String>,
}

impl AdminSection {
    /// Devuelve la clave de la sección a la que pertenece, si es una subsección.
    pub fn parent(&self) -> Option<&str> {
        self.parent.as_deref()
    }
}

#[builder_impl]
impl AdminSection {
    /// Crea una sección con su clave y su título. Su ruta es la propia clave y su peso, 0.
    pub fn new(key: impl Into<String>, title: Lc) -> Self {
        let key = key.into();
        AdminSection {
            path: relative(key.clone()),
            key,
            title,
            weight: 0,
            icon: None,
            parent: None,
        }
    }

    // **< AdminSection BUILDER >*******************************************************************

    /// Establece la ruta de la sección, relativa a la raíz del panel, si no es la propia clave.
    pub fn with_path(mut self, path: impl Into<String>) -> Self {
        self.path = relative(path.into());
        self
    }

    /// Establece el título de la sección.
    pub fn with_title(mut self, title: Lc) -> Self {
        self.title = title;
        self
    }

    /// Establece el peso de la sección.
    pub fn with_weight(mut self, weight: Weight) -> Self {
        self.weight = weight;
        self
    }

    /// Asigna o quita el icono que acompaña al título de la sección en el inicio del panel. La
    /// navegación del panel ([`Nav::admin()`](crate::base::component::Nav::admin)) no lo muestra,
    /// para que los títulos de las secciones ocupen menos.
    pub fn with_icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// Hace de la sección una subsección de la sección con la clave indicada, entre cuyas
    /// subsecciones se ordena por su peso.
    ///
    /// Su ruta, su página con sus páginas y los permisos no cambian; las migas de pan de sus
    /// páginas pasan por las dos secciones. Si esa sección no existe, PageTop la crea vacía, con
    /// la clave como título y el menor peso de sus subsecciones, y lo avisa al arrancar; si es a
    /// su vez una subsección, ésta se queda como una sección más, también con un aviso. Una
    /// aplicación que la quiera en otro sitio la vuelve a declarar con la misma clave.
    ///
    /// ```rust
    /// # use pagetop::prelude::*;
    /// let places = AdminSection::new("places", Lc::n("Places")).with_parent("config");
    /// assert_eq!(places.parent(), Some("config"));
    /// ```
    pub fn with_parent(mut self, key: impl Into<String>) -> Self {
        self.parent = Some(key.into());
        self
    }
}

// **< AdminPage >**********************************************************************************

/// Página del panel de administración.
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// # struct ToolsPermission;
/// # impl Permission for ToolsPermission {
/// #     fn key(&self) -> CowStr { "tools:export".into() }
/// # }
/// let page = AdminPage::new("config/export", "config", Lc::n("Export"), &ToolsPermission)
///     .with_description(Lc::n("Export site data."));
/// ```
#[derive(Clone, Getters)]
pub struct AdminPage {
    /// Devuelve la ruta de la página, relativa a la raíz del panel (p. ej. `"config/site"`).
    path: String,
    /// Devuelve la clave de la sección a la que pertenece.
    section: String,
    /// Devuelve el título visible en la navegación y en el encabezado de la página.
    title: Lc,
    /// Devuelve la descripción breve para el *dashboard* y las páginas de sección, o
    /// [`Lc::none()`] si no tiene.
    description: Lc,
    /// Devuelve el peso dentro de la sección (menor = antes).
    #[getters(copy)]
    weight: Weight,
    /// Devuelve el permiso requerido para acceder a la página: decide si se muestra en la
    /// navegación, y si se muestra su sección, y lo exigen su ruta y las que cuelgan de ella
    /// ([`Routes::admin_route()`](crate::web::Routes::admin_route)).
    #[getters(copy)]
    permission: PermissionRef,
    /// Devuelve el icono que acompaña al título en la navegación y en las listas de páginas del
    /// panel (si lo tiene).
    icon: Option<Icon>,
}

#[builder_impl]
impl AdminPage {
    /// Crea una página con su ruta relativa a la raíz del panel, la clave de su sección, su título
    /// y el permiso para acceder a ella. No tiene descripción y su peso es 0.
    ///
    /// La ruta no puede quedar vacía, porque la raíz del panel es el *dashboard*: una página sin
    /// ruta no se registra y se avisa al arrancar.
    pub fn new(
        path: impl Into<String>,
        section: impl Into<String>,
        title: Lc,
        permission: PermissionRef,
    ) -> Self {
        AdminPage {
            path: relative(path.into()),
            section: section.into(),
            title,
            description: Lc::none(),
            weight: 0,
            permission,
            icon: None,
        }
    }

    // **< AdminPage BUILDER >**********************************************************************

    /// Establece el título de la página.
    pub fn with_title(mut self, title: Lc) -> Self {
        self.title = title;
        self
    }

    /// Establece la descripción breve de la página.
    pub fn with_description(mut self, description: Lc) -> Self {
        self.description = description;
        self
    }

    /// Establece el peso de la página dentro de su sección.
    pub fn with_weight(mut self, weight: Weight) -> Self {
        self.weight = weight;
        self
    }

    /// Asigna o quita el icono que acompaña al título de la página en la navegación del panel
    /// ([`Nav::admin()`](crate::base::component::Nav::admin)) y en las listas de páginas del
    /// inicio del panel y de su sección.
    ///
    /// Con un icono del conjunto de PageTop ([`icon::Core`](crate::base::component::icon::Core)),
    /// la extensión no depende de ningún tema y cada tema puede mostrar el equivalente del suyo.
    pub fn with_icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    // **< AdminPage GETTERS >**********************************************************************

    /// Devuelve `true` si el usuario actual puede acceder a esta página.
    ///
    /// Sirve para decidir qué se muestra; las rutas de la página ya exigen su permiso (ver el
    /// [módulo](crate::admin)).
    pub fn is_accessible(&self, cx: &Context) -> bool {
        cx.has_permission(self.permission)
    }
}

// **< AdminRegistry >******************************************************************************

/// Registro del panel de administración, construido una sola vez al arrancar.
///
/// Reúne lo que declaran las extensiones con las acciones de
/// [`action::admin`](crate::base::action::admin), con todas las rutas relativas a la raíz del
/// panel. Las listas se ordenan por peso al construirlo.
pub struct AdminRegistry {
    // Por peso.
    sections: Vec<AdminSection>,
    // Agrupadas por clave de sección y, en cada una, por peso.
    pages: Vec<AdminPage>,
    // Posición en `pages` de cada página, por su ruta.
    page_index: BTreeMap<String, usize>,
    // Páginas de cada sección en `pages`, por clave de sección.
    section_pages: BTreeMap<String, Range<usize>>,
}

static REGISTRY: OnceLock<AdminRegistry> = OnceLock::new();

static EMPTY_REGISTRY: AdminRegistry = AdminRegistry {
    sections: Vec::new(),
    pages: Vec::new(),
    page_index: BTreeMap::new(),
    section_pages: BTreeMap::new(),
};

impl AdminRegistry {
    /// Devuelve el registro global del panel de administración.
    ///
    /// Fuera de una aplicación, o antes de que ésta registre las acciones de sus extensiones,
    /// devuelve un registro vacío.
    pub fn global() -> &'static AdminRegistry {
        REGISTRY.get().unwrap_or(&EMPTY_REGISTRY)
    }

    /// Devuelve las secciones ordenadas por peso, también las subsecciones (las que tienen
    /// [`parent()`](AdminSection::parent)).
    pub fn sections(&self) -> &[AdminSection] {
        &self.sections
    }

    /// Devuelve las subsecciones de la sección con la clave indicada, ordenadas por peso.
    pub fn subsections<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a AdminSection> {
        self.sections
            .iter()
            .filter(move |s| s.parent.as_deref() == Some(key))
    }

    /// Devuelve la sección con la clave indicada.
    pub fn section(&self, key: &str) -> Option<&AdminSection> {
        self.sections.iter().find(|s| s.key == key)
    }

    // Sección con la ruta indicada; si varias la comparten, la primera por peso.
    pub(crate) fn section_by_path(&self, path: &str) -> Option<&AdminSection> {
        self.sections.iter().find(|s| s.path == path)
    }

    /// Devuelve todas las páginas, agrupadas por la clave de su sección y, en cada grupo, ordenadas
    /// por peso.
    pub fn pages(&self) -> &[AdminPage] {
        &self.pages
    }

    /// Devuelve la página declarada con la ruta indicada, relativa a la raíz del panel.
    pub fn page(&self, path: &str) -> Option<&AdminPage> {
        self.page_index.get(path).map(|&i| &self.pages[i])
    }

    /// Devuelve las páginas de una sección ordenadas por peso.
    pub fn pages_for_section(&self, section_key: &str) -> &[AdminPage] {
        self.section_pages
            .get(section_key)
            .map_or(&[], |range| &self.pages[range.clone()])
    }

    // Página declarada que corresponde a la ruta, o la más cercana que la contiene (`"user/users"`
    // para `"user/users/5/edit"`).
    pub(crate) fn nearest_page(&self, path: &str) -> Option<&AdminPage> {
        let mut candidate = path;
        loop {
            if let Some(page) = self.page(candidate) {
                return Some(page);
            }
            candidate = candidate.rsplit_once('/')?.0;
        }
    }

    // Construye el registro con lo declarado, en orden de declaración, y devuelve también los
    // avisos de las secciones y las páginas que no se registran tal cual. Una sección con la clave
    // de otra anterior la sustituye, y una página con la ruta de otra anterior, también. Una página
    // sin ruta se descarta: la raíz del panel es el *dashboard*, y montar ahí su ruta impediría
    // arrancar. Una subsección de una sección que no existe la crea vacía, para que se siga viendo
    // donde se pensó; y una de otra subsección se queda como sección, porque sólo hay un nivel.
    fn new(sections: Vec<AdminSection>, pages: Vec<AdminPage>) -> (Self, Vec<String>) {
        let mut warnings = Vec::new();

        let mut by_key = BTreeMap::new();
        for s in sections {
            by_key.insert(s.key.clone(), s);
        }
        let parents: BTreeMap<String, bool> = by_key
            .iter()
            .map(|(key, s)| (key.clone(), s.parent.is_some()))
            .collect();
        let mut created = BTreeMap::new();
        for s in by_key.values_mut() {
            let Some(parent) = &s.parent else {
                continue;
            };
            match parents.get(parent) {
                Some(false) => {}
                Some(true) => {
                    warnings.push(format!(
                        "Admin section \"{}\" belongs to \"{parent}\", which is a subsection too, \
                         so it is shown as a section: there is only one level",
                        s.key
                    ));
                    s.parent = None;
                }
                None => {
                    // Donde habría ido la primera de sus subsecciones.
                    let weight = s.weight;
                    created
                        .entry(parent.clone())
                        .and_modify(|p: &mut AdminSection| p.weight = p.weight.min(weight))
                        .or_insert_with(|| {
                            warnings.push(format!(
                                "Admin section \"{}\" belongs to the unknown section \"{parent}\", \
                                 created empty with its key as title: declare it with \
                                 DeclareAdminSections",
                                s.key
                            ));
                            AdminSection::new(parent.clone(), Lc::n(parent.clone()))
                                .with_weight(s.weight)
                        });
                }
            }
        }
        by_key.extend(created);
        let mut sections: Vec<_> = by_key.into_values().collect();
        sections.sort_by_key(|s| s.weight);

        let mut by_path = BTreeMap::new();
        for p in pages {
            if p.path.is_empty() {
                warnings.push(format!(
                    "An admin page of the section \"{}\" has an empty path, ignored: the root of \
                     the panel is the dashboard",
                    p.section
                ));
                continue;
            }
            if let Some(previous) = by_path.insert(p.path.clone(), p) {
                warnings.push(format!(
                    "Admin page \"{}\" is declared more than once; the last declaration wins",
                    previous.path
                ));
            }
        }
        let mut pages: Vec<_> = by_path.into_values().collect();
        pages.sort_by(|a, b| a.section.cmp(&b.section).then(a.weight.cmp(&b.weight)));
        let mut page_index = BTreeMap::new();
        let mut section_pages: BTreeMap<String, Range<usize>> = BTreeMap::new();
        for (i, p) in pages.iter().enumerate() {
            page_index.insert(p.path.clone(), i);
            section_pages
                .entry(p.section.clone())
                .and_modify(|range| range.end = i + 1)
                .or_insert(i..i + 1);
        }

        let registry = AdminRegistry {
            sections,
            pages,
            page_index,
            section_pages,
        };
        (registry, warnings)
    }
}

// **< Construcción del registro >******************************************************************

// Construye el registro despachando las acciones de declaración, después de las secciones
// habituales para que una extensión pueda sustituirlas con la misma clave. Se llama al arrancar,
// justo después de registrar las acciones de las extensiones; si ya está construido (p. ej. por
// otra llamada a `Application::prepare()` en el mismo proceso, como hacen las pruebas), no hace
// nada.
pub(crate) fn build_admin_registry() {
    REGISTRY.get_or_init(|| {
        let mut section_bag = AdminSectionBag {
            sections: default_sections(),
        };
        DeclareAdminSections::dispatch(&mut section_bag);
        let mut page_bag = AdminPageBag { pages: Vec::new() };
        DeclareAdminPages::dispatch(&mut page_bag);

        let (registry, mut warnings) = AdminRegistry::new(section_bag.sections, page_bag.pages);
        warnings.extend(check_references(&registry));
        warnings.extend(check_permissions(&registry, PermissionRegistry::global()));
        for warning in warnings {
            trace::warn!("{warning}");
        }
        registry
    });
}

// Avisos de las referencias por texto que no llevan a nada: la pieza no se mostraría y nada lo
// indicaría. Una sección declarada dos veces no se avisa, porque sustituir una es lo previsto; sí
// dos secciones con la misma ruta, porque sólo la primera por peso tendría página.
fn check_references(registry: &AdminRegistry) -> Vec<String> {
    let mut warnings = Vec::new();
    let mut section_paths: BTreeMap<&str, &str> = BTreeMap::new();
    for section in &registry.sections {
        let first = *section_paths.entry(&section.path).or_insert(&section.key);
        if first != section.key {
            warnings.push(format!(
                "Admin sections \"{first}\" and \"{}\" share the path \"{}\", only the first is \
                 shown on it",
                section.key, section.path
            ));
        }
    }
    for page in &registry.pages {
        if registry.section(&page.section).is_none() {
            warnings.push(format!(
                "Admin page \"{}\" belongs to the unknown section \"{}\", not shown",
                page.path, page.section
            ));
        }
    }
    warnings
}

// Avisos de los permisos que exigen las páginas del panel sin estar en el catálogo: ninguna
// extensión de autenticación podría ofrecerlos para concederlos, y la página sólo la vería quien
// tenga todos los permisos. Uno por permiso, con todas las páginas que lo exigen.
fn check_permissions(registry: &AdminRegistry, catalog: &PermissionRegistry) -> Vec<String> {
    let mut pages: Vec<_> = registry
        .pages
        .iter()
        .filter(|page| !catalog.has(page.permission))
        .collect();
    pages.sort_by_key(|page| &page.path);
    let mut missing: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for page in pages {
        missing
            .entry(page.permission.key().into_owned())
            .or_default()
            .push(util::join!("page \"", &page.path, "\""));
    }
    missing
        .into_iter()
        .map(|(key, pieces)| undeclared_permission(&key, &pieces))
        .collect()
}

// Aviso de un permiso que no está en el catálogo, compartido con las rutas de `Routes`.
pub(crate) fn undeclared_permission(key: &str, required_by: &[String]) -> String {
    format!(
        "Permission \"{key}\" is not declared with DeclarePermissions, so no authentication \
         extension can offer it to be granted (required by {})",
        required_by.join(", ")
    )
}

// Ruta relativa sin `/` al principio ni al final, la forma en que se guardan y se buscan.
fn relative(path: String) -> String {
    let trimmed = path.trim_matches('/');
    if trimmed.len() == path.len() {
        path
    } else {
        trimmed.to_owned()
    }
}

// Secciones habituales del panel, declaradas antes que las de las extensiones.
fn default_sections() -> Vec<AdminSection> {
    #[rustfmt::skip]
    let sections = [
        ("people",    "admin_section_people",    10, icon::Core::People),
        ("structure", "admin_section_structure", 20, icon::Core::Layers),
        ("config",    "admin_section_config",    30, icon::Core::Sliders),
        ("reports",   "admin_section_reports",   40, icon::Core::BarChart),
        ("help",      "admin_section_help",      50, icon::Core::QuestionCircle),
    ];
    sections
        .into_iter()
        .map(|(key, title, weight, icon)| {
            AdminSection::new(key, Lc::l(title))
                .with_weight(weight)
                .with_icon(Icon::with(icon))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CowStr;
    use crate::auth::Permission;

    struct AnyPermission;

    impl Permission for AnyPermission {
        fn key(&self) -> CowStr {
            "test:any".into()
        }
    }

    struct OtherPermission;

    impl Permission for OtherPermission {
        fn key(&self) -> CowStr {
            "test:other".into()
        }
    }

    fn page(path: &str, section: &str) -> AdminPage {
        AdminPage::new(path, section, Lc::n("Page"), &AnyPermission)
    }

    #[test]
    fn duplicated_pages_and_pages_without_path_are_reported() {
        let (registry, warnings) = AdminRegistry::new(
            default_sections(),
            vec![
                page("config/site", "config"),
                page("config/site", "config").with_weight(5),
                page("/", "config"),
            ],
        );
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].contains("\"config/site\" is declared more than once"));
        assert!(warnings[1].contains("\"config\" has an empty path, ignored"));
        assert_eq!(registry.page("config/site").unwrap().weight(), 5);
        assert!(registry.page("").is_none());
    }

    #[test]
    fn lists_are_sorted_by_weight_once() {
        let (registry, _) = AdminRegistry::new(
            default_sections(),
            vec![
                page("config/b", "config").with_weight(2),
                page("people/a", "people"),
                page("config/a", "config").with_weight(1),
                page("config/c", "config").with_weight(1),
            ],
        );
        let paths = |pages: &[AdminPage]| pages.iter().map(|p| p.path.clone()).collect::<Vec<_>>();
        assert_eq!(
            paths(registry.pages_for_section("config")),
            ["config/a", "config/c", "config/b"]
        );
        assert_eq!(paths(registry.pages_for_section("people")), ["people/a"]);
        assert!(registry.pages_for_section("help").is_empty());
        assert_eq!(registry.page("config/b").unwrap().weight(), 2);
    }

    #[test]
    fn references_to_undeclared_pieces_are_reported() {
        let mut sections = default_sections();
        sections.push(AdminSection::new("settings", Lc::n("Settings")).with_path("config"));
        let (registry, _) = AdminRegistry::new(
            sections,
            vec![page("config/site", "config"), page("tools/x", "tools")],
        );

        let warnings = check_references(&registry);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].contains("\"settings\" and \"config\" share the path \"config\""));
        assert!(warnings[1].contains("\"tools/x\" belongs to the unknown section \"tools\""));
    }

    #[test]
    fn subsections_of_missing_or_nested_sections_are_reported() {
        let mut sections = default_sections();
        sections.push(AdminSection::new("places", Lc::n("Places")).with_parent("config"));
        sections.push(AdminSection::new("deep", Lc::n("Deep")).with_parent("places"));
        sections.push(AdminSection::new("self", Lc::n("Self")).with_parent("self"));
        for (key, weight) in [("stock", 45), ("items", 60)] {
            sections.push(
                AdminSection::new(key, Lc::n(key))
                    .with_parent("shop")
                    .with_weight(weight),
            );
        }
        let (registry, warnings) = AdminRegistry::new(sections, vec![]);
        assert_eq!(warnings.len(), 3, "{warnings:?}");
        assert!(warnings[0].contains("\"deep\" belongs to \"places\", which is a subsection too"));
        assert!(warnings[1].contains("\"items\" belongs to the unknown section \"shop\""));
        assert!(warnings[2].contains("\"self\" belongs to \"self\""));

        let parent = |key: &str| registry.section(key).unwrap().parent();
        assert_eq!(parent("places"), Some("config"));
        assert_eq!(parent("deep"), None);
        assert_eq!(parent("self"), None);
        // Created once, where the first of its subsections would have gone.
        let shop = registry.section("shop").unwrap();
        assert_eq!((shop.weight(), shop.parent()), (45, None));
        let keys: Vec<_> = registry.subsections("shop").map(|s| s.key()).collect();
        assert_eq!(keys, ["stock", "items"]);
    }

    #[test]
    fn permissions_missing_from_the_catalog_are_reported_once_each() {
        let (registry, _) = AdminRegistry::new(
            vec![],
            vec![
                page("config/site", "config"),
                page("config/other", "config"),
                AdminPage::new("config/advanced", "config", Lc::n("Page"), &OtherPermission),
            ],
        );

        let mut catalog = PermissionRegistry::default();
        catalog.register(&AnyPermission);
        catalog.register(&OtherPermission);
        assert!(check_permissions(&registry, &catalog).is_empty());

        let warnings = check_permissions(&registry, &PermissionRegistry::default());
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].contains("\"test:any\" is not declared with DeclarePermissions"));
        assert!(warnings[0].contains("page \"config/other\", page \"config/site\""));
        assert!(warnings[1].contains("\"test:other\""));
        assert!(warnings[1].contains("page \"config/advanced\""));
    }
}
