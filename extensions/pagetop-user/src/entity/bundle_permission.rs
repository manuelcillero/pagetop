use pagetop_seaorm::db::*;

#[derive(Clone, Debug, DeriveEntityModel, PartialEq)]
#[sea_orm(table_name = "bundle_permissions")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub bundle_id: i32,
    #[sea_orm(primary_key, auto_increment = false)]
    pub permission_key: String,
    pub granted_at: DateTimeUtc,
}

#[derive(Clone, Copy, Debug, DeriveRelation, EnumIter)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::permission_bundle::Entity",
        from = "Column::BundleId",
        to = "super::permission_bundle::Column::Id",
        on_delete = "Cascade"
    )]
    PermissionBundle,
}

impl Related<super::permission_bundle::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::PermissionBundle.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
