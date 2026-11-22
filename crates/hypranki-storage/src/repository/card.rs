use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use sqlx::{Pool, Sqlite};

use crate::db::pool::SqlitePool;
pub use crate::models::card::{Card, CreateCard, StoredMemoryState};

fn current_timestamp() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[derive(Debug, Clone)]
pub struct CardRepository {
    pool: SqlitePool,
}

impl CardRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &Pool<Sqlite> {
        self.pool.inner()
    }

    /// 同一快照读取当前页与筛选后的总数，避免并发写入造成二者不一致。
    pub async fn find_page(
        &self,
        deck_id: Option<i64>,
        limit: u32,
        offset: i64,
    ) -> Result<(Vec<Card>, i64)> {
        anyhow::ensure!((1..=200).contains(&limit), "每页数量必须在 1 到 200 之间");
        anyhow::ensure!(offset >= 0, "分页偏移量不能为负数");
        let mut tx = self.pool().begin().await?;
        let (items, total) = if let Some(deck_id) = deck_id {
            let total = sqlx::query_scalar("SELECT COUNT(*) FROM CARDS WHERE deck_id = ?")
                .bind(deck_id)
                .fetch_one(&mut *tx)
                .await?;
            let items = sqlx::query_as(
                "SELECT * FROM CARDS WHERE deck_id = ? ORDER BY id ASC LIMIT ? OFFSET ?",
            )
            .bind(deck_id)
            .bind(limit)
            .bind(offset)
            .fetch_all(&mut *tx)
            .await?;
            (items, total)
        } else {
            let total = sqlx::query_scalar("SELECT COUNT(*) FROM CARDS")
                .fetch_one(&mut *tx)
                .await?;
            let items = sqlx::query_as("SELECT * FROM CARDS ORDER BY id ASC LIMIT ? OFFSET ?")
                .bind(limit)
                .bind(offset)
                .fetch_all(&mut *tx)
                .await?;
            (items, total)
        };
        tx.commit().await?;
        Ok((items, total))
    }

    /// 新卡没有记忆状态；关联记录必须存在，且 Note 不能被其他卡片占用。
    pub async fn create(&self, input: &CreateCard) -> Result<Card> {
        let now = current_timestamp();
        Ok(sqlx::query_as::<_, Card>(
            "INSERT INTO CARDS (note_id, template_id, deck_id, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?) RETURNING *",
        )
        .bind(input.note_id)
        .bind(input.template_id)
        .bind(input.deck_id)
        .bind(now)
        .bind(now)
        .fetch_one(self.pool())
        .await?)
    }

    pub async fn find_by_id(&self, id: i64) -> Result<Option<Card>> {
        Ok(
            sqlx::query_as::<_, Card>("SELECT * FROM CARDS WHERE id = ?")
                .bind(id)
                .fetch_optional(self.pool())
                .await?,
        )
    }

    pub async fn find_by_note_id(&self, note_id: i64) -> Result<Option<Card>> {
        Ok(
            sqlx::query_as::<_, Card>("SELECT * FROM CARDS WHERE note_id = ?")
                .bind(note_id)
                .fetch_optional(self.pool())
                .await?,
        )
    }

    /// 列表查询均按 ID 升序排列。
    pub async fn find_all(&self) -> Result<Vec<Card>> {
        Ok(
            sqlx::query_as::<_, Card>("SELECT * FROM CARDS ORDER BY id ASC")
                .fetch_all(self.pool())
                .await?,
        )
    }

    pub async fn find_by_deck_id(&self, deck_id: i64) -> Result<Vec<Card>> {
        Ok(
            sqlx::query_as::<_, Card>("SELECT * FROM CARDS WHERE deck_id = ? ORDER BY id ASC")
                .bind(deck_id)
                .fetch_all(self.pool())
                .await?,
        )
    }

    pub async fn find_by_template_id(&self, template_id: i64) -> Result<Vec<Card>> {
        Ok(
            sqlx::query_as::<_, Card>("SELECT * FROM CARDS WHERE template_id = ? ORDER BY id ASC")
                .bind(template_id)
                .fetch_all(self.pool())
                .await?,
        )
    }

    pub async fn exists_by_id(&self, id: i64) -> Result<bool> {
        Ok(
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM CARDS WHERE id = ?)")
                .bind(id)
                .fetch_one(self.pool())
                .await?,
        )
    }

    pub async fn count(&self) -> Result<i64> {
        Ok(sqlx::query_scalar("SELECT COUNT(*) FROM CARDS")
            .fetch_one(self.pool())
            .await?)
    }

    /// 全量更新可变字段，保留 created_at，自动更新 updated_at。
    /// 记录不存在时返回 false；None 记忆状态存为 SQL NULL。
    pub async fn update(&self, input: &Card) -> Result<bool> {
        let result = sqlx::query(
            "UPDATE CARDS SET note_id = ?, template_id = ?, deck_id = ?, memory_state = ?, updated_at = ? WHERE id = ?",
        )
        .bind(input.note_id)
        .bind(input.template_id)
        .bind(input.deck_id)
        .bind(input.memory_state.map(sqlx::types::Json))
        .bind(current_timestamp())
        .bind(input.id)
        .execute(self.pool())
        .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn update_deck(&self, id: i64, deck_id: i64) -> Result<bool> {
        let result = sqlx::query("UPDATE CARDS SET deck_id = ?, updated_at = ? WHERE id = ?")
            .bind(deck_id)
            .bind(current_timestamp())
            .bind(id)
            .execute(self.pool())
            .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn update_template(&self, id: i64, template_id: i64) -> Result<bool> {
        let result = sqlx::query("UPDATE CARDS SET template_id = ?, updated_at = ? WHERE id = ?")
            .bind(template_id)
            .bind(current_timestamp())
            .bind(id)
            .execute(self.pool())
            .await?;
        Ok(result.rows_affected() > 0)
    }

    /// 更新记忆状态；None 表示清空，其他字段保持不变。
    pub async fn update_memory_state(
        &self,
        id: i64,
        state: Option<&StoredMemoryState>,
    ) -> Result<bool> {
        let result = sqlx::query("UPDATE CARDS SET memory_state = ?, updated_at = ? WHERE id = ?")
            .bind(state.map(sqlx::types::Json))
            .bind(current_timestamp())
            .bind(id)
            .execute(self.pool())
            .await?;
        Ok(result.rows_affected() > 0)
    }

    /// 只删除卡片，保留其内容和模板；关联资源生命周期由 service 管理。
    pub async fn delete_by_id(&self, id: i64) -> Result<bool> {
        let result = sqlx::query("DELETE FROM CARDS WHERE id = ?")
            .bind(id)
            .execute(self.pool())
            .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn create_on(conn: &mut sqlx::SqliteConnection, input: &CreateCard) -> Result<Card> {
        let now = current_timestamp();
        Ok(sqlx::query_as::<_, Card>(
            "INSERT INTO CARDS (note_id, template_id, deck_id, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?) RETURNING *",
        )
        .bind(input.note_id)
        .bind(input.template_id)
        .bind(input.deck_id)
        .bind(now)
        .bind(now)
        .fetch_one(&mut *conn)
        .await?)
    }

    pub async fn find_by_id_on(conn: &mut sqlx::SqliteConnection, id: i64) -> Result<Option<Card>> {
        Ok(
            sqlx::query_as::<_, Card>("SELECT * FROM CARDS WHERE id = ?")
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?,
        )
    }

    pub async fn update_on(conn: &mut sqlx::SqliteConnection, input: &Card) -> Result<bool> {
        let result = sqlx::query(
            "UPDATE CARDS SET note_id = ?, template_id = ?, deck_id = ?, memory_state = ?, updated_at = ? WHERE id = ?",
        )
        .bind(input.note_id)
        .bind(input.template_id)
        .bind(input.deck_id)
        .bind(input.memory_state.map(sqlx::types::Json))
        .bind(current_timestamp())
        .bind(input.id)
        .execute(&mut *conn)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn update_deck_on(
        conn: &mut sqlx::SqliteConnection,
        id: i64,
        deck_id: i64,
    ) -> Result<bool> {
        let result = sqlx::query("UPDATE CARDS SET deck_id = ?, updated_at = ? WHERE id = ?")
            .bind(deck_id)
            .bind(current_timestamp())
            .bind(id)
            .execute(&mut *conn)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn update_template_on(
        conn: &mut sqlx::SqliteConnection,
        id: i64,
        template_id: i64,
    ) -> Result<bool> {
        let result = sqlx::query("UPDATE CARDS SET template_id = ?, updated_at = ? WHERE id = ?")
            .bind(template_id)
            .bind(current_timestamp())
            .bind(id)
            .execute(&mut *conn)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn delete_by_id_on(conn: &mut sqlx::SqliteConnection, id: i64) -> Result<bool> {
        let result = sqlx::query("DELETE FROM CARDS WHERE id = ?")
            .bind(id)
            .execute(&mut *conn)
            .await?;
        Ok(result.rows_affected() > 0)
    }
}

/// 复习历史保留算法版本、权重和前后状态，供重算与训练使用。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, utoipa::ToSchema, sqlx::FromRow)]
pub struct CardReview {
    pub id: i64,
    pub card_id: i64,
    pub reviewed_at: i64,
    pub rating: i64,
    pub elapsed_seconds: i64,
    pub scheduled_seconds: i64,
    #[sqlx(json(nullable))]
    pub memory_before: Option<StoredMemoryState>,
    #[sqlx(json)]
    pub memory_after: StoredMemoryState,
    pub algorithm: String,
    #[sqlx(json)]
    pub parameters: Vec<f32>,
    pub desired_retention: f32,
}

impl CardRepository {
    /// 仅返回已经安排复习且到期的卡片，新卡不在此队列。
    pub async fn find_due(&self, timestamp: i64, limit: u32) -> Result<Vec<Card>> {
        Ok(sqlx::query_as(
            "SELECT * FROM CARDS WHERE due_at <= ? ORDER BY due_at ASC, id ASC LIMIT ?",
        )
        .bind(timestamp)
        .bind(limit)
        .fetch_all(self.pool())
        .await?)
    }

    pub async fn save_review_on(
        conn: &mut sqlx::SqliteConnection,
        review: &CardReview,
    ) -> Result<Card> {
        sqlx::query("INSERT INTO CARD_REVIEWS (card_id, reviewed_at, rating, elapsed_seconds, scheduled_seconds, memory_before, memory_after, algorithm, parameters, desired_retention) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(review.card_id).bind(review.reviewed_at).bind(review.rating)
            .bind(review.elapsed_seconds).bind(review.scheduled_seconds)
            .bind(review.memory_before.map(sqlx::types::Json))
            .bind(sqlx::types::Json(review.memory_after)).bind(&review.algorithm)
            .bind(sqlx::types::Json(&review.parameters)).bind(review.desired_retention)
            .execute(&mut *conn).await?;
        Ok(sqlx::query_as("UPDATE CARDS SET memory_state = ?, last_reviewed_at = ?, due_at = ?, updated_at = ? WHERE id = ? RETURNING *")
            .bind(sqlx::types::Json(review.memory_after)).bind(review.reviewed_at)
            .bind(review.reviewed_at.checked_add(review.scheduled_seconds).ok_or_else(|| anyhow::anyhow!("复习时间溢出"))?)
            .bind(review.reviewed_at).bind(review.card_id).fetch_one(conn).await?)
    }

    pub async fn reset_memory_on(conn: &mut sqlx::SqliteConnection, id: i64) -> Result<()> {
        sqlx::query("UPDATE CARDS SET memory_state = NULL, last_reviewed_at = NULL, due_at = NULL, updated_at = ? WHERE id = ?")
            .bind(current_timestamp()).bind(id).execute(conn).await?;
        Ok(())
    }

    pub async fn review_history(&self, id: i64) -> Result<Vec<CardReview>> {
        Ok(
            sqlx::query_as("SELECT * FROM CARD_REVIEWS WHERE card_id = ? ORDER BY id ASC")
                .bind(id)
                .fetch_all(self.pool())
                .await?,
        )
    }
}
