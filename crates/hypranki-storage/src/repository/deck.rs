use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use sqlx::SqliteConnection;

use crate::models::deck::Deck;

fn now() -> Result<i64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_millis()
        .try_into()?)
}

pub async fn create_deck(
    conn: &mut SqliteConnection,
    name: &str,
    folder_id: Option<uuid::Uuid>,
    config_id: uuid::Uuid,
) -> Result<Deck> {
    let now = now()?;

    let deck = sqlx::query_as::<_, Deck>(
        "INSERT INTO DECKS (id, name, folder_id, config_id, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?)
         RETURNING id, name, folder_id, config_id, created_at, updated_at",
    )
    .bind(uuid::Uuid::now_v7())
    .bind(name)
    .bind(folder_id)
    .bind(config_id)
    .bind(now)
    .bind(now)
    .fetch_one(conn)
    .await?;

    Ok(deck)
}

pub async fn delete_by_id(conn: &mut SqliteConnection, id: uuid::Uuid) -> Result<bool> {
    Ok(sqlx::query("DELETE FROM DECKS WHERE id = ? ")
        .bind(id)
        .execute(conn)
        .await?
        .rows_affected()
        > 0)
}
