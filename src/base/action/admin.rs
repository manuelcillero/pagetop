//! Acciones para declarar las piezas que componen el panel de administración.
//!
//! Cada extensión aporta sus secciones y páginas al panel de administración con estas acciones, sin
//! depender de ninguna otra extensión, y PageTop las reúne al arrancar en el registro del panel
//! ([`AdminRegistry`](crate::admin::AdminRegistry)). El resto del panel está en el módulo
//! [`admin`](crate::admin).

use crate::admin::{AdminPageBag, AdminSectionBag};

/// Tipo de función para declarar secciones del panel de administración.
pub type FnActionDeclareAdminSections = fn(bag: &mut AdminSectionBag);

/// Tipo de función para declarar páginas del panel de administración.
pub type FnActionDeclareAdminPages = fn(bag: &mut AdminPageBag);

mod declare_admin_sections;
pub use declare_admin_sections::*;

mod declare_admin_pages;
pub use declare_admin_pages::*;
