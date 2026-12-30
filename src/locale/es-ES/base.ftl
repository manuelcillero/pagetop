# Autocomplete component (form::select::Autocomplete).
autocomplete_no_match = No hay coincidencias
autocomplete_more = Hay más opciones: sigue escribiendo
autocomplete_invalid = Elige una opción de la lista
autocomplete_unavailable = No se han podido buscar las opciones: vuelve a intentarlo

# Breadcrumb component.
breadcrumb_label = Ruta de navegación

# Button component.
button_save = Guardar
button_save_and_new = Guardar y nuevo
button_save_and_new_notice = Guardado. Puedes crear otro registro.
button_edit = Editar
button_delete = Eliminar
button_cancel = Cancelar
button_back = Volver

# Dialog component.
dialog_close = Cerrar diálogo

# Dropdown component.
dropdown_toggle = Mostrar/ocultar menú
dropdown_default_title = Menú desplegable

# Form components.
field_required = Este campo es obligatorio

select_language_site_default = Usar el idioma del sitio: { $language }
select_language_placeholder = Elige un idioma...

select_theme_site_default = Usar el tema del sitio: { $theme }
select_theme_placeholder = Elige un tema...

select_timezone_site_default = Usar la zona horaria del sitio: { $timezone }
select_timezone_placeholder = Elige una zona horaria...
select_timezone_current = Zona horaria actual

timezone_region_africa = África
timezone_region_america = América
timezone_region_antarctica = Antártida
timezone_region_arctic = Ártico
timezone_region_asia = Asia
timezone_region_atlantic = Atlántico
timezone_region_australia = Australia
timezone_region_europe = Europa
timezone_region_indian = Índico
timezone_region_pacific = Pacífico
timezone_region_etc = Otras

# Intro component.
intro_default_title = ¡Hola, mundo!
intro_default_slogan = <strong>{ $app }</strong> ya está en marcha
intro_default_button = <strong>Conoce PageTop</strong> Soluciones web modulares en Rust

intro_release_label = Publicada
intro_license_label = Licencia

intro_text1 = PageTop es un <strong>entorno de desarrollo web basado en Rust</strong>, pensado para construir soluciones web modulares, extensibles y configurables.
intro_text2 = PageTop recupera la esencia de la web clásica: genera el HTML en el servidor (SSR) con componentes <em>HTML-first</em>, CSS y JavaScript, <strong>con el rendimiento y la seguridad de Rust</strong>.

intro_code = Código
intro_have_fun = Sólo necesitas una idea para empezar

# ListFilter component.
list_filter_submit = Filtrar
list_filter_reset = Limpiar
list_filter_pending = Hay filtros sin aplicar

# ListView component.
list_view_summary = { $count ->
    [0] Ningún resultado
    [one] 1 resultado
   *[other] { $count } resultados
}

list_view_density = Vista de la tabla
list_view_density_label = Vista:
list_view_density_normal = normal
list_view_density_comfortable = cómoda
list_view_density_compact = compacta

# Navbar component.
navbar_toggle = Mostrar/ocultar navegación

# Pager component.
pager_aria_label = Navegación de páginas
pager_previous_label = Anterior
pager_previous_aria_label = Página anterior
pager_next_label = Siguiente
pager_next_aria_label = Página siguiente
pager_goto_label = Saltar a la página
pager_goto_button = Ir
pager_summary = Mostrando { $first }-{ $last } de { $total }

# PoweredBy component.
poweredby_pagetop = Funciona con { $pagetop_link }

# Table component.
table_empty = No hay datos que mostrar

# File uploads (web::Upload and web::Download).
upload_too_large = «{ $file }» supera el tamaño máximo de { $size } por archivo.
upload_extension_not_allowed = «{ $file }» no es de un tipo de archivo permitido ({ $allowed }).
upload_too_many_files = { $limit ->
    [one] Sólo se puede enviar un archivo a la vez.
   *[other] Sólo se pueden enviar { $limit } archivos a la vez.
}
upload_fields_too_large = Los campos del formulario superan el tamaño máximo de { $size }.
upload_body_too_large = El envío supera el tamaño máximo de { $size }.
upload_not_found = El archivo no existe o ya no está disponible.
upload_invalid = El envío del formulario no es válido. Inténtalo de nuevo.
upload_failed = No se ha podido procesar el archivo. Inténtalo más tarde.
