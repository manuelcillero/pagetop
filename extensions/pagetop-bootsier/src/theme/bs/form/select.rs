//! Definiciones para crear listas de selección y campos de texto con sugerencias.
//!
//! Incluye también los selectores de idioma ([`Language`]), tema ([`Theme`]) y zona horaria
//! ([`Timezone`]), con sus opciones ya preparadas.

use pagetop::prelude::*;

pub use pagetop::base::component::form::select::{
    Autocomplete, Entry, Field, Group, Item, Language, Match, Theme, Timezone,
};

const EXTRA_FLOATING_LABEL: &str = "bootsier.form.select.floating_label";

/// Extensión de Bootsier para [`form::select::Field`].
///
/// Proporciona soporte para **etiquetas flotantes** (*floating label*). La etiqueta flotante se
/// superpone al control mientras no hay ninguna opción seleccionada y permanece flotante cuando hay
/// una selección activa.
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// use pagetop_bootsier::theme::*;
///
/// let language = bs::form::select::Field::new()
///     .with_name("language")
///     .with_label(Lc::n("Language"))
///     .with_floating_label(true)
///     .with_list([
///         ("", Lc::n("— Choose —")),
///         ("es", Lc::n("Spanish")),
///         ("en", Lc::n("English")),
///     ]);
/// ```
#[builder_impl]
pub trait SelectBsExt {
    /// Establece si la etiqueta se muestra flotante sobre el campo.
    ///
    /// Cuando está activo, la etiqueta se superpone al control y permanece flotante siempre que
    /// haya una opción visible.
    ///
    /// Si se usa la etiqueta flotante, se anulan los valores establecidos con
    /// [`with_multiple()`](form::select::Field::with_multiple) y
    /// [`with_rows()`](form::select::Field::with_rows) antes del renderizado.
    fn with_floating_label(self, floating: bool) -> Self;
}

#[builder_impl]
impl SelectBsExt for Field {
    fn with_floating_label(mut self, floating: bool) -> Self {
        self.alter_prop(PropsOp::set_extra(EXTRA_FLOATING_LABEL, floating));
        self
    }
}

// **< Field SETUP >********************************************************************************

pub(crate) fn setup(field: &mut Field) {
    if field.props().extra_or(EXTRA_FLOATING_LABEL, false) {
        field.alter_prop(PropsOp::add_classes("form-floating"));
        field.alter_multiple(false);
        field.alter_rows(None::<u16>);
    } else {
        field.alter_prop(PropsOp::remove_classes("form-floating"));
    }
}

// **< Field RENDER >*******************************************************************************

pub(crate) async fn render(field: &Field, cx: &mut Context) -> Result<Markup, ComponentError> {
    let container_id = field.id();
    let select_id = container_id.as_deref().map(|id| util::join!(id, "-select"));
    let help = form::parts::Help::new(field.help(), select_id.as_deref());
    let warning = form::parts::Warning::new(field.warning(), select_id.as_deref());
    // El texto de ayuda y el aviso describen el campo, en ese orden.
    let described_by = util::join_pair!(
        help.id().unwrap_or_default(),
        " ",
        warning.id().unwrap_or_default()
    );
    let notice = warning.render(cx).await;
    let floating = field.props().extra_or(EXTRA_FLOATING_LABEL, false);
    let label = form::parts::Label::new(field.label(), select_id.as_deref())
        .with_required(*field.required());
    Ok(html! {
        div (field.props().unpack(cx)) {
            @if !floating { (label.render(cx)) }
            select
                id=[select_id.as_deref()]
                aria-describedby=[util::non_blank(&described_by)]
                class="form-select"
                name=[field.name().as_deref()]
                multiple[*field.multiple()]
                size=[field.rows()]
                autocomplete=(field.autocomplete())
                autofocus[*field.autofocus()]
                required[*field.required()]
                disabled[*field.disabled()]
            {
                @for entry in field.entries() {
                    @match entry {
                        form::select::Entry::Item(opt) => {
                            option
                                value=(opt.value().as_deref().unwrap_or(""))
                                selected[field.is_selected(opt)]
                                disabled[*opt.disabled()]
                            {
                                (opt.label().markup(cx))
                            }
                        }
                        form::select::Entry::Group(group) => {
                            optgroup
                                label=[group.label().lookup(cx)]
                                disabled[*group.disabled()]
                            {
                                @for opt in group.items() {
                                    option
                                        value=(opt.value().as_deref().unwrap_or(""))
                                        selected[field.is_selected(opt)]
                                        disabled[*opt.disabled()]
                                    {
                                        (opt.label().markup(cx))
                                    }
                                }
                            }
                        }
                    }
                }
            }
            @if floating { (label.render(cx)) }
            (help.render(cx))
            (notice)
        }
    })
}
