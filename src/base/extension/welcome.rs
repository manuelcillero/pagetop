use crate::prelude::*;

/// Página de bienvenida de PageTop.
///
/// Se registra automáticamente cuando la aplicación arranca sin extensión raíz. Muestra una página
/// de bienvenida de PageTop en la ruta raíz (`/`) usando el componente [`Intro`].
///
/// También puede incluirse explícitamente como dependencia de la extensión raíz o de cualquier otra
/// extensión dentro de la estructura de la aplicación.
///
/// Resulta útil en demos o para comprobar rápidamente que el servidor ha arrancado correctamente.
pub struct Welcome;

#[async_trait]
impl Extension for Welcome {
    fn name(&self) -> Lc {
        Lc::l("welcome_extension_name")
    }

    fn description(&self) -> Lc {
        Lc::l("welcome_extension_description")
    }

    fn configure_router(&self, routes: Routes) -> Routes {
        routes.public_route("/", web::get(home))
    }
}

async fn home(request: HttpRequest) -> Result<Markup, ErrorPage> {
    Page::new(request)
        .with_title(Lc::l("welcome_title"))
        .with_child(
            Intro::new()
                .with_child(
                    Block::new()
                        .with_title(Lc::l("welcome_status_title"))
                        .with_child(Html::with(move |cx| {
                            html! {
                                p class="intro-text-lead" {
                                    (Lc::l("welcome_status_1").markup(cx))
                                }
                                p class="intro-text-lead" {
                                    (Lc::l("welcome_status_2").markup(cx))
                                }
                            }
                        })),
                )
                .with_child(
                    Block::new()
                        .with_title(Lc::l("welcome_start_title"))
                        .with_child(Html::with(|cx| {
                            html! {
                                p class="intro-text-lead" {
                                    (Lc::l("welcome_start_1").markup(cx))
                                }
                                p class="intro-text-lead" {
                                    (Lc::l("welcome_start_2").markup(cx))
                                }
                            }
                        })),
                ),
        )
        .render()
        .await
}
