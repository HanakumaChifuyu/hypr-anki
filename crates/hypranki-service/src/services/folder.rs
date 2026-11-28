use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use hypranki_storage::models::folder::Folder;
use hypranki_storage::repository::folder;
use sqlx::{Connection, SqliteConnection};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum FolderError {
    #[error("字段: {name} 不存在")]
    FieldNotExist { name: String },

    #[error("{name} 未找到")]
    NotFound { name: String },
}

async fn create_folder(
    conn: &mut SqliteConnection,
    parent_folder: Option<uuid::Uuid>,
    name: &str,
) -> Result<Folder> {
    let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;

    if let Some(parent_id) = parent_folder {
        let parent_exist = folder::exist_by_id(&mut tx, parent_id).await?;
        if parent_exist {
            let folder = folder::create_folder(&mut tx, parent_folder, name).await?;
            tx.commit().await?;
            return Ok(folder);
        }

        return Err(FolderError::NotFound {
            name: format!("parent_folder: {parent_id}"),
        }
        .into());
    }
    let folder = folder::create_folder(&mut tx, parent_folder, name).await?;
    tx.commit().await?;
    Ok(folder)
}
