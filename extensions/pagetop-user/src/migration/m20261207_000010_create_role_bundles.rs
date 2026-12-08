use pagetop_seaorm::migration::*;

use super::m20260629_000002_create_roles::Roles;
use super::m20261207_000008_create_permission_bundles::PermissionBundles;

pub struct Migration;

#[pagetop::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(RoleBundles::Table)
                    .if_not_exists()
                    .col(integer(RoleBundles::RoleId))
                    .col(integer(RoleBundles::BundleId))
                    .col(timestamp(RoleBundles::GrantedAt).default(Expr::current_timestamp()))
                    .primary_key(
                        Index::create()
                            .col(RoleBundles::RoleId)
                            .col(RoleBundles::BundleId),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(RoleBundles::Table, RoleBundles::RoleId)
                            .to(Roles::Table, Roles::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    // Sin borrado en cascada: un bloque incluido en algún rol no se borra.
                    .foreign_key(
                        ForeignKey::create()
                            .from(RoleBundles::Table, RoleBundles::BundleId)
                            .to(PermissionBundles::Table, PermissionBundles::Id),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(RoleBundles::Table).to_owned())
            .await
    }
}

#[derive(DeriveIden)]
pub enum RoleBundles {
    Table,
    RoleId,
    BundleId,
    GrantedAt,
}
