use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FieldType {
    Text,
    Media,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Field {
    pub key: String,
    pub label: Option<String>,
    pub description: Option<String>,
    pub field_type: FieldType,
    pub required: bool,
    pub writability: bool,
}

#[derive(Debug, Clone, FromRow)]
pub struct CardType {
    pub id: uuid::Uuid,
    pub name: String,

    #[sqlx(json)]
    pub fields: Vec<Field>,

    pub created_at: i64,
    pub updated_at: i64,
}
