//! Acciones para que otras extensiones aporten contenido a la ficha de un registro.
//!
//! La extensión dueña de una entidad pinta su ficha (los datos de un equipo, de un usuario...) y
//! las extensiones que dependen de ella le añaden bloques de contenido y botones con
//! [`ExtendRecord`], sin que la dueña las conozca. Así, una extensión de periféricos puede mostrar
//! los de cada equipo en la ficha del equipo, aunque la de equipos no sepa que existen.
//!
//! La dueña declara un tipo que identifica su ficha, normalmente con la clave del registro y, si le
//! conviene, los datos que ya ha leído para pintarla. Cada [`ExtendRecord<R>`] sólo se aplica a las
//! fichas de tipo `R`. Al pintar la ficha, la dueña reúne las aportaciones con
//! [`RecordParts::collect()`] y coloca el contenido y los botones donde le corresponda.
//!
//! Cada aportación es un componente que comprueba al renderizarse los permisos que necesita para
//! mostrar su información, y no pinta nada si le faltan o no tiene qué mostrar. Como las acciones
//! son síncronas, la que tenga que consultar la base de datos lo hace en el `prepare()` de su
//! componente.
//!
//! # Ejemplo
//!
//! ```rust,no_run
//! use pagetop::prelude::*;
//!
//! // Extensión de equipos: el tipo que identifica la ficha de un equipo.
//! pub struct ComputerRecord {
//!     pub id: i32,
//! }
//!
//! // Al pintar la ficha.
//! async fn computer_view(request: HttpRequest, id: i32) -> Result<Markup, ErrorPage> {
//!     let parts = action::record::RecordParts::collect(&ComputerRecord { id });
//!     let (content, actions) = parts.into_parts();
//!     Page::new(request)
//!         .with_child(Block::new().with_child(ChildOp::AddMany(content)))
//!         .with_child(Flex::buttons().with_child(ChildOp::AddMany(actions)))
//!         .render()
//!         .await
//! }
//!
//! // Extensión de periféricos, que depende de la de equipos.
//! fn computer_parts(parts: &mut action::record::RecordParts, computer: &ComputerRecord) {
//!     let id = computer.id;
//!     parts.add_content(Html::with(move |_| html! { p { "Peripherals of " (id) } }));
//! }
//!
//! pub struct Peripherals;
//!
//! #[async_trait]
//! impl Extension for Peripherals {
//!     fn actions(&self) -> Vec<ActionBox> {
//!         actions![action::record::ExtendRecord::<ComputerRecord>::new(computer_parts)]
//!     }
//! }
//! ```

use crate::Weight;
use crate::core::action::{ActionDispatcher, dispatch_actions};
use crate::core::component::{Child, Component};

// **< RecordParts >********************************************************************************

/// Aportaciones a la ficha de un registro, reunidas con [`RecordParts::collect()`].
///
/// Guarda por separado el contenido (bloques que se muestran con los datos de la ficha) y los
/// botones (que se añaden a los de la propia ficha), cada uno en el orden de peso de las acciones
/// que los aportan y, a igual peso, en el de registro.
pub struct RecordParts {
    content: Vec<Child>,
    actions: Vec<Child>,
}

impl RecordParts {
    /// Reúne las aportaciones de todas las acciones [`ExtendRecord<R>`] a la ficha `record`.
    pub fn collect<R: 'static>(record: &R) -> Self {
        let mut parts = RecordParts {
            content: Vec::new(),
            actions: Vec::new(),
        };
        // Sin referente: `ExtendRecord<R>` es un tipo distinto para cada `R`, y el registro de
        // acciones ya las separa por su tipo concreto.
        dispatch_actions(|action: &ExtendRecord<R>| (action.f)(&mut parts, record));
        parts
    }

    /// Añade un bloque de contenido a la ficha.
    ///
    /// El componente se renderiza con la petición en curso: debe comprobar por sí mismo los
    /// permisos que necesita para mostrar su información y no pintar nada si le faltan.
    pub fn add_content(&mut self, component: impl Component) {
        self.content.push(Child::with(component));
    }

    /// Añade un botón junto a los de la propia ficha. Igual que el contenido, debe comprobar sus
    /// permisos al renderizarse.
    pub fn add_action(&mut self, component: impl Component) {
        self.actions.push(Child::with(component));
    }

    /// Devuelve el contenido y los botones aportados, en ese orden, para colocarlos en la ficha (p.
    /// ej. con [`ChildOp::AddMany`](crate::core::component::ChildOp::AddMany)).
    pub fn into_parts(self) -> (Vec<Child>, Vec<Child>) {
        (self.content, self.actions)
    }
}

// **< ExtendRecord >*******************************************************************************

/// Tipo de función para aportar contenido a una ficha de tipo `R` (ver [`ExtendRecord`]).
pub type FnActionExtendRecord<R> = fn(parts: &mut RecordParts, record: &R);

/// Acción para aportar bloques de contenido y botones a las fichas de tipo `R`.
///
/// Se despacha cada vez que la extensión dueña de `R` reúne las aportaciones a una de sus fichas
/// con [`RecordParts::collect()`]. Las aportaciones se ordenan por peso (`with_weight()`, menor
/// antes). Ver el [módulo](self).
pub struct ExtendRecord<R: 'static> {
    f: FnActionExtendRecord<R>,
    weight: Weight,
}

impl<R: 'static> ActionDispatcher for ExtendRecord<R> {
    fn weight(&self) -> Weight {
        self.weight
    }
}

impl<R: 'static> ExtendRecord<R> {
    /// Permite [registrar](crate::core::extension::Extension::actions) una nueva acción
    /// [`FnActionExtendRecord`] para las fichas de tipo `R`.
    pub fn new(f: FnActionExtendRecord<R>) -> Self {
        ExtendRecord { f, weight: 0 }
    }

    /// Opcional. Acciones con pesos más bajos se aplican antes. Se pueden usar valores negativos.
    pub fn with_weight(mut self, value: Weight) -> Self {
        self.weight = value;
        self
    }
}
