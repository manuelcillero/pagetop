//! Handlers HTTP para el mantenimiento de usuarios, roles, bloques de permisos y permisos.
//!
//! Las páginas de usuarios, roles, bloques de permisos y permisos se declaran en el panel de
//! administración (ver `declare_admin_pages()`), y sus rutas exigen el permiso de su página, que
//! PageTop comprueba antes de llegar al handler. Los handlers sólo comprueban los permisos más
//! concretos (bloquear cuentas, asignar permisos a un rol).

pub(crate) mod bundles;
pub(crate) mod permissions;
pub(crate) mod roles;
pub(crate) mod users;

use pagetop::prelude::*;
use pagetop_seaorm::db::*;

use std::collections::HashMap;

use crate::account::Account;
use crate::component::admin::{PermissionGroups, PermissionItem};
use crate::error::AuthError;
use crate::fields::FormFields;
use crate::service::MACHINE_NAME_MAX_CHARS;
use crate::service::role_admin::RoleBundle;

// Cuenta de quien hace la petición, para auditar lo que cambia. Las rutas del panel sólo llegan a
// sus handlers con sesión, así que sin ella se deniega el acceso.
pub(crate) fn acting_user_id(request: &HttpRequest) -> Result<i32, ErrorPage> {
    request
        .extension::<Account>()
        .map(Account::id)
        .ok_or_else(|| ErrorPage::AccessDenied(request.clone()))
}

// Los datos propios de un formulario de un rol o de una cuenta, `T`, y los valores de los campos de
// otras extensiones, por su nombre: sólo los nombres con punto (ver `crate::fields`), para no
// retener ni llevar a la transacción el resto del cuerpo. `None` si el cuerpo no es un formulario
// válido.
pub(crate) fn parse_form<T: serde::de::DeserializeOwned>(
    raw: &web::RawForm,
) -> Option<(T, HashMap<String, String>)> {
    let values = serde_qs::from_bytes::<HashMap<String, String>>(&raw.0)
        .ok()?
        .into_iter()
        .filter(|(name, _)| name.contains('.'))
        .collect();
    Some((serde_qs::from_bytes(&raw.0).ok()?, values))
}

// Comprueba los campos de otras extensiones: los mensajes de los que no son válidos o, si no se han
// podido comprobar, el genérico, como un error de la base de datos al guardar (con el motivo en las
// trazas), para repintar el formulario sin perder lo enviado.
pub(crate) async fn check_fields<R: Sync + 'static>(
    fields: &mut FormFields<R>,
    record: Option<&R>,
) -> Vec<Lc> {
    match fields.check(record).await {
        Ok(errors) => errors,
        Err(err) => vec![map_auth_error(&AuthError::from(err))],
    }
}

// Un error de la base de datos al leer los campos de otras extensiones: no se puede mostrar la
// ficha.
pub(crate) fn fields_error(request: HttpRequest, err: DbErr) -> ErrorPage {
    trace::error!("Cannot read the fields of other extensions in a record: {err}");
    ErrorPage::InternalError(request)
}

// Botón «Historial» de una ficha, que lleva a `path`, si la aplicación declara una fuente del
// historial (ver `pagetop_seaorm::db::audit`); sin ella no hay historial que mostrar.
pub(crate) fn history_button(path: String) -> Option<Button> {
    audit::history_source().map(|_| {
        Button::anchor(t!("btn-history"), path).with_style(button::Style::Outline(Intent::Neutral))
    })
}

// Página del historial del registro `id` de la entidad `entity` (`trail::USERS`, `trail::ROLES`),
// con su título, la tabla que completa `table` con las columnas y los valores de cada ficha, y el
// botón para volver a la ficha (`back`). Sin fuente del historial, la página no existe.
pub(crate) async fn history_page(
    request: HttpRequest,
    title: Lc,
    entity: &'static str,
    id: i32,
    back: String,
    table: impl FnOnce(audit::HistoryTable) -> audit::HistoryTable,
) -> Result<Response, ErrorPage> {
    let Some(source) = audit::history_source() else {
        return Err(ErrorPage::NotFound(request));
    };
    let entries = match source.history(entity, &id.to_string()).await {
        Ok(entries) => entries,
        Err(err) => {
            trace::error!("Cannot read the history of {entity} {id}: {err}");
            return Err(ErrorPage::InternalError(request));
        }
    };
    let page = Page::admin(request);
    let back = page.route(back);
    Ok(page
        .with_title(title)
        .with_child(table(audit::HistoryTable::new().with_entries(entries)))
        .with_child(Button::back(back))
        .render()
        .await
        .into_response())
}

// Catálogo de permisos agrupado, con los de `granted` concedidos y, en cada permiso, las etiquetas
// de los bloques de `bundles` que lo incluyen (los de un rol; ninguno en un bloque).
pub(crate) fn permission_groups(
    granted: &[String],
    bundles: &[RoleBundle],
    cx: &Context,
) -> PermissionGroups {
    let registry = PermissionRegistry::global();
    registry
        .groups_sorted(cx)
        .into_iter()
        .map(|(group, group_label)| {
            let permissions = registry
                .by_group(group)
                .map(|permission| {
                    let key = permission.key();
                    let includes = |keys: &[String]| keys.iter().any(|k| k.as_str() == key);
                    PermissionItem {
                        granted: includes(granted),
                        bundles: bundles
                            .iter()
                            .filter(|role_bundle| includes(&role_bundle.permission_keys))
                            .map(|role_bundle| role_bundle.bundle.label.clone())
                            .collect(),
                        label: permission.label(),
                        key,
                    }
                })
                .collect();
            (group_label.clone(), permissions)
        })
        .collect()
}

// Un bloque por grupo del catálogo con los permisos que se tienen, sin los grupos que no tienen
// ninguno, o un único bloque con `empty` si no hay ninguno. Con `origin`, cada permiso dice de
// dónde le llega al rol: si es propio y qué bloques lo incluyen.
pub(crate) fn permission_blocks(
    groups: &PermissionGroups,
    origin: bool,
    empty: Lc,
    cx: &Context,
) -> Vec<Block> {
    let own = t!("value-permission-own").lookup(cx).unwrap_or_default();
    let blocks: Vec<Block> = groups
        .iter()
        .filter_map(|(group_label, permissions)| {
            let mut table = Table::new().with_prop(PropsOp::add_classes("user-admin-table"));
            if origin {
                table = table
                    .with_column(t!("col-permission"))
                    .with_column(t!("col-origin"));
            }
            let mut any = false;
            for permission in permissions {
                if !permission.granted && permission.bundles.is_empty() {
                    continue;
                }
                any = true;
                let mut row = table::Row::new().with_cell(permission.label.clone());
                if origin {
                    let mut text = String::new();
                    if permission.granted {
                        text.push_str(&own);
                    }
                    for bundle in &permission.bundles {
                        if !text.is_empty() {
                            text.push_str(", ");
                        }
                        text.push_str(bundle);
                    }
                    row = row.with_cell(text);
                }
                table = table.with_row(row);
            }
            any.then(|| {
                Block::new()
                    .with_title(group_label.clone())
                    .with_child(table)
            })
        })
        .collect();

    if blocks.is_empty() {
        return vec![
            Block::new()
                .with_title(t!("title-admin-permissions"))
                .with_child(Table::new().with_empty(empty)),
        ];
    }
    blocks
}

// Traduce un `AuthError` a su clave Lc, para mostrarlo en el formulario que falló. Cubre tanto
// los errores de autenticación existentes como los nuevos de administración.
pub(crate) fn map_auth_error(err: &AuthError) -> Lc {
    match err {
        AuthError::PasswordTooShort(n) => {
            t!("error-password-too-short").with_arg("n", n.to_string())
        }
        AuthError::PasswordMismatch => t!("error-password-mismatch"),
        AuthError::InvalidSigningCode { min, max } => t!("error-signing-code-invalid")
            .with_arg("min", min.to_string())
            .with_arg("max", max.to_string()),
        AuthError::SigningCodeMismatch => t!("error-signing-code-mismatch"),
        AuthError::InvalidTimezone => t!("error-invalid-timezone"),
        AuthError::InvalidLanguage => t!("error-invalid-language"),
        AuthError::InvalidTheme => t!("error-invalid-theme"),
        AuthError::AboutTooLong(n) => t!("error-about-too-long").with_arg("n", n.to_string()),
        AuthError::DisplayNameTooLong(n) => {
            t!("error-display-name-too-long").with_arg("n", n.to_string())
        }
        AuthError::UsernameTaken => t!("error-username-taken"),
        AuthError::InvalidUsername => t!("error-invalid-username"),
        AuthError::InvalidEmail => t!("error-invalid-email"),
        AuthError::EmailTaken => t!("error-email-taken"),
        AuthError::SameEmail => t!("error-same-email"),
        AuthError::TooManyRequests => t!("error-too-many-requests"),
        AuthError::AccountLocked => t!("error-account-locked"),
        AuthError::UserNotFound => t!("error-user-not-found"),
        AuthError::RoleNotFound => t!("error-role-not-found"),
        AuthError::RoleMachineNameTaken => t!("error-role-machine-name-taken"),
        AuthError::InvalidMachineName => {
            t!("error-invalid-machine-name").with_number("n", u32::from(MACHINE_NAME_MAX_CHARS))
        }
        AuthError::InvalidRoleLabel(n) => {
            t!("error-invalid-role-label").with_arg("n", n.to_string())
        }
        AuthError::RoleLocked => t!("error-role-locked"),
        AuthError::RoleInUse => t!("error-role-in-use"),
        AuthError::BundleNotFound => t!("error-bundle-not-found"),
        AuthError::BundleMachineNameTaken => t!("error-bundle-machine-name-taken"),
        AuthError::InvalidBundleLabel(n) => {
            t!("error-invalid-bundle-label").with_arg("n", n.to_string())
        }
        AuthError::BundleInUse => t!("error-bundle-in-use"),
        AuthError::LastAdministrator => t!("error-last-administrator"),
        AuthError::CannotBlockSelf => t!("error-cannot-block-self"),
        AuthError::CannotModifyOwnAdminFlag => t!("error-cannot-modify-own-admin-flag"),
        AuthError::UnknownPermission(_) => t!("error-unknown-permission"),
        AuthError::AccountAwaitingApproval => t!("error-account-awaiting-approval"),
        AuthError::ExternalUnavailable => t!("error-external-unavailable"),
        AuthError::PasswordManagedExternally => t!("error-password-managed"),
        AuthError::IdentityTaken => t!("error-identity-taken"),
        AuthError::ProtectedAccount => t!("error-protected-account"),
        AuthError::AdministratorAccount => t!("error-administrator-account"),
        AuthError::NotPendingIdentity => t!("error-not-pending-identity"),
        // Quien usa la aplicación sólo ve el mensaje genérico; el motivo (también el de un auditor
        // que falla, que deshace el cambio) queda en las trazas para quien la opera.
        AuthError::Database(err) => {
            trace::error!("Account operation failed: {err}");
            t!("error-internal")
        }
        _ => t!("error-internal"),
    }
}
