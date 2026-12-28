use pagetop::prelude::*;
use pagetop_bootsier::theme::*;

include_locales!(LOC from "examples/locale");

struct ShowcaseForms;

#[async_trait]
impl Extension for ShowcaseForms {
    fn dependencies(&self) -> Vec<ExtensionRef> {
        vec![&pagetop_aliner::Aliner, &pagetop_bootsier::Bootsier]
    }

    fn configure_router(&self, routes: Routes) -> Routes {
        routes.public_route("/", web::get(showcase_forms).post(showcase_forms))
    }
}

async fn showcase_forms(request: HttpRequest) -> Result<Markup, ErrorPage> {
    Page::new(request)
        .with_child(
            Intro::custom()
                .with_title(t!("title"))
                .with_slogan(t!("slogan"))
                // Bloque 1: casillas, interruptores y botones de opción.
                .with_child(
                    Block::new().with_title(t!("block_selections")).with_child(
                        Form::new()
                            .with_id("form-selections")
                            .with_action("/")
                            .with_method(form::Method::Post)
                            // Casillas e interruptores (form::Checkbox).
                            .with_child(
                                form::Fieldset::new()
                                    .with_legend(t!("fieldset_checkbox"))
                                    .with_help(t!("help_fieldset_checkbox"))
                                    .with_child(
                                        form::Checkbox::new()
                                            .with_name("accept_terms")
                                            .with_label(t!("label_terms"))
                                            .with_required(true),
                                    )
                                    .with_child(
                                        form::Checkbox::new()
                                            .with_name("accept_marketing")
                                            .with_label(t!("label_marketing"))
                                            .with_checked(true)
                                            .with_inline(true),
                                    )
                                    .with_child(
                                        form::Checkbox::new()
                                            .with_name("newsletter")
                                            .with_label(t!("label_newsletter"))
                                            .with_inline(true),
                                    )
                                    .with_child(
                                        form::Checkbox::switch()
                                            .with_name("notifications")
                                            .with_label(t!("label_notifications"))
                                            .with_checked(true)
                                            .with_reverse(true),
                                    )
                                    .with_child(
                                        form::Checkbox::switch()
                                            .with_name("dark_mode")
                                            .with_label(t!("label_dark_mode"))
                                            .with_disabled(true),
                                    ),
                            )
                            // Grupo de casillas de verificación (form::check::Field).
                            .with_child(
                                form::Fieldset::new()
                                    .with_legend(t!("fieldset_checkgroup"))
                                    .with_child(
                                        form::check::Field::new()
                                            .with_name("interests")
                                            .with_label(t!("label_interests"))
                                            .with_help(t!("help_interests"))
                                            .with_list([
                                                ("rust", t!("check_rust")),
                                                ("web", t!("check_web")),
                                                ("ai", t!("check_ai")),
                                            ])
                                            .with_item(
                                                form::check::Item::new("games", t!("check_games"))
                                                    .with_disabled(true),
                                            )
                                            .with_values(["rust"]),
                                    ),
                            )
                            // Botones de opción (form::radio::Field).
                            .with_child(
                                form::Fieldset::new()
                                    .with_legend(t!("fieldset_radio"))
                                    .with_child(
                                        form::radio::Field::new()
                                            .with_name("frequency")
                                            .with_label(t!("label_frequency"))
                                            .with_list([
                                                ("daily", t!("radio_daily")),
                                                ("weekly", t!("radio_weekly")),
                                                ("monthly", t!("radio_monthly")),
                                            ])
                                            .with_item(
                                                form::radio::Item::new("never", t!("radio_never"))
                                                    .with_disabled(true),
                                            )
                                            .with_value("weekly"),
                                    ),
                            )
                            // Campo oculto (form::Hidden).
                            .with_child(form::Hidden::field("origin", "form-selections"))
                            // Botonera de acciones.
                            .with_child(
                                Flex::buttons()
                                    .with_child(
                                        Button::submit(t!("btn_submit"))
                                            .with_style(button::Style::Solid(Intent::Primary)),
                                    )
                                    .with_child(
                                        Button::reset(t!("btn_reset"))
                                            .with_style(button::Style::Outline(Intent::Neutral)),
                                    )
                                    .with_child(
                                        Button::plain(t!("btn_cancel"))
                                            .with_style(button::Style::Link),
                                    ),
                            ),
                    ),
                )
                // Bloque 2: campos de texto, multilínea y rango.
                .with_child(
                    Block::new().with_title(t!("block_text")).with_child(
                        Form::new()
                            .with_id("form-text")
                            .with_action("/")
                            .with_method(form::Method::Post)
                            // Necesaria para enviar los archivos de form::File.
                            .with_enctype(form::Enctype::Multipart)
                            // Campos de texto (form::input::Field).
                            .with_child(
                                form::Fieldset::new()
                                    .with_legend(t!("fieldset_text"))
                                    .with_child(
                                        form::input::Field::text()
                                            .with_name("name")
                                            .with_label(t!("label_name"))
                                            .with_placeholder(t!("placeholder_name"))
                                            .with_help(t!("help_name"))
                                            .with_required(true),
                                    )
                                    .with_child(
                                        form::input::Field::email()
                                            .with_name("email")
                                            .with_label(t!("label_email"))
                                            .with_placeholder(t!("placeholder_email"))
                                            .with_help(t!("help_email"))
                                            .with_autocomplete(form::Autocomplete::email())
                                            .with_required(true),
                                    )
                                    .with_child(
                                        form::input::Field::password()
                                            .with_name("password")
                                            .with_label(t!("label_password"))
                                            .with_autocomplete(form::Autocomplete::new_password())
                                            .with_required(true),
                                    )
                                    .with_child(
                                        form::input::Field::telephone()
                                            .with_name("phone")
                                            .with_label(t!("label_phone"))
                                            .with_placeholder(t!("placeholder_phone")),
                                    )
                                    .with_child(
                                        form::input::Field::text()
                                            .with_name("postal_code")
                                            .with_label(t!("label_postal_code"))
                                            .with_placeholder(t!("placeholder_postal_code"))
                                            .with_help(t!("help_postal_code"))
                                            // Abre el teclado numérico en móviles y tabletas, pero
                                            // no impide escribir letras.
                                            .with_inputmode(form::input::Mode::Numeric)
                                            // Si no son cinco cifras, el tema lo marca en rojo al
                                            // salir del campo y el navegador no envía el
                                            // formulario; el servidor lo comprobaría igualmente.
                                            .with_pattern("[0-9]{5}"),
                                    )
                                    .with_child(
                                        form::input::Field::url()
                                            .with_name("website")
                                            .with_label(t!("label_url"))
                                            .with_placeholder(t!("placeholder_url")),
                                    )
                                    .with_child(
                                        form::input::Field::search()
                                            .with_name("search")
                                            .with_label(t!("label_search"))
                                            .with_placeholder(t!("placeholder_search")),
                                    ),
                            )
                            // Área de texto (form::Textarea).
                            .with_child(
                                form::Fieldset::new()
                                    .with_legend(t!("fieldset_textarea"))
                                    .with_child(
                                        form::Textarea::new()
                                            .with_name("comment")
                                            .with_label(t!("label_comment"))
                                            .with_placeholder(t!("placeholder_comment"))
                                            .with_rows(Some(4))
                                            .with_help(t!("help_comment")),
                                    ),
                            )
                            // Control deslizante (form::Range).
                            .with_child(
                                form::Fieldset::new()
                                    .with_legend(t!("fieldset_range"))
                                    .with_child(
                                        form::Range::new()
                                            .with_name("rating")
                                            .with_label(t!("label_rating"))
                                            .with_min(Some(1.0))
                                            .with_max(Some(10.0))
                                            .with_step(Some(1.0))
                                            .with_value(Some(5.0))
                                            .with_help(t!("help_rating")),
                                    ),
                            )
                            // Selección de archivos (form::File).
                            .with_child(
                                form::Fieldset::new()
                                    .with_legend(t!("fieldset_file"))
                                    .with_child(
                                        form::File::new()
                                            .with_name("photo")
                                            .with_label(t!("label_photo"))
                                            .with_accept("image/jpeg,image/png")
                                            .with_help(t!("help_photo")),
                                    )
                                    .with_child(
                                        form::File::new()
                                            .with_name("attachments")
                                            .with_label(t!("label_attachments"))
                                            .with_accept(".pdf")
                                            .with_multiple(true)
                                            .with_help(t!("help_attachments")),
                                    ),
                            )
                            // Campo oculto (form::Hidden).
                            .with_child(form::Hidden::field("origin", "form-text"))
                            // Botonera de acciones.
                            .with_child(
                                Flex::buttons()
                                    .with_child(
                                        Button::submit(t!("btn_submit"))
                                            .with_style(button::Style::Solid(Intent::Primary)),
                                    )
                                    .with_child(
                                        Button::reset(t!("btn_reset"))
                                            .with_style(button::Style::Outline(Intent::Neutral)),
                                    )
                                    .with_child(
                                        Button::plain(t!("btn_cancel"))
                                            .with_style(button::Style::Link),
                                    ),
                            ),
                    ),
                )
                // Bloque 3: listas de selección y etiquetas flotantes.
                .with_child(
                    Block::new()
                        .with_title(
                            if global::SETTINGS.app.theme.eq_ignore_ascii_case("bootsier") {
                                t!("block_lists_floating")
                            } else {
                                t!("block_lists")
                            },
                        )
                        .with_child(form_lists()),
                )
                // Bloque 4: diálogo modal.
                .with_child(
                    Block::new()
                        .with_title(t!("block_dialog"))
                        .with_child(
                            Dialog::new()
                                .with_id("delete-confirm")
                                .with_title(t!("dialog_delete_title"))
                                .with_child(Html::with(|cx| {
                                    html! {
                                        p { (t!("dialog_delete_body").markup(cx)) }
                                    }
                                }))
                                .with_footer(
                                    Button::plain(t!("btn_ok"))
                                        .with_prop(PropsOp::set("data-dialog-dismiss", "modal"))
                                        .with_style(button::Style::Solid(Intent::Primary)),
                                )
                                .with_footer(Button::dismiss()),
                        )
                        .with_child(
                            Button::plain(t!("btn_delete"))
                                .with_prop(PropsOp::set("data-dialog-toggle", "modal"))
                                .with_prop(PropsOp::set("data-dialog-target", "#delete-confirm"))
                                .with_style(button::Style::Solid(Intent::Severe)),
                        ),
                ),
        )
        .render()
        .await
}

fn form_lists() -> Form {
    let mut form = Form::new()
        .with_id("form-lists")
        .with_action("/")
        .with_method(form::Method::Post)
        // Listas de selección (form::select::Field).
        .with_child(
            form::Fieldset::new()
                .with_legend(t!("fieldset_select"))
                .with_child(
                    form::select::Field::new()
                        .with_name("language")
                        .with_label(t!("label_language"))
                        .with_item(("", t!("select_choose")))
                        .with_group(
                            form::select::Group::new(t!("select_group_europe"))
                                .with_item(("es", t!("select_spanish")))
                                .with_item(("fr", t!("select_french"))),
                        )
                        .with_group(
                            form::select::Group::new(t!("select_group_americas")).with_list([
                                ("en", t!("select_english")),
                                ("pt", t!("select_portuguese")),
                            ]),
                        )
                        .with_item(
                            form::select::Item::new("xx", t!("select_disabled"))
                                .with_disabled(true),
                        )
                        .with_required(true),
                )
                .with_child(
                    form::select::Field::new()
                        .with_name("technologies")
                        .with_label(t!("label_technologies"))
                        .with_list([
                            ("rust", Lc::n("Rust")),
                            ("python", Lc::n("Python")),
                            ("javascript", Lc::n("JavaScript")),
                            ("go", Lc::n("Go")),
                            ("typescript", Lc::n("TypeScript")),
                        ])
                        .with_values(["rust", "python"])
                        .with_multiple(true)
                        .with_rows(Some(4))
                        .with_help(t!("help_technologies")),
                ),
        )
        // Campo con sugerencias (form::select::Autocomplete). Sin texto libre ni alta, que es lo
        // predeterminado, sólo admite una opción de la lista. Son nombres propios, que no se
        // traducen.
        .with_child(
            form::Fieldset::new()
                .with_legend(t!("fieldset_autocomplete"))
                .with_child(
                    form::select::Autocomplete::new()
                        .with_name("brand")
                        .with_label(t!("label_brand"))
                        .with_placeholder(t!("placeholder_brand"))
                        .with_help(t!("help_brand"))
                        .with_list([
                            ("alfa-romeo", Lc::n("Alfa Romeo")),
                            ("audi", Lc::n("Audi")),
                            ("bmw", Lc::n("BMW")),
                            ("citroen", Lc::n("Citroën")),
                            ("ford", Lc::n("Ford")),
                            ("hyundai", Lc::n("Hyundai")),
                            ("mercedes-benz", Lc::n("Mercedes-Benz")),
                            ("renault", Lc::n("Renault")),
                            ("seat", Lc::n("SEAT")),
                            ("skoda", Lc::n("Škoda")),
                            ("toyota", Lc::n("Toyota")),
                            ("volvo", Lc::n("Volvo")),
                        ]),
                ),
        );

    // Etiquetas flotantes: solo disponibles con el tema Bootsier.
    if global::SETTINGS.app.theme.eq_ignore_ascii_case("bootsier") {
        form = form.with_child(
            form::Fieldset::new()
                .with_legend(t!("fieldset_floating"))
                .with_child(
                    form::input::Field::text()
                        .with_name("fl_name")
                        .with_label(t!("label_name"))
                        .with_placeholder(t!("placeholder_name"))
                        .with_floating_label(true)
                        .with_required(true),
                )
                .with_child(
                    form::Textarea::new()
                        .with_name("fl_comment")
                        .with_label(t!("label_comment"))
                        .with_placeholder(t!("placeholder_comment"))
                        .with_floating_label(true),
                )
                .with_child(
                    form::select::Field::new()
                        .with_name("fl_country")
                        .with_label(t!("label_country"))
                        .with_item(("", t!("select_choose")))
                        .with_list([
                            ("de", t!("select_germany")),
                            ("es", t!("select_spain")),
                            ("fr", t!("select_france")),
                            ("pt", t!("select_portugal")),
                        ])
                        .with_floating_label(true)
                        .with_required(true),
                ),
        );
    }

    form
        // Campo oculto (form::Hidden).
        .with_child(form::Hidden::field("origin", "form-lists"))
        // Botonera de acciones.
        .with_child(
            Flex::buttons()
                .with_child(
                    Button::submit(t!("btn_submit"))
                        .with_style(button::Style::Solid(Intent::Primary)),
                )
                .with_child(
                    Button::reset(t!("btn_reset"))
                        .with_style(button::Style::Outline(Intent::Neutral)),
                )
                .with_child(Button::plain(t!("btn_cancel")).with_style(button::Style::Link)),
        )
}

#[pagetop::main]
async fn main() -> std::io::Result<()> {
    Application::prepare(&ShowcaseForms).await.run().await
}
