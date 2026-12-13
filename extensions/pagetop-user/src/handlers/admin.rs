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

use crate::LOCALES_USER;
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
        Button::anchor(Lc::t("btn-history", &LOCALES_USER), path)
            .with_style(button::Style::Outline(Intent::Neutral))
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
    let own = Lc::t("value-permission-own", &LOCALES_USER)
        .lookup(cx)
        .unwrap_or_default();
    let blocks: Vec<Block> = groups
        .iter()
        .filter_map(|(group_label, permissions)| {
            let mut table = Table::new().with_prop(PropsOp::add_classes("user-admin-table"));
            if origin {
                table = table
                    .with_column(Lc::t("col-permission", &LOCALES_USER))
                    .with_column(Lc::t("col-origin", &LOCALES_USER));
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
                .with_title(Lc::t("title-admin-permissions", &LOCALES_USER))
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
            Lc::t("error-password-too-short", &LOCALES_USER).with_arg("n", n.to_string())
        }
        AuthError::PasswordMismatch => Lc::t("error-password-mismatch", &LOCALES_USER),
        AuthError::InvalidSigningCode { min, max } => {
            Lc::t("error-signing-code-invalid", &LOCALES_USER)
                .with_arg("min", min.to_string())
                .with_arg("max", max.to_string())
        }
        AuthError::SigningCodeMismatch => Lc::t("error-signing-code-mismatch", &LOCALES_USER),
        AuthError::InvalidTimezone => Lc::t("error-invalid-timezone", &LOCALES_USER),
        AuthError::InvalidLanguage => Lc::t("error-invalid-language", &LOCALES_USER),
        AuthError::InvalidTheme => Lc::t("error-invalid-theme", &LOCALES_USER),
        AuthError::AboutTooLong(n) => {
            Lc::t("error-about-too-long", &LOCALES_USER).with_arg("n", n.to_string())
        }
        AuthError::DisplayNameTooLong(n) => {
            Lc::t("error-display-name-too-long", &LOCALES_USER).with_arg("n", n.to_string())
        }
        AuthError::UsernameTaken => Lc::t("error-username-taken", &LOCALES_USER),
        AuthError::InvalidUsername => Lc::t("error-invalid-username", &LOCALES_USER),
        AuthError::InvalidEmail => Lc::t("error-invalid-email", &LOCALES_USER),
        AuthError::EmailTaken => Lc::t("error-email-taken", &LOCALES_USER),
        AuthError::SameEmail => Lc::t("error-same-email", &LOCALES_USER),
        AuthError::TooManyRequests => Lc::t("error-too-many-requests", &LOCALES_USER),
        AuthError::AccountLocked => Lc::t("error-account-locked", &LOCALES_USER),
        AuthError::UserNotFound => Lc::t("error-user-not-found", &LOCALES_USER),
        AuthError::RoleNotFound => Lc::t("error-role-not-found", &LOCALES_USER),
        AuthError::RoleMachineNameTaken => Lc::t("error-role-machine-name-taken", &LOCALES_USER),
        AuthError::InvalidMachineName => Lc::t("error-invalid-machine-name", &LOCALES_USER)
            .with_number("n", u32::from(MACHINE_NAME_MAX_CHARS)),
        AuthError::InvalidRoleLabel(n) => {
            Lc::t("error-invalid-role-label", &LOCALES_USER).with_arg("n", n.to_string())
        }
        AuthError::RoleLocked => Lc::t("error-role-locked", &LOCALES_USER),
        AuthError::RoleInUse => Lc::t("error-role-in-use", &LOCALES_USER),
        AuthError::BundleNotFound => Lc::t("error-bundle-not-found", &LOCALES_USER),
        AuthError::BundleMachineNameTaken => {
            Lc::t("error-bundle-machine-name-taken", &LOCALES_USER)
        }
        AuthError::InvalidBundleLabel(n) => {
            Lc::t("error-invalid-bundle-label", &LOCALES_USER).with_arg("n", n.to_string())
        }
        AuthError::BundleInUse => Lc::t("error-bundle-in-use", &LOCALES_USER),
        AuthError::LastAdministrator => Lc::t("error-last-administrator", &LOCALES_USER),
        AuthError::CannotBlockSelf => Lc::t("error-cannot-block-self", &LOCALES_USER),
        AuthError::CannotModifyOwnAdminFlag => {
            Lc::t("error-cannot-modify-own-admin-flag", &LOCALES_USER)
        }
        AuthError::UnknownPermission(_) => Lc::t("error-unknown-permission", &LOCALES_USER),
        AuthError::AccountAwaitingApproval => {
            Lc::t("error-account-awaiting-approval", &LOCALES_USER)
        }
        AuthError::ExternalUnavailable => Lc::t("error-external-unavailable", &LOCALES_USER),
        AuthError::PasswordManagedExternally => Lc::t("error-password-managed", &LOCALES_USER),
        AuthError::IdentityTaken => Lc::t("error-identity-taken", &LOCALES_USER),
        AuthError::ProtectedAccount => Lc::t("error-protected-account", &LOCALES_USER),
        AuthError::AdministratorAccount => Lc::t("error-administrator-account", &LOCALES_USER),
        AuthError::NotPendingIdentity => Lc::t("error-not-pending-identity", &LOCALES_USER),
        // Quien usa la aplicación sólo ve el mensaje genérico; el motivo (también el de un auditor
        // que falla, que deshace el cambio) queda en las trazas para quien la opera.
        AuthError::Database(err) => {
            trace::error!("Account operation failed: {err}");
            Lc::t("error-internal", &LOCALES_USER)
        }
        _ => Lc::t("error-internal", &LOCALES_USER),
    }
}
