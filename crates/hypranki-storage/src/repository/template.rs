use crate::models::template::Template;
use anyhow::Result;
use sqlx::SqliteConnection;

pub struct TemplateRepository;

impl TemplateRepository {
    pub async fn find_by_id(conn: &mut SqliteConnection, id: i64) -> Result<Option<Template>> {
        Ok(
            sqlx::query_as("SELECT id, name FROM TEMPLATES WHERE id = ?")
                .bind(id)
                .fetch_optional(conn)
                .await?,
        )
    }
}
