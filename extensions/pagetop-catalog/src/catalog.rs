use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use crate::field_records::FieldRecords;
use crate::group::FieldGroup;
use crate::record::Record;
use crate::service::choice_input;

use std::fmt;
use std::sync::Arc;

/// Función que valida un registro antes de guardarlo.
///
/// Devuelve el mensaje para el usuario si no es válido. Ver [`Catalog::with_validator()`].
pub type FnValidate = fn(record: &Record) -> Result<(), Lc>;

/// Función que compone el nombre con el que se identifica un registro.
///
/// Lo compone a partir de su nombre y del nombre del registro al que se refiere su calificador. Ver
/// [`Catalog::with_qualifier()`].
pub type FnQualify = fn(name: &str, qualifier: &str) -> String;

// **< Catalog >************************************************************************************

/// Definición de un catálogo.
///
/// Un catálogo es una tabla con las columnas comunes (ver [`catalog_table()`]) y las propias que
/// describen sus [`Field`].
///
/// A partir de esta definición, la extensión genera la administración del catálogo en el panel: el
/// listado con búsqueda, filtro y orden, el alta, la edición, la desactivación, el borrado
/// protegido y el historial (si la aplicación lo ofrece, ver [`pagetop_seaorm::db::audit`]), y sus
/// dos permisos, uno para consultarlo y otro para gestionarlo (ver
/// [`view_permission()`](Self::view_permission)). Se declara con
/// [`DeclareCatalogs`](crate::DeclareCatalogs).
///
/// # Ejemplo
///
/// ```rust,no_run
/// # use pagetop::prelude::*;
/// use pagetop_catalog::{Catalog, Field};
///
/// let colors = Catalog::new("colors", "shop", Lc::n("Colors"))
///     .with_permission_prefix("shop")
///     .with_field(Field::text("hex", Lc::n("Hex code")).with_max_len(7))
///     .with_field(Field::boolean("is_dark", Lc::n("Dark")).with_in_list(true));
/// ```
///
/// [`catalog_table()`]: crate::schema::catalog_table
#[derive(Getters)]
pub struct Catalog {
    /// Devuelve el nombre del catálogo, único en la aplicación. Se usa en los permisos y, si no se
    /// indica otra, como nombre de la tabla.
    #[getters(copy)]
    name: &'static str,
    /// Devuelve la tabla del catálogo.
    #[getters(copy)]
    table: &'static str,
    /// Devuelve la ruta de su listado, relativa a la raíz del panel.
    path: String,
    /// Devuelve la clave de la sección del panel en la que aparece.
    section: String,
    /// Devuelve el título del catálogo, en plural («Colores»).
    title: Lc,
    /// Devuelve la descripción del catálogo, en la página de su sección.
    description: Lc,
    /// Devuelve el peso del catálogo en su sección (menor = antes).
    #[getters(copy)]
    weight: Weight,
    /// Devuelve las columnas propias del catálogo.
    fields: Vec<Field>,
    /// Devuelve si los registros tienen un código (ver [`with_code()`](Self::with_code)).
    #[getters(copy)]
    has_code: bool,
    /// Devuelve la longitud máxima del código, en los catálogos que lo tienen.
    #[getters(copy)]
    code_max_len: usize,
    /// Devuelve si los registros se pueden ordenar a mano (ver
    /// [`with_display_order()`](Self::with_display_order)).
    #[getters(copy)]
    has_display_order: bool,
    /// Devuelve los conjuntos de columnas cuyos valores no se pueden repetir.
    unique: Vec<&'static [&'static str]>,
    /// Devuelve el icono de su página en el panel, si tiene.
    icon: Option<Icon>,
    /// Devuelve el texto de ayuda al principio del formulario de alta y edición, si tiene.
    form_help: Lc,
    /// Devuelve la ayuda propia del campo del nombre, si tiene (si no, una genérica).
    name_help: Lc,
    /// Devuelve el mensaje propio para un cambio rechazado por una restricción única que el
    /// catálogo no declara, si tiene (si no, uno genérico).
    constraint_message: Lc,
    /// Devuelve si el nombre se traduce a otros idiomas (columnas `name_lang` y `name_i18n`).
    #[getters(copy)]
    translations: bool,
    /// Devuelve la columna con el registro superior, si el catálogo es jerárquico (ver
    /// [`with_parent()`](Self::with_parent)).
    #[getters(copy)]
    parent: Option<&'static str>,
    /// Devuelve la columna que el registro superior debe compartir, si la hay (ver
    /// [`with_parent_scope()`](Self::with_parent_scope)).
    #[getters(copy)]
    parent_scope: Option<&'static str>,
    #[getters(skip)]
    groups: Vec<GroupSlot>,
    #[getters(skip)]
    validator: Option<FnValidate>,
    #[getters(skip)]
    qualifier: Option<(&'static str, FnQualify)>,
    #[getters(skip)]
    confirmation: Option<Box<dyn audit::Confirmation>>,
    #[getters(skip)]
    permission_prefix: &'static str,
    #[getters(skip)]
    permissions: Option<(PermissionRef, PermissionRef)>,
    #[getters(skip)]
    view: CatalogPermission,
    #[getters(skip)]
    manage: CatalogPermission,
}

impl Catalog {
    /// Crea la definición con el nombre del catálogo, la clave de la sección del panel en la que
    /// aparece y su título.
    ///
    /// Por defecto, la tabla tiene el mismo nombre que el catálogo, la ruta es la de la sección
    /// seguida del nombre (`"shop/colors"`, con `-` en lugar de `_`), los permisos empiezan por
    /// `catalog` y el código admite 16 caracteres.
    pub fn new(name: &'static str, section: impl Into<String>, title: Lc) -> Self {
        debug_assert!(
            !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
            "catalog name \"{name}\" must be lowercase ASCII letters, digits and underscores"
        );
        let section = section.into();
        let path = util::join!(section.as_str(), "/", name.replace('_', "-"));
        Catalog {
            name,
            table: name,
            path,
            section,
            title,
            description: Lc::none(),
            weight: 0,
            fields: Vec::new(),
            has_code: true,
            code_max_len: 16,
            has_display_order: true,
            unique: Vec::new(),
            icon: None,
            form_help: Lc::none(),
            name_help: Lc::none(),
            constraint_message: Lc::none(),
            translations: false,
            parent: None,
            parent_scope: None,
            groups: Vec::new(),
            validator: None,
            qualifier: None,
            confirmation: None,
            permission_prefix: "catalog",
            permissions: None,
            view: CatalogPermission::default(),
            manage: CatalogPermission::default(),
        }
    }

    // **< Catalog BUILDER >************************************************************************

    /// Establece la tabla, si no se llama como el catálogo.
    pub fn with_table(mut self, table: &'static str) -> Self {
        self.table = table;
        self
    }

    /// Establece la ruta del listado, relativa a la raíz del panel.
    pub fn with_path(mut self, path: impl Into<String>) -> Self {
        self.path = path.into().trim_matches('/').to_owned();
        self
    }

    /// Establece la descripción del catálogo.
    pub fn with_description(mut self, description: Lc) -> Self {
        self.description = description;
        self
    }

    /// Establece el peso del catálogo en su sección.
    pub fn with_weight(mut self, weight: Weight) -> Self {
        self.weight = weight;
        self
    }

    /// Establece el prefijo de las claves de sus permisos, normalmente la extensión o el área que
    /// lo declara (`"shop"` da `shop:view_colors` y `shop:manage_colors`).
    pub fn with_permission_prefix(mut self, prefix: &'static str) -> Self {
        self.permission_prefix = prefix;
        self
    }

    /// Añade una columna propia.
    pub fn with_field(mut self, field: Field) -> Self {
        self.fields.push(field);
        self
    }

    /// Añade un grupo de columnas propias que se piden y se comprueban juntas con el componente de
    /// otra extensión, como una dirección (ver [`FieldGroup`]). Sus campos se añaden a
    /// continuación de los ya declarados.
    pub fn with_group(mut self, group: impl FieldGroup + 'static) -> Self {
        let fields = group.fields();
        debug_assert!(!fields.is_empty(), "a field group needs at least one field");
        self.groups.push(GroupSlot {
            start: self.fields.len(),
            len: fields.len(),
            group: Box::new(group),
        });
        self.fields.extend(fields);
        self
    }

    /// Hace jerárquico el catálogo: `column` es un campo de referencia al propio catálogo
    /// ([`Field::reference()`] con su nombre) con el registro superior de cada uno, como el
    /// laboratorio del que depende una sección.
    ///
    /// Al guardar (también al importar, teniendo en cuenta las filas anteriores del mismo CSV) se
    /// rechaza un registro que sea su propio superior, directa o indirectamente. No se puede
    /// desactivar ni borrar un registro mientras tenga otros activos por debajo, ni reactivar uno
    /// cuyo superior esté inactivo.
    ///
    /// Dos cambios simultáneos no pueden romper juntos el árbol: cada uno bloquea, hasta que
    /// termina, las filas que comprueba (el registro, su superior y los de encima), así que el
    /// segundo espera al primero y ve lo que ha escrito, o la base de datos lo aborta y se
    /// rechaza como un cambio concurrente, para repetirlo.
    ///
    /// La columna necesita en la migración su clave foránea a la propia tabla, como cualquier
    /// referencia: es la que impide borrar un registro con otros inactivos por debajo.
    pub fn with_parent(mut self, column: &'static str) -> Self {
        self.parent = Some(column);
        self
    }

    /// Exige que el registro superior ([`with_parent()`](Self::with_parent)) tenga el mismo valor
    /// en la columna propia `column` que el registro, como la misma sede. Por eso un registro con
    /// otros por debajo no puede cambiar ese valor: antes hay que cambiarlos a ellos de superior.
    pub fn with_parent_scope(mut self, column: &'static str) -> Self {
        self.parent_scope = Some(column);
        self
    }

    /// Indica si los registros tienen un código. Por defecto, sí.
    ///
    /// Con `false`, se identifican por el nombre, o por el primer conjunto de columnas únicas si lo
    /// hay ([`with_unique()`](Self::with_unique)), también al importar un CSV. La tabla se crea
    /// entonces sin la columna `code` (ver [`CommonColumns`](crate::schema::CommonColumns)).
    pub fn with_code(mut self, code: bool) -> Self {
        self.has_code = code;
        self
    }

    /// Establece la longitud máxima del código, que debe coincidir con la de la columna.
    pub fn with_code_max_len(mut self, len: usize) -> Self {
        debug_assert!(len > 0, "use with_code(false) for a catalog without code");
        self.code_max_len = len;
        self
    }

    /// Indica si los registros se pueden ordenar a mano. Por defecto, sí.
    ///
    /// Con `false`, el campo del orden (`field-display-order`) desaparece del formulario, del
    /// listado y del CSV. El listado va por el nombre mientras no se pida otro orden, y también la
    /// lista en la que se elige uno de sus registros desde otro catálogo.
    ///
    /// Conviene quitarlo en los catálogos que se buscan por su nombre, como los de marcas o
    /// modelos. El orden a mano sirve cuando el alfabético no vale, como en las prioridades «Alta»,
    /// «Media» y «Baja».
    ///
    /// La tabla conserva siempre la columna `display_order`. Con `false` no se muestra ni se tiene
    /// en cuenta: un registro nuevo la guarda con 0, y uno que ya tuviera otro valor no lo pierde
    /// al modificarlo. Un CSV exportado antes, que todavía la lleve, se rechaza hasta que se borre
    /// de él.
    pub fn with_display_order(mut self, display_order: bool) -> Self {
        self.has_display_order = display_order;
        self
    }

    /// Añade un conjunto de columnas (comunes o propias) cuyos valores no se pueden repetir entre
    /// dos registros, como `&["name"]` o `&["site_id", "name"]`. Se comprueba antes de guardar,
    /// con un mensaje que nombra las columnas; la tabla debe tener además su índice único, que lo
    /// garantiza también ante dos peticiones simultáneas. El código ya es único sin declararlo.
    pub fn with_unique(mut self, columns: &'static [&'static str]) -> Self {
        self.unique.push(columns);
        self
    }

    /// Establece un texto de ayuda al principio del formulario de alta y edición, que explica lo
    /// que contiene el catálogo o cómo rellenarlo (la descripción, en cambio, se muestra en la
    /// página de su sección del panel).
    pub fn with_form_help(mut self, help: Lc) -> Self {
        self.form_help = help;
        self
    }

    /// Establece la ayuda del campo del nombre, en lugar de la genérica.
    pub fn with_name_help(mut self, help: Lc) -> Self {
        self.name_help = help;
        self
    }

    /// Establece el mensaje para un cambio que rechaza una restricción única que el catálogo no
    /// declara (normalmente de la tabla de otra extensión que depende de él, como una que exige
    /// nombres distintos en una sede), en lugar del genérico.
    pub fn with_constraint_message(mut self, message: Lc) -> Self {
        self.constraint_message = message;
        self
    }

    /// Establece el icono de su página en el panel.
    pub fn with_icon(mut self, icon: impl Into<Option<Icon>>) -> Self {
        self.icon = icon.into();
        self
    }

    /// Califica el nombre con el de otro registro para identificarlo donde el nombre solo no basta
    /// (la confirmación del borrado, el historial, las opciones de otros catálogos): `column` es un
    /// campo de referencia y `qualify` compone los dos nombres, p. ej.
    /// `|name, site| format!("{name} - {site}")` para las ubicaciones de una sede.
    pub fn with_qualifier(mut self, column: &'static str, qualify: FnQualify) -> Self {
        self.qualifier = Some((column, qualify));
        self
    }

    /// Pide confirmar todos los cambios del catálogo antes de guardarlos, p. ej. con su motivo o
    /// con la firma de quien los hace (ver [`audit::Confirmation`]).
    ///
    /// El control de la confirmación va al final del formulario de alta y edición, en lugar de sus
    /// botones de guardar, y en la vista previa de la importación de un CSV, una sola vez para
    /// todas sus filas. Desactivar, reactivar y borrar un registro dejan de hacerse desde el
    /// listado: llevan a una página con el registro y el control.
    ///
    /// Los datos se comprueban antes de confirmar el cambio, para no pedirlo dos veces por un error
    /// que ya se puede ver, y se guarda sólo lo que se ha mostrado: si otra persona cambia
    /// entretanto el registro (o alguno de los que modificaría el CSV), se vuelve a mostrar para
    /// confirmarlo de nuevo. Un formulario que no cambia ningún valor no llega a confirmarse.
    pub fn with_confirmation(mut self, confirmation: impl audit::Confirmation + 'static) -> Self {
        self.confirmation = Some(Box::new(confirmation));
        self
    }

    /// Usa permisos propios de la aplicación en lugar de los dos que genera el catálogo: `view`
    /// para consultarlo y `manage` para gestionarlo (pueden ser el mismo). La aplicación los
    /// declara con [`DeclarePermissions`](pagetop::base::action::auth::DeclarePermissions).
    pub fn with_permissions(mut self, view: PermissionRef, manage: PermissionRef) -> Self {
        self.permissions = Some((view, manage));
        self
    }

    /// Indica si el nombre se traduce a otros idiomas. La tabla necesita las columnas `name_lang`
    /// y `name_i18n` (ver [`catalog_table()`](crate::schema::catalog_table)).
    ///
    /// El formulario pide el nombre en el idioma predeterminado de la aplicación y, aparte y sin
    /// obligación, en cada uno de los demás; el CSV tiene una columna por cada uno de ellos
    /// (`name_i18n:en-US`). Si cambia el idioma predeterminado, los dos toman la forma del nuevo
    /// sin perder ninguna traducción. Por ejemplo, al pasar del español al inglés:
    ///
    /// | Registro                              | Nombre               | Traducción al español   |
    /// |---------------------------------------|----------------------|-------------------------|
    /// | Refrigerado, traducido «Refrigerated» | Refrigerated         | Refrigerado             |
    /// | Ocre, sin traducción al inglés        | vacío, con una ayuda | Ocre, ahora obligatorio |
    ///
    /// Un formulario abierto antes del cambio no guarda nada: se vuelve a mostrar con la forma del
    /// nuevo idioma, con un aviso.
    ///
    /// Un cambio es el del texto de algún idioma, no dónde se guarda cada uno (ver
    /// [`schema`](crate::schema)): guardar sin tocar nada no escribe nada, y el historial anota
    /// cada idioma por separado.
    pub fn with_translations(mut self, translations: bool) -> Self {
        self.translations = translations;
        self
    }

    /// Establece una validación propia, que se aplica después de comprobar los campos uno a uno.
    pub fn with_validator(mut self, validator: FnValidate) -> Self {
        self.validator = Some(validator);
        self
    }

    // **< Catalog GETTERS >************************************************************************

    /// Permiso para consultar el catálogo: ver su listado, sus registros y su historial, y
    /// exportarlo.
    pub fn view_permission(&'static self) -> PermissionRef {
        self.permissions.map_or(&self.view, |(view, _)| view)
    }

    /// Permiso para gestionar el catálogo: dar de alta, modificar, desactivar, borrar e importar.
    pub fn manage_permission(&'static self) -> PermissionRef {
        self.permissions.map_or(&self.manage, |(_, manage)| manage)
    }

    /// Si los permisos son los que genera el catálogo (y no los de la aplicación).
    pub(crate) fn has_own_permissions(&self) -> bool {
        self.permissions.is_none()
    }

    /// Las columnas que identifican un registro: el código, o el primer conjunto de columnas
    /// únicas, o el nombre.
    pub fn key_columns(&self) -> &[&'static str] {
        if self.has_code {
            &["code"]
        } else {
            self.unique.first().copied().unwrap_or(&["name"])
        }
    }

    pub(crate) fn qualifier(&self) -> Option<(&'static str, FnQualify)> {
        self.qualifier
    }

    pub(crate) fn confirmation(&self) -> Option<&dyn audit::Confirmation> {
        self.confirmation.as_deref()
    }

    /// La columna propia `column`, si existe.
    pub fn field(&self, column: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.column == column)
    }

    /// La ruta completa de la ficha de un registro, para enlazarla.
    ///
    /// Es su formulario: lo abre quien tiene [`view_permission()`](Self::view_permission), y sólo
    /// para consultar si no tiene también [`manage_permission()`](Self::manage_permission). Con la
    /// raíz del panel por defecto, en un catálogo con la ruta `"colors"`, `record_path(5)` devuelve
    /// `"/admin/colors/5/edit"`.
    pub fn record_path(&self, id: i32) -> String {
        admin_path(&util::join!(self.path, "/", id.to_string(), "/edit"))
    }

    pub(crate) fn validator(&self) -> Option<FnValidate> {
        self.validator
    }

    // Los grupos de campos, con el índice de su primer campo y cuántos tiene.
    pub(crate) fn groups(&self) -> impl Iterator<Item = (usize, usize, &dyn FieldGroup)> {
        self.groups
            .iter()
            .map(|slot| (slot.start, slot.len, slot.group.as_ref()))
    }

    // El grupo al que pertenece el campo `index`, con el índice de su primer campo y cuántos tiene.
    pub(crate) fn group_of(&self, index: usize) -> Option<(usize, usize, &dyn FieldGroup)> {
        self.groups()
            .find(|(start, len, _)| (*start..start + len).contains(&index))
    }

    // Crea los permisos, una vez fijados el nombre, el título y el prefijo.
    pub(crate) fn build_permissions(&mut self) {
        self.view = CatalogPermission {
            key: util::join!(self.permission_prefix, ":view_", self.name),
            label: t!("permission-view").with_lc("catalog", self.title.clone()),
        };
        self.manage = CatalogPermission {
            key: util::join!(self.permission_prefix, ":manage_", self.name),
            label: t!("permission-manage").with_lc("catalog", self.title.clone()),
        };
    }
}

impl fmt::Debug for Catalog {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Catalog")
            .field("name", &self.name)
            .field("table", &self.table)
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

// Un grupo de campos y la posición de sus campos en los del catálogo.
struct GroupSlot {
    start: usize,
    len: usize,
    group: Box<dyn FieldGroup>,
}

// **< CatalogPermission >**************************************************************************

// Permiso de un catálogo, con la clave y la etiqueta calculadas a partir de su definición.
#[derive(AutoDefault)]
struct CatalogPermission {
    key: String,
    label: Lc,
}

impl Permission for CatalogPermission {
    fn key(&self) -> CowStr {
        self.key.clone().into()
    }

    fn label(&self) -> Lc {
        self.label.clone()
    }

    fn group(&self) -> &'static str {
        "catalog"
    }

    fn group_label(&self) -> Lc {
        t!("permission-group")
    }
}

// **< Field >**************************************************************************************

/// Tipo de una columna propia de un catálogo. Ver [`Field`].
#[derive(Clone, Debug)]
pub enum FieldKind {
    /// Texto de una línea (`VARCHAR`).
    Text,
    /// Texto de varias líneas (`TEXT`).
    TextArea,
    /// Sí o no (`BOOLEAN`).
    Boolean,
    /// Número entero (`INTEGER`), opcionalmente entre un mínimo y un máximo.
    Integer {
        /// Valor mínimo, si lo hay.
        min: Option<i32>,
        /// Valor máximo, si lo hay.
        max: Option<i32>,
    },
    /// Número con decimales (`DOUBLE PRECISION`, `double()` en la migración), opcionalmente entre
    /// un mínimo y un máximo. Se admite la coma o el punto como separador decimal.
    Decimal {
        /// Valor mínimo, si lo hay.
        min: Option<f64>,
        /// Valor máximo, si lo hay.
        max: Option<f64>,
    },
    /// Uno de un conjunto fijo de valores, guardado como texto: el valor y su etiqueta.
    Choice(Vec<(&'static str, Lc)>),
    /// Ninguno, uno o varios de un conjunto fijo de valores, guardados como una lista JSON de
    /// textos (`JSON`, `json_binary_null()` en la migración) en el orden de las opciones, o `NULL`
    /// si no hay ninguno: el valor y su etiqueta. En el CSV, los valores separados por comas.
    Choices(Vec<(&'static str, Lc)>),
    /// Fecha (`DATE`), escrita con el formato del idioma o en ISO 8601 (`aaaa-mm-dd`, como en el
    /// CSV).
    Date,
    /// Un registro de otro catálogo, por su nombre, guardado como su `id` (`INTEGER`). Sólo se
    /// ofrecen los registros activos.
    Reference(&'static str),
}

/// Columna propia de un catálogo.
///
/// Reúne lo necesario para pedirla en el formulario, mostrarla en el listado y validarla.
///
/// Un campo opcional vacío se guarda como `NULL`, así que su columna debe admitirlo. Uno de tipo
/// [`FieldKind::Boolean`] nunca está vacío.
#[derive(Clone, Debug, Getters)]
pub struct Field {
    /// Devuelve el nombre de la columna.
    #[getters(copy)]
    column: &'static str,
    /// Devuelve la etiqueta del campo.
    label: Lc,
    /// Devuelve el texto de ayuda: qué anotar, con qué formato y si es opcional.
    help: Lc,
    /// Devuelve el tipo del campo.
    kind: FieldKind,
    /// Devuelve si el campo es obligatorio.
    #[getters(copy)]
    required: bool,
    /// Devuelve si el campo se muestra como columna en el listado.
    #[getters(copy)]
    in_list: bool,
    /// Devuelve la longitud máxima de un texto, si la hay.
    #[getters(copy)]
    max_len: Option<usize>,
    /// Devuelve si el listado se puede filtrar por este campo (referencias, opciones y sí o no).
    #[getters(copy)]
    filter: bool,
    /// Devuelve si el listado se puede ordenar por este campo (ver
    /// [`with_sort()`](Self::with_sort)).
    #[getters(copy)]
    sort: bool,
    /// Devuelve si el campo ofrece los valores que ya tiene su columna (ver
    /// [`with_suggestions()`](Self::with_suggestions)).
    #[getters(copy)]
    suggestions: bool,
    #[getters(skip)]
    records: Option<Arc<dyn FieldRecords>>,
}

impl Field {
    fn new(column: &'static str, label: Lc, kind: FieldKind) -> Self {
        Field {
            column,
            label,
            help: Lc::none(),
            kind,
            required: false,
            in_list: false,
            max_len: None,
            filter: false,
            sort: false,
            suggestions: false,
            records: None,
        }
    }

    /// Texto de una línea.
    pub fn text(column: &'static str, label: Lc) -> Self {
        Self::new(column, label, FieldKind::Text)
    }

    /// Texto de varias líneas.
    pub fn textarea(column: &'static str, label: Lc) -> Self {
        Self::new(column, label, FieldKind::TextArea)
    }

    /// Sí o no.
    pub fn boolean(column: &'static str, label: Lc) -> Self {
        Self::new(column, label, FieldKind::Boolean)
    }

    /// Número entero.
    pub fn integer(column: &'static str, label: Lc) -> Self {
        Self::new(
            column,
            label,
            FieldKind::Integer {
                min: None,
                max: None,
            },
        )
    }

    /// Número con decimales.
    pub fn decimal(column: &'static str, label: Lc) -> Self {
        Self::new(
            column,
            label,
            FieldKind::Decimal {
                min: None,
                max: None,
            },
        )
    }

    /// Uno de los valores `options`, cada uno con su etiqueta.
    pub fn choice(column: &'static str, label: Lc, options: Vec<(&'static str, Lc)>) -> Self {
        Self::new(column, label, FieldKind::Choice(options))
    }

    /// Ninguno, uno o varios de los valores `options`, cada uno con su etiqueta.
    ///
    /// Los valores no pueden estar vacíos ni llevar comas o espacios en los extremos, y tampoco
    /// distinguirse sólo por las mayúsculas o los espacios.
    pub fn choices(column: &'static str, label: Lc, options: Vec<(&'static str, Lc)>) -> Self {
        // En el CSV van separados por comas y sin espacios en los extremos.
        debug_assert!(
            options.iter().all(|(value, _)| !value.is_empty()
                && !value.contains(',')
                && value.trim() == *value),
            "the values of a multiple choice cannot be empty, contain commas or surrounding spaces"
        );
        // En el formulario, cada uno da nombre a su casilla, y los nombres se normalizan: «C» y «c»
        // serían la misma, y marcar una guardaría las dos.
        debug_assert!(
            options.iter().enumerate().all(|(i, (value, _))| {
                let name = choice_input(column, value);
                options[..i]
                    .iter()
                    .all(|(other, _)| choice_input(column, other) != name)
            }),
            "the values of a multiple choice must differ in more than case and spaces"
        );
        Self::new(column, label, FieldKind::Choices(options))
    }

    /// Fecha.
    pub fn date(column: &'static str, label: Lc) -> Self {
        Self::new(column, label, FieldKind::Date)
    }

    /// Un registro del catálogo `catalog`. Para el de una tabla que no es un catálogo, ver
    /// [`with_records()`](Self::with_records).
    pub fn reference(column: &'static str, label: Lc, catalog: &'static str) -> Self {
        Self::new(column, label, FieldKind::Reference(catalog))
    }

    // **< Field BUILDER >**************************************************************************

    /// Establece el texto de ayuda.
    pub fn with_help(mut self, help: Lc) -> Self {
        self.help = help;
        self
    }

    /// Indica si el campo es obligatorio.
    pub fn with_required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Indica si el campo se muestra como columna en el listado.
    pub fn with_in_list(mut self, in_list: bool) -> Self {
        self.in_list = in_list;
        self
    }

    /// Indica si el listado se puede filtrar por este campo. Sólo en las referencias, las opciones
    /// de un único valor ([`FieldKind::Choice`]) y los campos de sí o no.
    pub fn with_filter(mut self, filter: bool) -> Self {
        debug_assert!(
            matches!(
                self.kind,
                FieldKind::Reference(_) | FieldKind::Choice(_) | FieldKind::Boolean
            ),
            "with_filter() only applies to references, choices and booleans"
        );
        self.filter = filter;
        self
    }

    /// Indica si el listado se puede ordenar por este campo, con un enlace en la cabecera de su
    /// columna. Por eso sólo tiene efecto en los campos que se muestran en él
    /// ([`with_in_list()`](Self::with_in_list)).
    ///
    /// Se suma al orden por nombre y, si el catálogo los tiene, al orden por código y al puesto a
    /// mano. Los registros con el mismo valor siguen el orden predeterminado del listado (el puesto
    /// a mano, si lo hay, y el nombre), y los que no tienen ninguno van siempre al final, también
    /// en orden descendente.
    ///
    /// Sólo en los textos de una línea, los números, las fechas y los campos de sí o no, que se
    /// ordenan por el valor guardado. Un texto se ordena como el nombre, con las reglas de la base
    /// de datos: «Planta 10» va antes que «Planta 2». No vale en las opciones ni en las
    /// referencias, tampoco en las de [`with_records()`](Self::with_records), porque su valor no es
    /// lo que se ve en el listado.
    pub fn with_sort(mut self, sort: bool) -> Self {
        debug_assert!(
            self.has_own_order(),
            "with_sort() only applies to single-line texts, numbers, dates and booleans"
        );
        self.sort = sort && self.has_own_order();
        self
    }

    /// Indica si un texto ofrece, mientras se escribe, los valores que ya tiene su columna.
    ///
    /// Sólo en un texto de una línea ([`text()`](Self::text)). Ofrece los valores de todos los
    /// registros del catálogo, también los desactivados, para no escribir con otra forma uno que
    /// ya existe (la planta de una ubicación, el fabricante de un equipo). Admite también un texto
    /// nuevo.
    ///
    /// El campo es un [`form::select::Autocomplete`] con texto libre, que despliega los valores al
    /// entrar en él si está vacío y busca lo escrito al principio de cualquiera de sus palabras
    /// ([`form::select::Match::WordPrefix`]). Cada valor se ofrece una vez: los que sólo se
    /// distinguen por las mayúsculas, las tildes o los espacios (ver [`util::fold_key()`]), con la
    /// forma que más registros tienen (en MySQL, con su intercalación por defecto, una cualquiera).
    /// Los signos sí distinguen valores: `-1` no es `1`. El listado, el CSV y el historial no
    /// cambian: la columna sigue siendo de texto.
    ///
    /// Al salir del campo, lo escrito que coincide así con un valor ofrecido toma su forma, salvo
    /// que sea el que ya tenía el campo: escribir `Sótano` donde pone «sotano» lo corrige, en ese
    /// registro. Para corregirlo en muchos a la vez, mejor importar un CSV. Sin JavaScript, el
    /// navegador sugiere los valores a su manera y se guarda siempre lo escrito tal cual.
    ///
    /// Los valores se leen de la columna al abrir un formulario que se puede guardar, todos de una
    /// vez, como los registros que ofrece una referencia: es para catálogos de pocos registros. La
    /// consulta recorre la columna entera cada vez, y un índice sobre ella no lo evita, porque
    /// contar los registros de cada valor obliga a leerlos todos.
    ///
    /// El campo envía lo escrito con el nombre de la columna seguido de `_text`, así que el
    /// catálogo no puede tener otra columna con ese nombre. Tampoco vale en los campos de un grupo
    /// ([`Catalog::with_group()`]), que pinta su componente. En los dos casos, la aplicación no
    /// arranca.
    pub fn with_suggestions(mut self, suggestions: bool) -> Self {
        debug_assert!(
            matches!(self.kind, FieldKind::Text),
            "with_suggestions() only applies to text fields"
        );
        self.suggestions = suggestions && matches!(self.kind, FieldKind::Text);
        self
    }

    /// Establece la longitud máxima de un texto, que debe coincidir con la de la columna.
    pub fn with_max_len(mut self, len: usize) -> Self {
        self.max_len = Some(len);
        self
    }

    /// Establece el mínimo y el máximo de un número entero. No tiene efecto en otros tipos.
    pub fn with_range(mut self, min: impl Into<Option<i32>>, max: impl Into<Option<i32>>) -> Self {
        debug_assert!(
            matches!(self.kind, FieldKind::Integer { .. }),
            "with_range() only applies to integer fields"
        );
        if let FieldKind::Integer { .. } = self.kind {
            self.kind = FieldKind::Integer {
                min: min.into(),
                max: max.into(),
            };
        }
        self
    }

    /// Establece el mínimo y el máximo de un número con decimales. No tiene efecto en otros tipos.
    pub fn with_decimal_range(
        mut self,
        min: impl Into<Option<f64>>,
        max: impl Into<Option<f64>>,
    ) -> Self {
        debug_assert!(
            matches!(self.kind, FieldKind::Decimal { .. }),
            "with_decimal_range() only applies to decimal fields"
        );
        if let FieldKind::Decimal { .. } = self.kind {
            self.kind = FieldKind::Decimal {
                min: min.into(),
                max: max.into(),
            };
        }
        self
    }

    /// Establece los registros de otra tabla a los que se refiere un número entero, por su `id`.
    ///
    /// Es para las tablas que no son un catálogo, como la de las cuentas de usuario (para las que
    /// lo son, ver [`reference()`](Self::reference)): `records` da el nombre con el que se muestra
    /// cada registro en el listado y en el historial, y la clave con la que va en el CSV. No tiene
    /// efecto en otros tipos.
    ///
    /// En el formulario se sigue pidiendo el número, así que el campo suele ir en un
    /// [`FieldGroup`], cuyo componente ofrece los registros y que comprueba si se puede elegir el
    /// que llega. Que el registro existe lo garantiza la clave foránea de la columna, que se
    /// declara en la migración: sin ella se guardaría cualquier número.
    pub fn with_records(mut self, records: impl FieldRecords + 'static) -> Self {
        debug_assert!(
            matches!(self.kind, FieldKind::Integer { .. }),
            "with_records() only applies to integer fields"
        );
        debug_assert!(!self.sort, "a field with_records() cannot be sorted");
        if let FieldKind::Integer { .. } = self.kind {
            self.records = Some(Arc::new(records));
            self.sort = false;
        }
        self
    }

    // **< Field GETTERS >**************************************************************************

    // Los registros a los que se refiere, si no son de un catálogo.
    pub(crate) fn records(&self) -> Option<&dyn FieldRecords> {
        self.records.as_deref()
    }

    // Si el valor guardado se ordena como el que se muestra: no el de una opción ni el `id` de otro
    // registro, que se muestran con su etiqueta o con su nombre.
    fn has_own_order(&self) -> bool {
        self.records.is_none()
            && matches!(
                self.kind,
                FieldKind::Text
                    | FieldKind::Boolean
                    | FieldKind::Integer { .. }
                    | FieldKind::Decimal { .. }
                    | FieldKind::Date
            )
    }

    // Si guarda el `id` de otro registro, de un catálogo o de otra tabla.
    pub(crate) fn is_reference(&self) -> bool {
        matches!(self.kind, FieldKind::Reference(_)) || self.records.is_some()
    }
}
