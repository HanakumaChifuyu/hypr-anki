use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use sqlx::{Pool, Sqlite, SqliteConnection};

use crate::db::pool::SqlitePool;
pub use crate::models::deck::{CreateDeck, Deck, UpdateDeck};

fn current_timestamp() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[derive(Debug, Clone)]
pub struct DeckRepository {
    pool: SqlitePool,
}

impl DeckRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool: pool }
    }

    /// 获取底层数据库连接池
    pub fn pool(&self) -> &Pool<Sqlite> {
        self.pool.inner()
    }

    // ==================== 增 (Create) ====================

    /// 创建一个新牌组
    pub async fn create(&self, input: &CreateDeck) -> Result<Deck> {
        Self::create_on(&mut *self.pool().acquire().await?, input).await
    }

    /// 在调用方的连接或事务中执行，便于 service 原子地校验和写入。
    pub async fn create_on(conn: &mut SqliteConnection, input: &CreateDeck) -> Result<Deck> {
        let now = current_timestamp();
        let deck = sqlx::query_as::<_, Deck>(
            r#"
            INSERT INTO DECKS (name, folder, parent_id, config_id, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?)
            RETURNING id, name, folder, parent_id, config_id, created_at, updated_at
            "#,
        )
        .bind(&input.name)
        .bind(input.folder)
        .bind(input.parent_id)
        .bind(input.config_id)
        .bind(now)
        .bind(now)
        .fetch_one(conn)
        .await?;

        Ok(deck)
    }

    /// 快捷创建普通根牌组
    pub async fn create_simple(
        &self,
        name: impl Into<String>,
        parent_id: Option<i64>,
        config_id: i64,
    ) -> Result<Deck> {
        let input = CreateDeck {
            name: name.into(),
            folder: false,
            parent_id,
            config_id,
        };
        self.create(&input).await
    }

    // ==================== 查 (Read) ====================

    /// 根据 ID 查询单个牌组
    pub async fn find_by_id(&self, id: i64) -> Result<Option<Deck>> {
        let deck = sqlx::query_as::<_, Deck>(
            r#"
            SELECT id, name, folder, parent_id, config_id, created_at, updated_at
            FROM DECKS
            WHERE id = ?
            "#,
        )
        .bind(id)
        .fetch_optional(self.pool())
        .await?;

        Ok(deck)
    }

    /// 查询所有牌组（默认按 id 升序）
    pub async fn find_all(&self) -> Result<Vec<Deck>> {
        Self::find_all_on(&mut *self.pool().acquire().await?).await
    }

    /// 在调用方的连接或事务中执行，便于 service 原子地校验和写入。
    pub async fn find_all_on(conn: &mut SqliteConnection) -> Result<Vec<Deck>> {
        let decks = sqlx::query_as::<_, Deck>(
            r#"
            SELECT id, name, folder, parent_id, config_id, created_at, updated_at
            FROM DECKS
            ORDER BY id ASC
            "#,
        )
        .fetch_all(conn)
        .await?;

        Ok(decks)
    }

    /// 根据父牌组 ID 查询直接子牌组；若 parent_id 为 None 则查询所有顶层根牌组
    pub async fn find_by_parent_id(&self, parent_id: Option<i64>) -> Result<Vec<Deck>> {
        let decks = match parent_id {
            Some(pid) => {
                sqlx::query_as::<_, Deck>(
                    r#"
                    SELECT id, name, folder, parent_id, config_id, created_at, updated_at
                    FROM DECKS
                    WHERE parent_id = ?
                    ORDER BY id ASC
                    "#,
                )
                .bind(pid)
                .fetch_all(self.pool())
                .await?
            }
            None => {
                sqlx::query_as::<_, Deck>(
                    r#"
                    SELECT id, name, folder, parent_id, config_id, created_at, updated_at
                    FROM DECKS
                    WHERE parent_id IS NULL
                    ORDER BY id ASC
                    "#,
                )
                .fetch_all(self.pool())
                .await?
            }
        };

        Ok(decks)
    }

    /// 查询所有根牌组 (parent_id IS NULL)
    pub async fn find_root_decks(&self) -> Result<Vec<Deck>> {
        self.find_by_parent_id(None).await
    }

    /// 根据牌组名称查询（精确匹配）
    pub async fn find_by_name(&self, name: &str) -> Result<Option<Deck>> {
        let deck = sqlx::query_as::<_, Deck>(
            r#"
            SELECT id, name, folder, parent_id, config_id, created_at, updated_at
            FROM DECKS
            WHERE name = ?
            LIMIT 1
            "#,
        )
        .bind(name)
        .fetch_optional(self.pool())
        .await?;

        Ok(deck)
    }

    /// 检查指定 ID 的牌组是否存在
    pub async fn exists_by_id(&self, id: i64) -> Result<bool> {
        let row: Option<(i64,)> = sqlx::query_as(
            r#"
            SELECT 1 FROM DECKS WHERE id = ? LIMIT 1
            "#,
        )
        .bind(id)
        .fetch_optional(self.pool())
        .await?;

        Ok(row.is_some())
    }

    /// 获取牌组总数
    pub async fn count(&self) -> Result<i64> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM DECKS")
            .fetch_one(self.pool())
            .await?;
        Ok(row.0)
    }

    // ==================== 改 (Update) ====================

    /// 全量更新牌组信息
    pub async fn update(&self, deck: &Deck) -> Result<bool> {
        Ok(Self::update_on(&mut *self.pool().acquire().await?, deck)
            .await?
            .is_some())
    }

    /// 在调用方事务中更新，并返回数据库中的最终记录。
    pub async fn update_on(conn: &mut SqliteConnection, deck: &Deck) -> Result<Option<Deck>> {
        let now = current_timestamp();
        let result = sqlx::query_as::<_, Deck>(
            r#"
            UPDATE DECKS
            SET name = ?, folder = ?, parent_id = ?, config_id = ?, updated_at = ?
            WHERE id = ?
            RETURNING id, name, folder, parent_id, config_id, created_at, updated_at
            "#,
        )
        .bind(&deck.name)
        .bind(deck.folder)
        .bind(deck.parent_id)
        .bind(deck.config_id)
        .bind(now)
        .bind(deck.id)
        .fetch_optional(conn)
        .await?;

        Ok(result)
    }

    /// 修改牌组名称
    pub async fn update_name(&self, id: i64, name: &str) -> Result<bool> {
        let now = current_timestamp();
        let result = sqlx::query(
            r#"
            UPDATE DECKS
            SET name = ?, updated_at = ?
            WHERE id = ?
            "#,
        )
        .bind(name)
        .bind(now)
        .bind(id)
        .execute(self.pool())
        .await?;

        Ok(result.rows_affected() > 0)
    }

    /// 修改文件夹标记
    pub async fn update_folder(&self, id: i64, folder: bool) -> Result<bool> {
        let now = current_timestamp();
        let result = sqlx::query(
            r#"
            UPDATE DECKS
            SET folder = ?, updated_at = ?
            WHERE id = ?
            "#,
        )
        .bind(folder)
        .bind(now)
        .bind(id)
        .execute(self.pool())
        .await?;

        Ok(result.rows_affected() > 0)
    }

    /// 移动牌组（更换父牌组）
    pub async fn update_parent(&self, id: i64, parent_id: Option<i64>) -> Result<bool> {
        let now = current_timestamp();
        let result = sqlx::query(
            r#"
            UPDATE DECKS
            SET parent_id = ?, updated_at = ?
            WHERE id = ?
            "#,
        )
        .bind(parent_id)
        .bind(now)
        .bind(id)
        .execute(self.pool())
        .await?;

        Ok(result.rows_affected() > 0)
    }

    /// 更换配置组
    pub async fn update_config(&self, id: i64, config_id: i64) -> Result<bool> {
        let now = current_timestamp();
        let result = sqlx::query(
            r#"
            UPDATE DECKS
            SET config_id = ?, updated_at = ?
            WHERE id = ?
            "#,
        )
        .bind(config_id)
        .bind(now)
        .bind(id)
        .execute(self.pool())
        .await?;

        Ok(result.rows_affected() > 0)
    }

    /// 按需动态更新（支持部分字段更新）
    pub async fn update_partial(&self, id: i64, update: &UpdateDeck) -> Result<Option<Deck>> {
        let current = match self.find_by_id(id).await? {
            Some(d) => d,
            None => return Ok(None),
        };

        let new_name = update.name.clone().unwrap_or(current.name);
        let new_folder = update.folder.unwrap_or(current.folder);
        let new_parent_id = match update.parent_id {
            Some(pid) => pid,
            None => current.parent_id,
        };
        let new_config_id = update.config_id.unwrap_or(current.config_id);
        let now = current_timestamp();

        let updated = sqlx::query_as::<_, Deck>(
            r#"
            UPDATE DECKS
            SET name = ?, folder = ?, parent_id = ?, config_id = ?, updated_at = ?
            WHERE id = ?
            RETURNING id, name, folder, parent_id, config_id, created_at, updated_at
            "#,
        )
        .bind(&new_name)
        .bind(new_folder)
        .bind(new_parent_id)
        .bind(new_config_id)
        .bind(now)
        .bind(id)
        .fetch_optional(self.pool())
        .await?;

        Ok(updated)
    }

    // ==================== 删 (Delete) ====================

    /// 根据 ID 删除单个牌组
    pub async fn delete_by_id(&self, id: i64) -> Result<bool> {
        let result = sqlx::query(
            r#"
            DELETE FROM DECKS
            WHERE id = ?
            "#,
        )
        .bind(id)
        .execute(self.pool())
        .await?;

        Ok(result.rows_affected() > 0)
    }

    /// 批量删除牌组
    pub async fn delete_by_ids(&self, ids: &[i64]) -> Result<u64> {
        Self::delete_by_ids_on(&mut *self.pool().acquire().await?, ids).await
    }

    /// 在调用方的连接或事务中执行，便于 service 原子地校验和写入。
    pub async fn delete_by_ids_on(conn: &mut SqliteConnection, ids: &[i64]) -> Result<u64> {
        if ids.is_empty() {
            return Ok(0);
        }

        let mut builder = sqlx::QueryBuilder::new("DELETE FROM DECKS WHERE id IN (");
        let mut separated = builder.separated(", ");
        for id in ids {
            separated.push_bind(id);
        }
        separated.push_unseparated(")");

        let result = builder.build().execute(conn).await?;
        Ok(result.rows_affected())
    }

    pub async fn find_by_id_on(conn: &mut sqlx::SqliteConnection, id: i64) -> Result<Option<Deck>> {
        let deck = sqlx::query_as::<_, Deck>(
            r#"
            SELECT id, name, folder, parent_id, config_id, created_at, updated_at
            FROM DECKS
            WHERE id = ?
            "#,
        )
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;

        Ok(deck)
    }
}
