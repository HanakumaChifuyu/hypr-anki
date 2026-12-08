use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Error, Result, anyhow};
use sqlx::SqliteConnection;

use crate::models::card_type::{CardType, Field};

fn now() -> Result<i64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_millis()
        .try_into()?)
}

pub async fn create_card_type(
    conn: &mut SqliteConnection,
    name: &str,
    fields: &[Field],
) -> Result<CardType> {
    let now = now()?;
    let card_type = sqlx::query_as(
        "INSERT INTO CARDTYPES (id, name,fields, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?)
         RETURNING id, name, fields, created_at, updated_at",
    )
    .bind(uuid::Uuid::now_v7())
    .bind(name)
    .bind(sqlx::types::Json(fields))
    .bind(now)
    .bind(now)
    .fetch_one(conn)
    .await?;

    Ok(card_type)
}
pub async fn exist_by_name(conn: &mut SqliteConnection, name: &str) -> Result<bool> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM CARDTYPES WHERE NAME =?)")
            .bind(name)
            .fetch_one(conn)
            .await?,
    )
}
pub async fn find_all(conn: &mut SqliteConnection) -> Result<Vec<CardType>> {
    Ok(sqlx::query_as(
        "SELECT *
         FROM CARDTYPES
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
) -> Result<Vec<CardType>> {
    Ok(sqlx::query_as(
        "SELECT * 
            FROM CARDTYPES
            ORDER BY created_at DESC, id DESC
            LIMIT ? OFFSET ?",
    )
    .bind(page_size)
    .bind(
        page.checked_sub(1)
            .ok_or_else(|| anyhow!("Integer arithmetic overflow"))?
            .checked_mul(page_size)
            .ok_or_else(|| anyhow!("Integer arithmetic overflow"))?,
    )
    .fetch_all(conn)
    .await?)
}

pub async fn find_by_id(conn: &mut SqliteConnection, id: uuid::Uuid) -> Result<Option<CardType>> {
    Ok(sqlx::query_as(
        "SELECT *
         FROM CARDTYPES
         WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(conn)
    .await?)
}

pub async fn delete_by_id(conn: &mut SqliteConnection, id: uuid::Uuid) -> Result<bool> {
    Ok(sqlx::query("DELETE FROM CARDTYPES WHERE id = ?")
        .bind(id)
        .execute(conn)
        .await?
        .rows_affected()
        > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::pool::SqlitePool;
    use crate::models::card_type::FieldType;
    use anyhow::Result;
    use sqlx::Sqlite;
    use sqlx::pool::PoolConnection;

    async fn create_conn() -> Result<PoolConnection<Sqlite>> {
        let pool = SqlitePool {
            inner_pool: SqlitePool::init_in_memory_pool().await?,
        };
        pool.initialize_database().await?;

        Ok(pool.inner_pool.acquire().await?)
    }

    #[tokio::test]
    async fn test_card_type() -> Result<()> {
        let mut conn = create_conn().await?;
        let fields = vec![
            Field {
                key: "英语".into(),
                label: None,
                description: None,
                field_type: FieldType::Text,
                required: true,
                writability: false,
            },
            Field {
                key: "句子".into(),
                label: None,
                description: Some("英语单词出现的上下文或短句".into()),
                field_type: FieldType::Text,
                required: true,
                writability: false,
            },
            Field {
                key: "读音".into(),
                label: None,
                description: None,
                field_type: FieldType::Media,
                required: false,
                writability: false,
            },
        ];
        let card_type = create_card_type(&mut conn, "单词记忆", &fields).await?;
        assert!(exist_by_name(&mut conn, "单词记忆").await?);
        for i in 0..30 {
            create_card_type(&mut conn, format!("单词记忆{i}").leak(), &fields).await?;
        }
        let query_list = page_query(&mut conn, 10, 1).await?;
        assert_eq!(query_list[0].name, "单词记忆29");

        assert_eq!(card_type.fields.len(), 3);
        Ok(())
    }
}
