use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{Sqlite, SqliteConnection};

use crate::models::card::Card;

fn now() -> Result<i64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_millis()
        .try_into()?)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CardSyncPayload {
    Insert {
        id: uuid::Uuid,
        card_type_id: uuid::Uuid,
        deck_id: uuid::Uuid,
        content: BTreeMap<String, Value>,
        created_at: i64,
        updated_at: i64,
    },
}

pub async fn create_card(
    conn: &mut SqliteConnection,
    card_type_id: uuid::Uuid,
    deck_id: uuid::Uuid,
    content: &BTreeMap<String, Value>,
) -> Result<Card> {
    let now = now()?;
    let card = sqlx::query_as::<_, Card>(
        "INSERT INTO CARDS (id, deck_id, card_type_id, content, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?)
         RETURNING id, deck_id, card_type_id, content, created_at, updated_at",
    )
    .bind(uuid::Uuid::now_v7())
    .bind(deck_id)
    .bind(card_type_id)
    .bind(sqlx::types::Json(content))
    .bind(now)
    .bind(now)
    .fetch_one(conn)
    .await?;
    Ok(card)
}

pub async fn find_all(conn: &mut SqliteConnection) -> Result<Vec<Card>> {
    Ok(sqlx::query_as(
        "SELECT *
         FROM CARDS
         ORDER BY created_at DESC, id DESC
         ",
    )
    .fetch_all(conn)
    .await?)
}

pub async fn page_query(
    conn: &mut SqliteConnection,
    page_size: i64,
    page: i64,
) -> Result<Vec<Card>> {
    Ok(sqlx::query_as(
        "SELECT * 
            FROM CARDS
            ORDER BY created_at DESC, id DESC
            LIMIT ? OFFSET ?",
    )
    .bind(page_size)
    .bind(
        page.checked_sub(1)
            .ok_or_else(|| anyhow!("整数运算溢出"))?
            .checked_mul(page_size)
            .ok_or_else(|| anyhow!("整数运算溢出"))?,
    )
    .fetch_all(conn)
    .await?)
}

pub async fn find_all_by_card_type(
    conn: &mut SqliteConnection,
    card_type_id: uuid::Uuid,
) -> Result<Vec<Card>> {
    Ok(sqlx::query_as(
        "SELECT * 
            FROM CARDS
            WHERE card_type_id = ?
            ORDER BY created_at DESC, id DESC",
    )
    .bind(card_type_id)
    .fetch_all(conn)
    .await?)
}

pub async fn exist_by_card_type(
    conn: &mut SqliteConnection,
    card_type_id: uuid::Uuid,
) -> Result<bool> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM CARDS WHERE card_type_id = ?)")
            .bind(card_type_id)
            .fetch_one(conn)
            .await?,
    )
}

pub async fn delete_by_card_type(
    conn: &mut SqliteConnection,
    card_type_id: uuid::Uuid,
) -> Result<u64> {
    Ok(sqlx::query("DELETE FROM CARDS WHERE card_type_id = ?")
        .bind(card_type_id)
        .execute(conn)
        .await?
        .rows_affected())
}

pub async fn delete_by_ids(conn: &mut SqliteConnection, ids: &[uuid::Uuid]) -> Result<u64> {
    if ids.is_empty() {
        return Ok(0);
    }

    let mut qb = sqlx::QueryBuilder::<Sqlite>::new("DELETE FROM CARDS WHERE id IN (");
    let mut seq = qb.separated(", ");
    for id in ids {
        seq.push_bind(id);
    }
    qb.push(")");

    let result = qb.build().execute(conn).await?;
    Ok(result.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Result;
    use sqlx::Sqlite;
    use sqlx::pool::PoolConnection;

    use crate::db::pool::SqlitePool;

    async fn create_conn() -> Result<PoolConnection<Sqlite>> {
        let pool = SqlitePool {
            inner_pool: SqlitePool::init_in_memory_pool().await?,
        };

        pool.initialize_database().await?;
        Ok(pool.inner_pool.acquire().await?)
    }

    // #[tokio::test]
    async fn test_card() -> Result<()> {
        let mut conn = create_conn().await?;
        let config_id = uuid::Uuid::now_v7();
        sqlx::query("INSERT INTO DECKCONFIGS (id, name) VALUES (?, ?)")
            .bind(config_id)
            .bind("default")
            .execute(&mut *conn)
            .await?;
        // TODO:等创建好deck_config再重新补完测试逻辑
        let deck =
            crate::repository::deck::create_deck(&mut conn, "英语词库", None, config_id).await?;
        let (card_type, _) =
            crate::repository::card_type::create_card_type(&mut conn, "基础卡片", &[]).await?;
        let card_content: BTreeMap<String, Value> = BTreeMap::new();

        for _i in 0..10 {
            create_card(&mut conn, card_type.id, deck.id, &card_content).await?;
        }
        let cards = find_all_by_card_type(&mut conn, card_type.id).await?;
        assert_eq!(cards.len(), 10);
        delete_by_card_type(&mut conn, card_type.id).await?;

        let cards = find_all_by_card_type(&mut conn, card_type.id).await?;
        assert_eq!(cards.len(), 0);

        Ok(())
    }
}
