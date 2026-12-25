use crate::prelude::*;

/// Marco de las páginas de administración, alrededor de [`CoreRegions::Content`].
///
/// Muestra, para la ruta de la petición actual, el *breadcrumb* del panel, el título de la página
/// ([`Contextual::title()`]) y, después, el contenido. Si la página no tiene título, usa el de la
/// página declarada para esa ruta, también en el `<title>` del documento:
///
/// ```html
/// <nav class="breadcrumb">...</nav>
/// <header class="admin-header">
///   <h1 class="admin-page-title">Title</h1>
/// </header>
/// <div class="admin-content">...</div>
/// ```
///
/// La plantilla [`CoreTemplates::Admin`] lo muestra en lugar de la región `Content`, así que un
/// *handler* sólo tiene que crear la página con [`Page::admin()`], darle título y añadir su
/// contenido. Un tema puede capturarlo en [`Theme::render_component()`] para darle otro aspecto,
/// pero entonces le corresponde mostrar también la región `Content`
/// ([`layout::Region::content()`](crate::base::component::layout::Region::content)).
///
/// Para una ruta que no es una página declarada (p. ej. la edición de un elemento de un listado),
/// las migas enlazan con la página declarada más cercana que la contiene.
///
/// [`Page::admin()`]: crate::response::Page::admin
/// [`Theme::render_component()`]: crate::core::theme::Theme::render_component
#[derive(AutoDefault, Clone, Debug)]
pub struct AdminFrame;

#[async_trait]
impl Component for AdminFrame {
    fn new() -> Self {
        Self
    }

    async fn prepare(&self, cx: &mut Context) -> Result<Markup, ComponentError> {
        // Ruta de la petición relativa a la raíz del panel, como se guarda en el registro.
        let path = cx
            .request()
            .and_then(|r| strip_admin_path(r.path()))
            .unwrap_or_default()
            .to_owned();

        // Sin título propio, la página declarada aporta el suyo, también al `<head>` (que se
        // renderiza después del `<body>`).
        if cx.title().is_none()
            && let Some(page) = AdminRegistry::global().page(&path)
        {
            cx.alter_title(page.title().clone());
        }

        let breadcrumbs = breadcrumbs(cx, &path).render(cx).await;
        let content = layout::Region::content().render(cx).await;
        let title = cx.title().markup(cx);

        Ok(html! {
            (breadcrumbs)
            @if !title.is_empty() {
                header class="admin-header" {
                    h1 class="admin-page-title" { (title) }
                }
            }
            div class="admin-content" {
                (content)
            }
        })
    }
}

// Inicio del panel, sección (con la suya antes, si es una subsección) y página de la ruta. La
// última miga es la página actual, sin enlace.
fn breadcrumbs(cx: &Context, path: &str) -> Breadcrumb {
    if path.is_empty() {
        return Breadcrumb::new().with_crumb(breadcrumb::Crumb::current(Lc::l("admin_dashboard")));
    }
    let registry = AdminRegistry::global();
    let mut bc = Breadcrumb::new().with_crumb(breadcrumb::Crumb::new(
        Lc::l("admin_dashboard"),
        admin_path(""),
    ));
    let parent = |bc: Breadcrumb, section: &AdminSection| match section
        .parent()
        .and_then(|key| registry.section(key))
    {
        Some(parent) => bc.with_crumb(breadcrumb::Crumb::new(
            parent.title().clone(),
            admin_path(parent.path()),
        )),
        None => bc,
    };
    if let Some(page) = registry.nearest_page(path) {
        if let Some(section) = registry.section(page.section()) {
            bc = parent(bc, section).with_crumb(breadcrumb::Crumb::new(
                section.title().clone(),
                admin_path(section.path()),
            ));
        }
        if page.path() == path {
            bc = bc.with_crumb(breadcrumb::Crumb::current(page.title().clone()));
        } else {
            bc = bc.with_crumb(breadcrumb::Crumb::new(
                page.title().clone(),
                admin_path(page.path()),
            ));
            if !cx.title().is_none() {
                bc = bc.with_crumb(breadcrumb::Crumb::current(cx.title().clone()));
            }
        }
    } else if let Some(section) = registry.section_by_path(path) {
        // La ruta es la propia sección (su página de aterrizaje), no una página declarada en ella.
        bc = parent(bc, section).with_crumb(breadcrumb::Crumb::current(section.title().clone()));
    }
    bc
}
