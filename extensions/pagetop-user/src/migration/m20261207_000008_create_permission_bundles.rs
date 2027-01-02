use pagetop_seaorm::migration::*;

pub struct Migration;

#[pagetop::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                table_auto(PermissionBundles::Table)
                    .col(pk_auto(PermissionBundles::Id))
                    .col(string_len_uniq(PermissionBundles::MachineName, 64))
                    .col(string_len(PermissionBundles::Label, 128))
                    .col(text_null(PermissionBundles::Description))
                    .col(integer(PermissionBundles::DisplayOrder).default(0))
                    .to_owned(),
            )
            .await
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .drop_table(Table::drop().table(PermissionBundles::Table).to_owned())
            .await
    }
}

#[derive(DeriveIden)]
pub enum PermissionBundles {
    Table,
    Id,
    MachineName,
    Label,
    Description,
    DisplayOrder,
}
