use sqlx::prelude::FromRow;

#[derive(Debug, Clone, FromRow)]
pub struct Folder {
    pub id: uuid::Uuid,
    pub name: String,
    pub parent_id: Option<uuid::Uuid>,

    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}
