//! Acciones predefinidas para intervenir en el funcionamiento de PageTop.
//!
//! Se agrupan por ámbito, para el renderizado de páginas ([`page`]) y componentes ([`component`]),
//! para extender el tratamiento de usuarios y permisos ([`auth`]), mantener el panel de
//! administración ([`admin`]), aportar contenido a la ficha de un registro de otra extensión
//! ([`record`]) y atender lo que el usuario elige en los listados ([`list`]). Todas se declaran
//! igual, con su constructor `new()` en
//! [`Extension::actions()`](crate::core::extension::Extension::actions), y se escriben con la ruta
//! de su ámbito, por ejemplo `action::page::BeforeRenderBody` o `action::auth::CheckPermission`.

pub mod component;

pub mod page;

pub mod auth;

pub mod admin;

pub mod record;

pub mod list;
