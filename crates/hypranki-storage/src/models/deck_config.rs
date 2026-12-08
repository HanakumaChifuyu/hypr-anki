use sqlx::prelude::FromRow;

#[derive(Debug, Clone, FromRow)]
pub struct DeckConfig {
    pub id: uuid::Uuid,
    pub name: String,
}
