use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use sqlx::SqliteConnection;

use crate::models::folder::Folder;

/// 在 `FOLDERS` 表中创建一个文件夹记录并返回完整实体。
pub async fn create_folder(
    conn: &mut SqliteConnection,
    parent_folder: Option<i64>,
    name: &str,
) -> Result<Folder> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;

    let folder = sqlx::query_as::<_, Folder>(
        "INSERT INTO FOLDERS (name, parent_id, created_at, updated_at)
         VALUES (?, ?, ?, ?)
         RETURNING id, name, parent_id, created_at, updated_at",
    )
    .bind(name)
    .bind(parent_folder)
    .bind(now)
    .bind(now)
    .fetch_one(conn)
    .await?;

    Ok(folder)
}

/// 按名称查询所有匹配的文件夹（不同父目录下可能存在同名文件夹）。
pub async fn find_folder_by_name(conn: &mut SqliteConnection, name: &str) -> Result<Vec<Folder>> {
    let folders = sqlx::query_as(
        "SELECT id, name, parent_id, created_at, updated_at
         FROM FOLDERS
         WHERE name = ?
         ORDER BY id ASC",
    )
    .bind(name)
    .fetch_all(conn)
    .await?;

    Ok(folders)
}

/// 按id查询匹配的文件夹
pub async fn find_folder_by_id(conn: &mut SqliteConnection, id: i64) -> Result<Folder> {
    let folder = sqlx::query_as(
        "SELECT id, name, parent_id, created_at, updated_at
         FROM FOLDERS
         WHERE id = ?
         ORDER BY id ASC",
    )
    .bind(id)
    .fetch_one(conn)
    .await?;

    Ok(folder)
}

/// 按 id 删除文件夹（子文件夹会随外键 `ON DELETE CASCADE` 级联删除）；返回是否确实删除了记录。
pub async fn delete_folder_by_id(conn: &mut SqliteConnection, id: i64) -> Result<bool> {
    let result = sqlx::query("DELETE FROM FOLDERS WHERE id = ?")
        .bind(id)
        .execute(conn)
        .await?;

    Ok(result.rows_affected() > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::pool::SqlitePool;

    async fn setup_pool() -> Result<SqlitePool> {
        let pool = SqlitePool {
            inner_pool: SqlitePool::init_in_memory_pool().await?,
        };
        pool.initialize_database().await?;
        Ok(pool)
    }

    #[tokio::test]
    async fn test_folder() -> Result<()> {
        let pool = setup_pool().await?;
        let mut conn = pool.inner_pool.acquire().await?;

        let f1 = create_folder(&mut conn, None, "语言").await?;
        let f2 = create_folder(&mut conn, Some(f1.id), "英语").await?;

        assert!(delete_folder_by_id(&mut conn, f1.id).await?);
        assert!(find_folder_by_id(&mut conn, f2.id).await.is_err());

        Ok(())
    }
}
