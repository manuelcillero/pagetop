use super::{AdminPage, AdminSection};

/// Secciones del panel declaradas por las extensiones. Ver [`DeclareAdminSections`].
///
/// [`DeclareAdminSections`]: crate::base::action::admin::DeclareAdminSections
pub struct AdminSectionBag {
    pub(super) sections: Vec<AdminSection>,
}

impl AdminSectionBag {
    /// Añade una sección al registro.
    pub fn add(&mut self, section: AdminSection) {
        self.sections.push(section);
    }
}

/// Páginas del panel declaradas por las extensiones. Ver [`DeclareAdminPages`].
///
/// [`DeclareAdminPages`]: crate::base::action::admin::DeclareAdminPages
pub struct AdminPageBag {
    pub(super) pages: Vec<AdminPage>,
}

impl AdminPageBag {
    /// Añade una página al registro.
    pub fn add(&mut self, page: AdminPage) {
        self.pages.push(page);
    }
}
