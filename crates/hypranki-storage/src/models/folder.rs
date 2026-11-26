use sqlx::prelude::FromRow;

#[derive(Debug, Clone, FromRow)]
pub struct Folder {
    pub id: i64,
    pub name: String,
    pub parent_id: Option<i64>,

    pub created_at: i64,
    pub updated_at: i64,
}
