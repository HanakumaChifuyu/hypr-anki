use sqlx::prelude::FromRow;

#[derive(Debug, Clone, FromRow)]
pub struct Deck {
    pub id: uuid::Uuid,
    pub name: String,

    pub folder_id: Option<uuid::Uuid>,
    pub config_id: uuid::Uuid,

    pub created_at: i64,
    pub updated_at: i64,
}
