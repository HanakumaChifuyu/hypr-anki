use anyhow::Result;
use sqlx::{Pool, Sqlite};

use crate::db::pool::SqlitePool;
pub use crate::models::note::{CreateNote, Note};

#[derive(Debug, Clone)]
pub struct NoteRepository {
    pool: SqlitePool,
}

impl NoteRepository {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &Pool<Sqlite> {
        self.pool.inner()
    }

    pub async fn create(&self, input: &CreateNote) -> Result<Note> {
        Ok(sqlx::query_as::<_, Note>(
            "INSERT INTO NOTES (note_type, content) VALUES (?, ?) RETURNING id, note_type, content",
        )
        .bind(input.note_type)
        .bind(sqlx::types::Json(&input.content))
        .fetch_one(self.pool())
        .await?)
    }

    pub async fn find_by_id(&self, id: i64) -> Result<Option<Note>> {
        Ok(
            sqlx::query_as::<_, Note>("SELECT id, note_type, content FROM NOTES WHERE id = ?")
                .bind(id)
                .fetch_optional(self.pool())
                .await?,
        )
    }

    /// 按 ID 升序返回所有记录。
    pub async fn find_all(&self) -> Result<Vec<Note>> {
        Ok(
            sqlx::query_as::<_, Note>("SELECT id, note_type, content FROM NOTES ORDER BY id ASC")
                .fetch_all(self.pool())
                .await?,
        )
    }

    /// 全量更新；记录不存在时返回 false。
    pub async fn update(&self, input: &Note) -> Result<bool> {
        let result = sqlx::query("UPDATE NOTES SET note_type = ?, content = ? WHERE id = ?")
            .bind(input.note_type)
            .bind(sqlx::types::Json(&input.content))
            .bind(input.id)
            .execute(self.pool())
            .await?;
        Ok(result.rows_affected() > 0)
    }

    /// 删除记录；记录不存在时返回 false。
    pub async fn delete_by_id(&self, id: i64) -> Result<bool> {
        let result = sqlx::query("DELETE FROM NOTES WHERE id = ?")
            .bind(id)
            .execute(self.pool())
            .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn find_by_note_type(&self, note_type: i64) -> Result<Vec<Note>> {
        Ok(sqlx::query_as::<_, Note>(
            "SELECT id, note_type, content FROM NOTES WHERE note_type = ? ORDER BY id ASC",
        )
        .bind(note_type)
        .fetch_all(self.pool())
        .await?)
    }

    pub async fn exists_by_note_type_on(
        conn: &mut sqlx::SqliteConnection,
        note_type: i64,
    ) -> Result<bool> {
        Ok(
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM NOTES WHERE note_type = ?)")
                .bind(note_type)
                .fetch_one(&mut *conn)
                .await?,
        )
    }

    pub async fn create_on(conn: &mut sqlx::SqliteConnection, input: &CreateNote) -> Result<Note> {
        Ok(sqlx::query_as::<_, Note>(
            "INSERT INTO NOTES (note_type, content) VALUES (?, ?) RETURNING id, note_type, content",
        )
        .bind(input.note_type)
        .bind(sqlx::types::Json(&input.content))
        .fetch_one(&mut *conn)
        .await?)
    }

    pub async fn find_by_id_on(conn: &mut sqlx::SqliteConnection, id: i64) -> Result<Option<Note>> {
        Ok(
            sqlx::query_as::<_, Note>("SELECT id, note_type, content FROM NOTES WHERE id = ?")
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?,
        )
    }

    pub async fn update_on(conn: &mut sqlx::SqliteConnection, input: &Note) -> Result<bool> {
        let result = sqlx::query("UPDATE NOTES SET note_type = ?, content = ? WHERE id = ?")
            .bind(input.note_type)
            .bind(sqlx::types::Json(&input.content))
            .bind(input.id)
            .execute(&mut *conn)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn delete_by_id_on(conn: &mut sqlx::SqliteConnection, id: i64) -> Result<bool> {
        let result = sqlx::query("DELETE FROM NOTES WHERE id = ?")
            .bind(id)
            .execute(&mut *conn)
            .await?;
        Ok(result.rows_affected() > 0)
    }
}
