use std::collections::{HashMap, HashSet};
use std::process::id;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use hypranki_storage::models::folder::Folder;
use hypranki_storage::repository::folder;
use sqlx::encode::IsNull::No;
use sqlx::{Connection, SqliteConnection};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum FolderError {
    #[error("字段: {name} 不存在")]
    FieldNotExist { name: String },

    #[error("{name} 未找到")]
    NotFound { name: String },

    #[error("{name} 已存在")]
    NameHadExist { name: String },

    #[error("无法移动文件到子节点 \"{des}\" ")]
    MoveToSubNode { des: String },
}

pub async fn create_folder(
    conn: &mut SqliteConnection,
    parent_folder: Option<uuid::Uuid>,
    name: &str,
) -> Result<Folder> {
    let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;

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

pub async fn move_to(
    conn: &mut SqliteConnection,
    id: uuid::Uuid,
    destination: Option<uuid::Uuid>,
) -> Result<Folder> {
    let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;
    if let Some(des_id) = destination {
        let des_folder = folder::find_folder_by_id(&mut tx, des_id).await?;
        // 目标节点不能是原来节点的子folder
        let sub_folder = folder::find_folder_subtree_by_id(&mut tx, Some(id)).await?;
        if let Some(f) = sub_folder.iter().find(|f| f.id == des_id) {
            return Err(FolderError::MoveToSubNode {
                des: f.name.clone(),
            }
            .into());
        }
    };

    let folder = folder::update_folder_by_id(&mut tx, id, None, Some(destination), None).await?;
    Ok(folder)
}

fn has_duplicate_name<'a>(folders: &'a [Folder], name: &str) -> Option<&'a Folder> {
    if let Some(folder) = folders.iter().find(|folder| folder.name == name) {
        return Some(folder);
    };
    None
}

pub async fn rename_folder(
    conn: &mut SqliteConnection,
    id: uuid::Uuid,
    name: &str,
) -> Result<Folder> {
    let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;
    let folder = folder::find_folder_by_id(&mut tx, id).await?;
    let folder_children = folder::find_children_by_id(&mut tx, folder.parent_id).await?;
    if let Some(duplicate_name_folder) = has_duplicate_name(&folder_children, name) {
        return Err(FolderError::NameHadExist { name: name.into() }.into());
    };

    let folder = folder::update_folder_by_id(&mut tx, id, Some(name), None, None).await?;
    tx.commit().await?;
    Ok(folder)
}

pub async fn soft_delete_folder(conn: &mut SqliteConnection, id: uuid::Uuid) -> Result<u64> {
    let mut tx = conn.begin_with("BEGIN IMMEDIATE").await?;
    let target = folder::find_folder_by_id_with_deleted(&mut tx, id).await?;
    let folders = folder::find_folder_subtree_by_id(&mut tx, Some(id)).await?;

    todo!()
}

#[cfg(test)]
mod test {
    use super::*;
    use anyhow::Result;
    use hypranki_storage::db::pool::SqlitePool;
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
    async fn test_folder() -> Result<()> {
        let mut conn = create_conn().await?;
        let f1 = create_folder(&mut conn, None, "语言").await?;
        let f2 = create_folder(&mut conn, Some(f1.id), "汉语").await?;
        let f3 = create_folder(&mut conn, Some(f1.id), "英语").await?;

        let f2 = rename_folder(&mut conn, f2.id, "中文").await?;
        let rn = rename_folder(&mut conn, f2.id, "英语").await;
        assert!(rn.is_err());
        if let Err(e) = rn {
            let err = match e.downcast::<FolderError>().unwrap() {
                FolderError::NameHadExist { name } => {
                    assert_eq!(name, "英语");
                }
                _ => {
                    panic!();
                }
            };
        };

        move_to(&mut conn, f1.id, None).await?;
        if let Err(err) = move_to(&mut conn, f1.id, Some(f2.id)).await {
            let err = match err.downcast::<FolderError>().unwrap() {
                FolderError::MoveToSubNode { des } => {
                    assert_eq!(f2.name, des);
                }
                _ => {
                    panic!();
                }
            };
        };

        Ok(())
    }
}
