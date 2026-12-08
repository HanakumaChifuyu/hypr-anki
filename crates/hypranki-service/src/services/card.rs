use std::collections::BTreeMap;

use anyhow::{Error, Result};
use hypranki_storage::models::card::Card;
use hypranki_storage::repository::card_type;
use serde_json::Value;
use sqlx::{Connection, SqliteConnection};

#[derive(Debug, thiserror::Error)]
pub enum CardError {
    #[error("Unable to find cardtype uuid:{id}")]
    CardTypeMiss { id: uuid::Uuid },
}

pub async fn create(
    conn: &mut SqliteConnection,
    card_type_id: uuid::Uuid,
    deck_id: uuid::Uuid,
    content: &BTreeMap<String, Value>,
) -> Result<Card> {
    let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;

    let card_type = card_type::find_by_id(&mut tx, card_type_id)
        .await?
        .ok_or_else(|| CardError::CardTypeMiss { id: card_type_id })?;

    todo!();
}
