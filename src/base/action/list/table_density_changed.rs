use crate::prelude::*;

use super::FnActionTableDensityChanged;

use std::ops::ControlFlow;

/// Acción que se ejecuta cuando el usuario elige otra densidad en el selector de un [`ListView`].
///
/// Sin ella, la densidad elegida dura lo que la sesión del navegador (ver
/// [Densidad de la tabla](ListView#densidad-de-la-tabla)). La registra una extensión que quiera
/// conservarla más tiempo, normalmente en la cuenta del usuario, para dársela después en cada
/// petición con [`CurrentUser::with_table_density()`].
///
/// Sólo si alguna extensión la registra, el selector avisa al servidor de cada cambio, con una
/// petición `POST` a una ruta del núcleo que la despacha; sin ninguna, la ruta ni se monta. Como
/// las demás acciones, es síncrona: la que guarde la densidad en una base de datos debe lanzar su
/// propia tarea.
///
/// # Ejemplo
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// fn remember_density(request: &HttpRequest, density: table::Density) {
///     if let Some(user_id) = request.extension::<CurrentUser>().and_then(CurrentUser::id) {
///         // Guarda `density.as_str()` en la cuenta `user_id`, en una tarea propia.
///     }
/// }
///
/// pub struct MyAccounts;
///
/// #[async_trait]
/// impl Extension for MyAccounts {
///     fn actions(&self) -> Vec<ActionBox> {
///         actions![action::list::TableDensityChanged::new(remember_density)]
///     }
/// }
/// ```
///
/// [`CurrentUser::with_table_density()`]: crate::auth::CurrentUser::with_table_density
pub struct TableDensityChanged {
    f: FnActionTableDensityChanged,
    weight: Weight,
}

impl ActionDispatcher for TableDensityChanged {
    fn weight(&self) -> Weight {
        self.weight
    }
}

impl TableDensityChanged {
    /// Permite [registrar](Extension::actions) una nueva acción [`FnActionTableDensityChanged`].
    pub fn new(f: FnActionTableDensityChanged) -> Self {
        TableDensityChanged { f, weight: 0 }
    }

    /// Opcional. Acciones con pesos más bajos se aplican antes. Se pueden usar valores negativos.
    pub fn with_weight(mut self, value: Weight) -> Self {
        self.weight = value;
        self
    }

    // Si alguna extensión ha registrado la acción: sólo entonces se monta la ruta y el selector
    // avisa de cada cambio.
    pub(crate) fn is_registered() -> bool {
        let mut registered = false;
        try_dispatch_actions(|_: &Self| {
            registered = true;
            ControlFlow::Break(())
        });
        registered
    }

    // Despacha las acciones con la densidad elegida.
    #[inline]
    pub(crate) fn dispatch(request: &HttpRequest, density: table::Density) {
        dispatch_actions(|action: &Self| (action.f)(request, density));
    }
}
