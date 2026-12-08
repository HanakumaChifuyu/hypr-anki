use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;

use crate::repository::folder::FolderPayload;

#[derive(Debug, Clone, FromRow)]
pub struct SyncData {
    pub id: uuid::Uuid,

    #[sqlx(json)]
    pub payload: SyncPayload,
    pub create_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum SyncPayload {
    Folder(FolderPayload),
}
