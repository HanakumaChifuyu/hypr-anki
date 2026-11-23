use anyhow::Result;
use sqlx::SqliteConnection;

pub use crate::models::note::{CreateNoteType, NoteType};

pub struct NoteTypeRepository;

impl NoteTypeRepository {
    pub async fn create(conn: &mut SqliteConnection, input: &CreateNoteType) -> Result<NoteType> {
        Ok(sqlx::query_as::<_, NoteType>(
            "INSERT INTO NOTETYPES (name, fields) VALUES (?, ?) RETURNING id, name, fields",
        )
        .bind(&input.name)
        .bind(sqlx::types::Json(&input.fields))
        .fetch_one(conn)
        .await?)
    }

    /// 按 ID 升序返回所有记录。
    pub async fn find_all(conn: &mut SqliteConnection) -> Result<Vec<NoteType>> {
        Ok(
            sqlx::query_as::<_, NoteType>("SELECT id, name, fields FROM NOTETYPES ORDER BY id ASC")
                .fetch_all(conn)
                .await?,
        )
    }

    pub async fn update(conn: &mut SqliteConnection, input: &NoteType) -> Result<bool> {
        let result = sqlx::query("UPDATE NOTETYPES SET name = ?, fields = ? WHERE id = ?")
            .bind(&input.name)
            .bind(sqlx::types::Json(&input.fields))
            .bind(input.id)
            .execute(&mut *conn)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn delete_by_id(conn: &mut SqliteConnection, id: i64) -> Result<bool> {
        let result = sqlx::query("DELETE FROM NOTETYPES WHERE id = ?")
            .bind(id)
            .execute(&mut *conn)
            .await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn find_by_id(conn: &mut SqliteConnection, id: i64) -> Result<Option<NoteType>> {
        Ok(
            sqlx::query_as::<_, NoteType>("SELECT id, name, fields FROM NOTETYPES WHERE id = ?")
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?,
        )
    }
}
