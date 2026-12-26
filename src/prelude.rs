//! *Prelude* de PageTop.

// RE-EXPORTED.

pub use crate::PAGETOP_VERSION;

pub use crate::{async_trait, builder_fn, builder_impl, html, main, settings, test};

pub use crate::{AutoDefault, BoxError, CowStr, Getters, StaticResources, UniqueId, Weight};

// MACROS.

// crate::locale
pub use crate::{include_locales, t};
// crate::web
pub use crate::serve_static_files;
// crate::core::action
pub use crate::actions;
// crate::core::theme
pub use crate::{render_component, setup_component};

// API.

pub use crate::util;

pub use crate::config;
pub use crate::config::{LazySettings, LoadSettings};

pub use crate::global;

pub use crate::trace;

pub use crate::html::*;

pub use crate::locale::*;

pub use crate::datetime::*;

pub use crate::web::{
    self, Endpoint, HttpRequest, IntoResponse, Layers, Response, Router, Routes, StaticFiles,
};

pub use crate::core::{AnyCast, AnyInfo, TypeInfo};

pub use crate::core::action::*;
pub use crate::core::component::*;
pub use crate::core::extension::*;
pub use crate::core::theme::*;

pub use crate::admin::*;

pub use crate::auth::*;

pub use crate::response::*;

pub use crate::base::action;
pub use crate::base::component::*;
pub use crate::base::theme;

pub use crate::app::Application;
