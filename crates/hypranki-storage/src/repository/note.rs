use anyhow::Result;
use sqlx::SqliteConnection;

pub use crate::models::note::{CreateNote, Note};

pub struct NoteRepository;

impl NoteRepository {
    /// 按 ID 升序返回所有记录。
    pub async fn find_all(conn: &mut SqliteConnection) -> Result<Vec<Note>> {
        Ok(
            sqlx::query_as::<_, Note>("SELECT id, note_type, content FROM NOTES ORDER BY id ASC")
                .fetch_all(conn)
                .await?,
        )
    }

    pub async fn find_by_note_type(
        conn: &mut SqliteConnection,
        note_type: i64,
    ) -> Result<Vec<Note>> {
        Ok(sqlx::query_as::<_, Note>(
            "SELECT id, note_type, content FROM NOTES WHERE note_type = ? ORDER BY id ASC",
        )
        .bind(note_type)
        .fetch_all(conn)
        .await?)
    }

    pub async fn exists_by_note_type(conn: &mut SqliteConnection, note_type: i64) -> Result<bool> {
        Ok(
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM NOTES WHERE note_type = ?)")
                .bind(note_type)
                .fetch_one(&mut *conn)
                .await?,
        )
    }

    pub async fn create(conn: &mut SqliteConnection, input: &CreateNote) -> Result<Note> {
        Ok(sqlx::query_as::<_, Note>(
            "INSERT INTO NOTES (note_type, content) VALUES (?, ?) RETURNING id, note_type, content",
        )
        .bind(input.note_type)
        .bind(sqlx::types::Json(&input.content))
        .fetch_one(&mut *conn)
        .await?)
    }

    pub async fn find_by_id(conn: &mut SqliteConnection, id: i64) -> Result<Option<Note>> {
        Ok(
            sqlx::query_as::<_, Note>("SELECT id, note_type, content FROM NOTES WHERE id = ?")
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?,
        )
    }

    pub async fn update(conn: &mut SqliteConnection, input: &Note) -> Result<bool> {
        let result = sqlx::query("UPDATE NOTES SET note_type = ?, content = ? WHERE id = ?")
            .bind(input.note_type)
            .bind(sqlx::types::Json(&input.content))
            .bind(input.id)
            .execute(&mut *conn)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn delete_by_id(conn: &mut SqliteConnection, id: i64) -> Result<bool> {
        let result = sqlx::query("DELETE FROM NOTES WHERE id = ?")
            .bind(id)
            .execute(&mut *conn)
            .await?;
        Ok(result.rows_affected() > 0)
    }
}
