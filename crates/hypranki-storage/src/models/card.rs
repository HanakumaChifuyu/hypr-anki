use std::collections::BTreeMap;

use serde_json::Value;
use sqlx::prelude::FromRow;

#[derive(Debug, Clone, FromRow)]
pub struct Card {
    pub id: uuid::Uuid,
    pub deck_id: uuid::Uuid,

    pub card_type_id: uuid::Uuid,
    #[sqlx(json)]
    pub content: BTreeMap<String, Value>,

    pub created_at: i64,
    pub updated_at: i64,
}
