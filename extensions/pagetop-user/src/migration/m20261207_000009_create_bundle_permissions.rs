use pagetop_seaorm::migration::*;

use super::m20261207_000008_create_permission_bundles::PermissionBundles;

pub struct Migration;

#[pagetop::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(BundlePermissions::Table)
                    .if_not_exists()
                    .col(integer(BundlePermissions::BundleId))
                    .col(string_len(BundlePermissions::PermissionKey, 190))
                    .col(timestamp(BundlePermissions::GrantedAt).default(Expr::current_timestamp()))
                    .primary_key(
                        Index::create()
                            .col(BundlePermissions::BundleId)
                            .col(BundlePermissions::PermissionKey),
                    )
                    .foreign_key(
                        ForeignKey::create()
                            .from(BundlePermissions::Table, BundlePermissions::BundleId)
                            .to(PermissionBundles::Table, PermissionBundles::Id)
                            .on_delete(ForeignKeyAction::Cascade),
                    )
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(BundlePermissions::Table).to_owned())
            .await
    }
}

#[derive(DeriveIden)]
pub enum BundlePermissions {
    Table,
    BundleId,
    PermissionKey,
    GrantedAt,
}
