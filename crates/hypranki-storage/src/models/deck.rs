use sqlx::prelude::FromRow;

#[derive(Debug, Clone, FromRow)]
pub struct Deck {
    pub id: i64,
    pub name: String,

    pub folder_id: Option<i64>,
    pub config_id: i64,

    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}
