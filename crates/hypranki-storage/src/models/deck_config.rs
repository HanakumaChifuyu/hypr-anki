use sqlx::prelude::FromRow;

#[derive(Debug, Clone, FromRow)]
pub struct DeckConfig {
    pub id: i64,
    pub name: String,
}
