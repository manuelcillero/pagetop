use super::{AdminPage, AdminSection};

/// Bolsa de secciones para [`DeclareAdminSections`].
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

/// Bolsa de páginas para [`DeclareAdminPages`].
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
