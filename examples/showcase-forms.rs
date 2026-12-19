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
                .with_title(Lc::t("title", &LOC))
                .with_slogan(Lc::t("slogan", &LOC))
                // Bloque 1: casillas, interruptores y botones de opción.
                .with_child(
                    Block::new()
                        .with_title(Lc::t("block_selections", &LOC))
                        .with_child(
                            Form::new()
                                .with_id("form-selections")
                                .with_action("/")
                                .with_method(form::Method::Post)
                                // Casillas e interruptores (form::Checkbox).
                                .with_child(
                                    form::Fieldset::new()
                                        .with_legend(Lc::t("fieldset_checkbox", &LOC))
                                        .with_help(Lc::t("help_fieldset_checkbox", &LOC))
                                        .with_child(
                                            form::Checkbox::new()
                                                .with_name("accept_terms")
                                                .with_label(Lc::t("label_terms", &LOC))
                                                .with_required(true),
                                        )
                                        .with_child(
                                            form::Checkbox::new()
                                                .with_name("accept_marketing")
                                                .with_label(Lc::t("label_marketing", &LOC))
                                                .with_checked(true)
                                                .with_inline(true),
                                        )
                                        .with_child(
                                            form::Checkbox::new()
                                                .with_name("newsletter")
                                                .with_label(Lc::t("label_newsletter", &LOC))
                                                .with_inline(true),
                                        )
                                        .with_child(
                                            form::Checkbox::switch()
                                                .with_name("notifications")
                                                .with_label(Lc::t("label_notifications", &LOC))
                                                .with_checked(true)
                                                .with_reverse(true),
                                        )
                                        .with_child(
                                            form::Checkbox::switch()
                                                .with_name("dark_mode")
                                                .with_label(Lc::t("label_dark_mode", &LOC))
                                                .with_disabled(true),
                                        ),
                                )
                                // Grupo de casillas de verificación (form::check::Field).
                                .with_child(
                                    form::Fieldset::new()
                                        .with_legend(Lc::t("fieldset_checkgroup", &LOC))
                                        .with_child(
                                            form::check::Field::new()
                                                .with_name("interests")
                                                .with_label(Lc::t("label_interests", &LOC))
                                                .with_help(Lc::t("help_interests", &LOC))
                                                .with_list([
                                                    ("rust", Lc::t("check_rust", &LOC)),
                                                    ("web", Lc::t("check_web", &LOC)),
                                                    ("ai", Lc::t("check_ai", &LOC)),
                                                ])
                                                .with_item(
                                                    form::check::Item::new(
                                                        "games",
                                                        Lc::t("check_games", &LOC),
                                                    )
                                                    .with_disabled(true),
                                                )
                                                .with_values(["rust"]),
                                        ),
                                )
                                // Botones de opción (form::radio::Field).
                                .with_child(
                                    form::Fieldset::new()
                                        .with_legend(Lc::t("fieldset_radio", &LOC))
                                        .with_child(
                                            form::radio::Field::new()
                                                .with_name("frequency")
                                                .with_label(Lc::t("label_frequency", &LOC))
                                                .with_list([
                                                    ("daily", Lc::t("radio_daily", &LOC)),
                                                    ("weekly", Lc::t("radio_weekly", &LOC)),
                                                    ("monthly", Lc::t("radio_monthly", &LOC)),
                                                ])
                                                .with_item(
                                                    form::radio::Item::new(
                                                        "never",
                                                        Lc::t("radio_never", &LOC),
                                                    )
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
                                            Button::submit(Lc::t("btn_submit", &LOC))
                                                .with_style(button::Style::Solid(Intent::Primary)),
                                        )
                                        .with_child(
                                            Button::reset(Lc::t("btn_reset", &LOC)).with_style(
                                                button::Style::Outline(Intent::Neutral),
                                            ),
                                        )
                                        .with_child(
                                            Button::plain(Lc::t("btn_cancel", &LOC))
                                                .with_style(button::Style::Link),
                                        ),
                                ),
                        ),
                )
                // Bloque 2: campos de texto, multilínea y rango.
                .with_child(
                    Block::new()
                        .with_title(Lc::t("block_text", &LOC))
                        .with_child(
                            Form::new()
                                .with_id("form-text")
                                .with_action("/")
                                .with_method(form::Method::Post)
                                // Necesaria para enviar los archivos de form::File.
                                .with_enctype(form::Enctype::Multipart)
                                // Campos de texto (form::input::Field).
                                .with_child(
                                    form::Fieldset::new()
                                        .with_legend(Lc::t("fieldset_text", &LOC))
                                        .with_child(
                                            form::input::Field::text()
                                                .with_name("name")
                                                .with_label(Lc::t("label_name", &LOC))
                                                .with_placeholder(Lc::t("placeholder_name", &LOC))
                                                .with_help(Lc::t("help_name", &LOC))
                                                .with_required(true),
                                        )
                                        .with_child(
                                            form::input::Field::email()
                                                .with_name("email")
                                                .with_label(Lc::t("label_email", &LOC))
                                                .with_placeholder(Lc::t("placeholder_email", &LOC))
                                                .with_help(Lc::t("help_email", &LOC))
                                                .with_autocomplete(
                                                    Some(form::Autocomplete::email()),
                                                )
                                                .with_required(true),
                                        )
                                        .with_child(
                                            form::input::Field::password()
                                                .with_name("password")
                                                .with_label(Lc::t("label_password", &LOC))
                                                .with_autocomplete(Some(
                                                    form::Autocomplete::new_password(),
                                                ))
                                                .with_required(true),
                                        )
                                        .with_child(
                                            form::input::Field::telephone()
                                                .with_name("phone")
                                                .with_label(Lc::t("label_phone", &LOC))
                                                .with_placeholder(Lc::t("placeholder_phone", &LOC)),
                                        )
                                        .with_child(
                                            form::input::Field::url()
                                                .with_name("website")
                                                .with_label(Lc::t("label_url", &LOC))
                                                .with_placeholder(Lc::t("placeholder_url", &LOC)),
                                        )
                                        .with_child(
                                            form::input::Field::search()
                                                .with_name("search")
                                                .with_label(Lc::t("label_search", &LOC))
                                                .with_placeholder(Lc::t(
                                                    "placeholder_search",
                                                    &LOC,
                                                )),
                                        ),
                                )
                                // Área de texto (form::Textarea).
                                .with_child(
                                    form::Fieldset::new()
                                        .with_legend(Lc::t("fieldset_textarea", &LOC))
                                        .with_child(
                                            form::Textarea::new()
                                                .with_name("comment")
                                                .with_label(Lc::t("label_comment", &LOC))
                                                .with_placeholder(Lc::t(
                                                    "placeholder_comment",
                                                    &LOC,
                                                ))
                                                .with_rows(Some(4))
                                                .with_help(Lc::t("help_comment", &LOC)),
                                        ),
                                )
                                // Control deslizante (form::Range).
                                .with_child(
                                    form::Fieldset::new()
                                        .with_legend(Lc::t("fieldset_range", &LOC))
                                        .with_child(
                                            form::Range::new()
                                                .with_name("rating")
                                                .with_label(Lc::t("label_rating", &LOC))
                                                .with_min(Some(1.0))
                                                .with_max(Some(10.0))
                                                .with_step(Some(1.0))
                                                .with_value(Some(5.0))
                                                .with_help(Lc::t("help_rating", &LOC)),
                                        ),
                                )
                                // Selección de archivos (form::File).
                                .with_child(
                                    form::Fieldset::new()
                                        .with_legend(Lc::t("fieldset_file", &LOC))
                                        .with_child(
                                            form::File::new()
                                                .with_name("photo")
                                                .with_label(Lc::t("label_photo", &LOC))
                                                .with_accept("image/jpeg,image/png")
                                                .with_help(Lc::t("help_photo", &LOC)),
                                        )
                                        .with_child(
                                            form::File::new()
                                                .with_name("attachments")
                                                .with_label(Lc::t("label_attachments", &LOC))
                                                .with_accept(".pdf")
                                                .with_multiple(true)
                                                .with_help(Lc::t("help_attachments", &LOC)),
                                        ),
                                )
                                // Campo oculto (form::Hidden).
                                .with_child(form::Hidden::field("origin", "form-text"))
                                // Botonera de acciones.
                                .with_child(
                                    Flex::buttons()
                                        .with_child(
                                            Button::submit(Lc::t("btn_submit", &LOC))
                                                .with_style(button::Style::Solid(Intent::Primary)),
                                        )
                                        .with_child(
                                            Button::reset(Lc::t("btn_reset", &LOC)).with_style(
                                                button::Style::Outline(Intent::Neutral),
                                            ),
                                        )
                                        .with_child(
                                            Button::plain(Lc::t("btn_cancel", &LOC))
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
                                Lc::t("block_lists_floating", &LOC)
                            } else {
                                Lc::t("block_lists", &LOC)
                            },
                        )
                        .with_child(form_lists()),
                )
                // Bloque 4: diálogo modal.
                .with_child(
                    Block::new()
                        .with_title(Lc::t("block_dialog", &LOC))
                        .with_child(
                            Dialog::new()
                                .with_id("delete-confirm")
                                .with_title(Lc::t("dialog_delete_title", &LOC))
                                .with_child(Html::with(|cx| {
                                    html! {
                                        p { (Lc::t("dialog_delete_body", &LOC).using(cx)) }
                                    }
                                }))
                                .with_footer(
                                    Button::plain(Lc::t("btn_ok", &LOC))
                                        .with_prop(PropsOp::set("data-dialog-dismiss", "modal"))
                                        .with_style(button::Style::Solid(Intent::Primary)),
                                )
                                .with_footer(Button::dismiss()),
                        )
                        .with_child(
                            Button::plain(Lc::t("btn_delete", &LOC))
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
                .with_legend(Lc::t("fieldset_select", &LOC))
                .with_child(
                    form::select::Field::new()
                        .with_name("language")
                        .with_label(Lc::t("label_language", &LOC))
                        .with_item(("", Lc::t("select_choose", &LOC)))
                        .with_group(
                            form::select::Group::new(Lc::t("select_group_europe", &LOC))
                                .with_item(("es", Lc::t("select_spanish", &LOC)))
                                .with_item(("fr", Lc::t("select_french", &LOC))),
                        )
                        .with_group(
                            form::select::Group::new(Lc::t("select_group_americas", &LOC))
                                .with_list([
                                    ("en", Lc::t("select_english", &LOC)),
                                    ("pt", Lc::t("select_portuguese", &LOC)),
                                ]),
                        )
                        .with_item(
                            form::select::Item::new("xx", Lc::t("select_disabled", &LOC))
                                .with_disabled(true),
                        )
                        .with_required(true),
                )
                .with_child(
                    form::select::Field::new()
                        .with_name("technologies")
                        .with_label(Lc::t("label_technologies", &LOC))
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
                        .with_help(Lc::t("help_technologies", &LOC)),
                ),
        )
        // Campo con sugerencias (form::select::Autocomplete). Sin texto libre ni alta, que es lo
        // predeterminado, sólo admite una opción de la lista. Son nombres propios, que no se
        // traducen.
        .with_child(
            form::Fieldset::new()
                .with_legend(Lc::t("fieldset_autocomplete", &LOC))
                .with_child(
                    form::select::Autocomplete::new()
                        .with_name("brand")
                        .with_label(Lc::t("label_brand", &LOC))
                        .with_placeholder(Lc::t("placeholder_brand", &LOC))
                        .with_help(Lc::t("help_brand", &LOC))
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
                .with_legend(Lc::t("fieldset_floating", &LOC))
                .with_child(
                    form::input::Field::text()
                        .with_name("fl_name")
                        .with_label(Lc::t("label_name", &LOC))
                        .with_placeholder(Lc::t("placeholder_name", &LOC))
                        .with_floating_label(true)
                        .with_required(true),
                )
                .with_child(
                    form::Textarea::new()
                        .with_name("fl_comment")
                        .with_label(Lc::t("label_comment", &LOC))
                        .with_placeholder(Lc::t("placeholder_comment", &LOC))
                        .with_floating_label(true),
                )
                .with_child(
                    form::select::Field::new()
                        .with_name("fl_country")
                        .with_label(Lc::t("label_country", &LOC))
                        .with_item(("", Lc::t("select_choose", &LOC)))
                        .with_list([
                            ("de", Lc::t("select_germany", &LOC)),
                            ("es", Lc::t("select_spain", &LOC)),
                            ("fr", Lc::t("select_france", &LOC)),
                            ("pt", Lc::t("select_portugal", &LOC)),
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
                    Button::submit(Lc::t("btn_submit", &LOC))
                        .with_style(button::Style::Solid(Intent::Primary)),
                )
                .with_child(
                    Button::reset(Lc::t("btn_reset", &LOC))
                        .with_style(button::Style::Outline(Intent::Neutral)),
                )
                .with_child(
                    Button::plain(Lc::t("btn_cancel", &LOC)).with_style(button::Style::Link),
                ),
        )
}

#[pagetop::main]
async fn main() -> std::io::Result<()> {
    Application::prepare(&ShowcaseForms).await.run().await
}
