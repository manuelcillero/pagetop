use pagetop_seaorm::migration::*;

pub struct Migration;

#[pagetop::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                table_auto(Users::Table)
                    .col(pk_auto(Users::Id))
                    // El nombre de usuario y el email con sus mayúsculas (ver `identity.rs`).
                    .col(string_len(Users::Username, 64))
                    .col(string_len(Users::Email, 254))
                    // Formas para buscar y comparar sin distinguir mayúsculas, que pueden ser más
                    // largas que el original (en minúsculas, un carácter puede ocupar dos), y
                    // *hash* del esqueleto de confusión del nombre (ver `identity.rs`).
                    .col(string_len_uniq(Users::UsernameKey, 255))
                    .col(char_len_uniq(Users::UsernameSkeleton, 64))
                    .col(string_len_uniq(Users::EmailKey, 255))
                    .col(timestamp_null(Users::EmailVerifiedAt))
                    // Nueva dirección pedida en el perfil, hasta que se confirma desde ella.
                    .col(string_len_null(Users::PendingEmail, 254))
                    .col(string(Users::PasswordHash))
                    // 0=Blocked, 1=Active, 2=Pending, 3=AwaitingApproval
                    .col(small_integer(Users::Status).default(1))
                    // Idioma (`"es-ES"`), con la longitud que RFC 5646 (BCP 47) recomienda admitir.
                    .col(string_len_null(Users::Language, 35))
                    .col(string_len_null(Users::Timezone, 64))
                    .col(string_len_null(Users::Theme, 64))
                    // Densidad de las tablas de los listados que eligió (`"compact"`), con el
                    // nombre de `table::Density` del núcleo.
                    .col(string_len_null(Users::TableDensity, 16))
                    .col(string_len_null(Users::DisplayName, 128))
                    // Texto libre «Sobre mí» que el propio usuario escribe en su perfil.
                    .col(text_null(Users::About))
                    .col(timestamp_null(Users::LastLoginAt))
                    .col(timestamp_null(Users::LastAccessAt))
                    .col(integer(Users::FailedLoginCount).default(0))
                    .col(timestamp_null(Users::FailedLoginAt))
                    .col(timestamp_null(Users::LockedUntil))
                    // Clave de firma, si la tiene (ver `signing`), y sus fallos seguidos más los
                    // intentos en curso, que no cuentan para el bloqueo de la cuenta.
                    .col(string_null(Users::SigningCodeHash))
                    .col(integer(Users::SigningCodeFailures).default(0))
                    // Acceso total al sistema, sin pasar por roles ni permisos.
                    .col(boolean(Users::IsAdmin).default(false))
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(Users::Table).to_owned())
            .await
    }
}

#[derive(DeriveIden)]
pub enum Users {
    Table,
    Id,
    Username,
    Email,
    UsernameKey,
    UsernameSkeleton,
    EmailKey,
    EmailVerifiedAt,
    PendingEmail,
    PasswordHash,
    Status,
    Language,
    Timezone,
    Theme,
    TableDensity,
    DisplayName,
    About,
    LastLoginAt,
    LastAccessAt,
    FailedLoginCount,
    FailedLoginAt,
    LockedUntil,
    SigningCodeHash,
    SigningCodeFailures,
    IsAdmin,
}
