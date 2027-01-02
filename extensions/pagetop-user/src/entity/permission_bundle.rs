use pagetop_seaorm::db::*;

#[derive(Clone, Debug, DeriveEntityModel, PartialEq)]
#[sea_orm(table_name = "permission_bundles")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i32,
    #[sea_orm(unique)]
    pub machine_name: String,
    pub label: String,
    pub description: Option<String>,
    pub display_order: i32,
    pub created_at: DateTimeUtc,
    pub updated_at: DateTimeUtc,
}

#[derive(Clone, Copy, Debug, DeriveRelation, EnumIter)]
pub enum Relation {
    #[sea_orm(has_many = "super::bundle_permission::Entity")]
    BundlePermissions,
    #[sea_orm(has_many = "super::role_bundle::Entity")]
    RoleBundles,
}

impl Related<super::bundle_permission::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::BundlePermissions.def()
    }
}

impl Related<super::role_bundle::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::RoleBundles.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
