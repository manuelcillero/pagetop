use pagetop_seaorm::migration::*;

use super::m20260629_000002_create_roles::Roles;

pub struct Migration;

#[pagetop::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // Permisos efectivos de cada rol: los suyos más los de sus bloques. Se recalculan al
        // escribir unos u otros, y es la tabla que consulta la sesión en cada petición.
        manager
            .create_table(
                Table::create()
                    .table(RoleEffectivePermissions::Table)
                    .if_not_exists()
                    .col(integer(RoleEffectivePermissions::RoleId))
                    .col(string_len(RoleEffectivePermissions::PermissionKey, 190))
                    .primary_key(
                        Index::create()
                            .col(RoleEffectivePermissions::RoleId)
                            .col(RoleEffectivePermissions::PermissionKey),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(
                                RoleEffectivePermissions::Table,
                                RoleEffectivePermissions::RoleId,
                            )
                            .to(Roles::Table, Roles::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(
                Table::drop()
                    .table(RoleEffectivePermissions::Table)
                    .to_owned(),
            )
            .await
    }
}

#[derive(DeriveIden)]
pub enum RoleEffectivePermissions {
    Table,
    RoleId,
    PermissionKey,
}
