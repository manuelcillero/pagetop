//! Definiciones para crear contenedores de componentes ([`Container`]).
//!
//! El ancho del contenedor se establece con [`Container::with_width()`], usando [`Width`]; por
//! ejemplo, [`Width::Responsive`] aplica los anchos máximos predefinidos de Bootstrap para cada
//! punto de corte. Sin él, el contenedor no tiene ancho máximo ni relleno lateral: las plantillas de
//! Bootsier ya los aplican a toda la página, con el ancho del ajuste
//! [`max_width`](crate::config::BootsierSettings::max_width).
//!
//! También se pueden aplicar al componente clases predefinidas para:
//!
//! - Modificar el color de fondo ([`Bg`](crate::theme::class::Bg)).
//! - Definir la apariencia del texto ([`Text`](crate::theme::class::Text)).
//! - Establecer bordes ([`Border`](crate::theme::class::Border)).
//! - Redondear las esquinas ([`Rounded`](crate::theme::class::Rounded)).
//!
//! Con un color de fondo o un borde, un contenedor sin ancho necesita su propio relleno
//! ([`Padding`](pagetop::html::Padding)) para separar el contenido de sus bordes.
//!
//! ```rust,no_run
//! use pagetop::prelude::*;
//! use pagetop_bootsier::theme::*;
//!
//! let main = bs::Container::main()
//!     .with_id("main-page")
//!     .with_width(bs::container::Width::From(Breakpoint::Lg))
//!     .with_prop(PropsOp::add_classes(class::Bg::with(BootsierColors::Light)))
//!     .with_prop(PropsOp::add_classes(class::Text::with(BootsierColors::Dark)))
//!     .with_prop(PropsOp::add_classes(class::Border::with(ScaleSize::One)))
//!     .with_prop(PropsOp::add_classes(class::Rounded::new()));
//! ```

pub use pagetop::base::component::container::{Container, Kind, Width};
