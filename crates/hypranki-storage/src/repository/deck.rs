use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use sqlx::SqliteConnection;

use crate::models::deck::Deck;

fn now() -> Result<i64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64)
}

pub async fn create_deck(
    conn: &mut SqliteConnection,
    name: &str,
    folder_id: Option<i64>,
    config_id: i64,
) -> Result<Deck> {
    let now = now()?;
    let deck = sqlx::query_as::<_, Deck>(
        "INSERT INTO DECKS (name, folder_id, config_id, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?)
         RETURNING id, name, folder_id, config_id, created_at, updated_at,deleted_at",
    )
    .bind(name)
    .bind(folder_id)
    .bind(config_id)
    .bind(now)
    .bind(now)
    .fetch_one(conn)
    .await?;

    Ok(deck)
}
