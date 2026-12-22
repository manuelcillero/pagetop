use crate::prelude::*;

/// Aviso de un campo de formulario.
///
/// Muestra, debajo del control, algo que conviene saber de su valor y que no impide enviar el
/// formulario, como que la opción elegida ya no está activa. Lleva un icono de aviso
/// ([`icon::Core::ExclamationTriangle`]) y un identificador para que el control lo enlace con
/// `aria-describedby`, como el texto de ayuda ([`Help`](super::Help)). Se renderiza con
/// [`render()`](Self::render), que genera un `<div>` con las clases `form-text form-warning`, o
/// nada si el texto es [`Lc::none()`].
///
/// El campo que lo muestra añade a su contenedor la clase `form-field-warning`, para que el tema
/// destaque también el control (su borde, en Basic y en Bootsier). No lo marca como no válido
/// (`aria-invalid`): el valor se puede enviar.
///
/// # Ejemplo
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// # async fn render(warning: &Lc, input_id: Option<&str>, cx: &mut Context) -> Markup {
/// let warning = form::parts::Warning::new(warning, input_id);
/// let notice = warning.render(cx).await;
/// html! {
///     input type="text" id=[input_id] aria-describedby=[warning.id()];
///     (notice)
/// }
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct Warning<'a> {
    text: &'a Lc,
    id: Option<String>,
}

impl<'a> Warning<'a> {
    /// Aviso `warning` con el identificador `{anchor_id}-warning`.
    ///
    /// `anchor_id` es el identificador del control. Sin él, el aviso se muestra igual, pero sin
    /// identificador.
    pub fn new(warning: &'a Lc, anchor_id: Option<&str>) -> Self {
        // Como en `Help`: sin texto o sin identificador del control no se deja una referencia rota.
        let id = anchor_id
            .filter(|_| !warning.is_none())
            .map(|anchor_id| util::join!(anchor_id, "-warning"));
        Self { text: warning, id }
    }

    /// Devuelve el identificador para `aria-describedby`.
    ///
    /// Es `None` si el texto es [`Lc::none()`] o si no se indicó `anchor_id`.
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// Renderiza el aviso traducido al idioma del contexto, con su icono.
    ///
    /// El icono lo puede sustituir el tema por el de su conjunto, y por eso es asíncrono: se llama
    /// antes de [`html!`] y se inserta su resultado.
    pub async fn render(&self, cx: &mut Context) -> Markup {
        if self.text.is_none() {
            return html! {};
        }
        let icon = Icon::with(icon::Core::ExclamationTriangle).render(cx).await;
        // Se genera el elemento aunque falte la traducción, para que `id()` no quede sin destino.
        html! {
            div id=[self.id()] class="form-text form-warning" {
                (icon) " " (self.text.lookup(cx).unwrap_or_default())
            }
        }
    }
}
