use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use sqlx::{Sqlite, SqliteConnection};

use crate::models::folder::Folder;
fn now_as_u128() -> Result<u128> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())
}

fn now_as_i64() -> Result<i64> {
    Ok(now_as_u128()?.try_into()?)
}

/// 在 `FOLDERS` 表中创建一个文件夹记录并返回完整实体。
pub async fn create_folder(
    conn: &mut SqliteConnection,
    parent_folder: Option<uuid::Uuid>,
    name: &str,
) -> Result<Folder> {
    let now = now_as_i64()?;
    let uuid = uuid::Uuid::now_v7();

    let folder = sqlx::query_as::<_, Folder>(
        "INSERT INTO FOLDERS (id, name, parent_id, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?)
         RETURNING id, name, parent_id, created_at, updated_at, deleted_at",
    )
    .bind(uuid)
    .bind(name)
    .bind(parent_folder)
    .bind(now)
    .bind(now)
    .fetch_one(conn)
    .await?;

    Ok(folder)
}

/// 按 `id` 查询未软删除（`deleted_at IS NULL`）的文件夹；未找到或已软删除时返回错误。
pub async fn find_folder_by_id(conn: &mut SqliteConnection, id: uuid::Uuid) -> Result<Folder> {
    let folder = sqlx::query_as(
        "SELECT id, name, parent_id, created_at, updated_at, deleted_at
         FROM FOLDERS
         WHERE id = ? AND deleted_at IS NULL",
    )
    .bind(id)
    .fetch_one(conn)
    .await?;

    Ok(folder)
}

/// 按 `id` 查询文件夹（包含已软删除的记录）；未找到时返回错误。
pub async fn find_folder_by_id_with_deleted(
    conn: &mut SqliteConnection,
    id: uuid::Uuid,
) -> Result<Folder> {
    let folder = sqlx::query_as(
        "SELECT id, name, parent_id, created_at, updated_at, deleted_at
         FROM FOLDERS
         WHERE id = ?",
    )
    .bind(id)
    .fetch_one(conn)
    .await?;

    Ok(folder)
}

/// 查询所有未软删除（`deleted_at IS NULL`）的文件夹，按 `id` 升序排列。
pub async fn find_all_folders(conn: &mut SqliteConnection) -> Result<Vec<Folder>> {
    Ok(sqlx::query_as(
        "SELECT id, name, parent_id, created_at, updated_at, deleted_at
         FROM FOLDERS
         WHERE deleted_at IS NULL
         ORDER BY id ASC",
    )
    .fetch_all(conn)
    .await?)
}

/// 判断指定 `id` 的未软删除（`deleted_at IS NULL`）文件夹是否存在。
pub async fn exist_by_id(conn: &mut SqliteConnection, id: uuid::Uuid) -> Result<bool> {
    let folder = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM FOLDERS WHERE id = ? AND deleted_at IS NULL) ",
    )
    .bind(id)
    .fetch_one(conn)
    .await?;
    Ok(folder)
}

/// 按 id 删除文件夹（子文件夹会随外键 `ON DELETE CASCADE` 级联删除）；返回是否确实删除了记录。
pub async fn delete_folder_by_id(conn: &mut SqliteConnection, id: uuid::Uuid) -> Result<bool> {
    let result = sqlx::query("DELETE FROM FOLDERS WHERE id = ?")
        .bind(id)
        .execute(conn)
        .await?;

    Ok(result.rows_affected() > 0)
}

/// 按 `id` 部分更新文件夹信息并返回更新后的完整实体（不限制 `deleted_at` 状态）。
///
/// - `name`：`Some` 时更新名称，`None` 时保持不变。
/// - `parent_id`：`None` 时保持不变，`Some(None)` 时移至根目录（置为 `NULL`），`Some(Some(pid))` 时修改父文件夹。
/// - `delete`：`Some(true)` 时写入当前时间作为 `deleted_at`，`Some(false)` 时清空 `deleted_at`，`None` 时保持不变。
/// - 每次调用都会将 `updated_at` 更新为当前时间戳；目标 `id` 不存在时返回错误。
pub async fn update_folder_by_id(
    conn: &mut SqliteConnection,
    id: uuid::Uuid,
    name: Option<&str>,
    parent_id: Option<Option<uuid::Uuid>>,
    delete: Option<bool>,
) -> Result<Folder> {
    let now = now_as_i64()?;
    let mut qb = sqlx::QueryBuilder::<Sqlite>::new("UPDATE FOLDERS SET ");

    let mut sep = qb.separated(", ");

    if let Some(name) = name {
        sep.push("name = ").push_bind_unseparated(name);
    };

    if let Some(parent) = parent_id {
        sep.push("parent_id = ").push_bind_unseparated(parent);
    };

    if let Some(delete) = delete {
        let deleted_at = if delete { Some(now) } else { None };
        sep.push("deleted_at = ").push_bind_unseparated(deleted_at);
    };

    sep.push("updated_at = ").push_bind_unseparated(now);
    qb.push(" WHERE id =  ").push_bind(id);
    qb.push(" RETURNING id, name, parent_id, created_at, updated_at, deleted_at");
    let folder = qb.build_query_as::<Folder>().fetch_one(conn).await?;
    Ok(folder)
}

/// 递归查询指定根节点下的所有未软删除（`deleted_at IS NULL`）文件夹子树，按 `depth` 升序、`name` 升序排列。
///
/// - `root_id` 为 `Some(id)` 时，以该文件夹为起点（含自身）向下递归；若节点不存在或已软删除则返回空列表。
/// - `root_id` 为 `None` 时，从所有未软删除的根文件夹（`parent_id IS NULL`）开始向下递归。
/// - 递归深度上限为 128 层（`depth < 128`），作为防死循环保护。
pub async fn find_folder_subtree_by_id(
    conn: &mut SqliteConnection,
    root_id: Option<uuid::Uuid>,
) -> Result<Vec<Folder>> {
    let mut qb = sqlx::QueryBuilder::<Sqlite>::new(
        "WITH RECURSIVE folder_tree AS (
                SELECT
                    id, name, parent_id, created_at, updated_at, deleted_at,
                    0 AS depth
                FROM FOLDERS
                WHERE deleted_at IS NULL ",
    );

    match root_id {
        Some(root) => qb.push("AND id = ").push_bind(root),
        None => qb.push("AND parent_id IS NULL"),
    };
    qb.push(
        "
                UNION ALL
                SELECT
                    f.id, f.name, f.parent_id, f.created_at, f.updated_at, f.deleted_at,
                    ft.depth + 1 AS depth
                FROM FOLDERS f
                INNER JOIN folder_tree ft ON f.parent_id = ft.id
                WHERE f.deleted_at IS NULL
                  AND ft.depth < 128
            )
            SELECT id, name, parent_id, created_at, updated_at, deleted_at
            FROM folder_tree
            ORDER BY depth ASC, name ASC",
    );
    Ok(qb.build_query_as().fetch_all(conn).await?)
}

/// 按 `ids` 批量硬删除文件夹（子文件夹会随外键 `ON DELETE CASCADE` 级联删除）。
///
/// `ids` 为空时直接返回 `0`；否则返回本次 `DELETE` 语句直接影响的行数（不含级联删除的子节点）。
pub async fn delete_folders_by_ids(conn: &mut SqliteConnection, ids: &[uuid::Uuid]) -> Result<u64> {
    if ids.is_empty() {
        return Ok(0);
    }

    let mut qb = sqlx::QueryBuilder::<Sqlite>::new("DELETE FROM FOLDERS WHERE id IN (");
    let mut seq = qb.separated(", ");
    for id in ids {
        seq.push_bind(id);
    }
    qb.push(")");

    let result = qb.build().execute(conn).await?;
    Ok(result.rows_affected())
}

/// 按 `ids` 批量设置软删除状态（同时更新 `updated_at`）。
///
/// - `delete` 为 `true` 时将 `deleted_at` 设为当前时间戳，`false` 时清空为 `NULL`。
/// - 不额外过滤原 `deleted_at` 状态；`ids` 为空时直接返回 `0`，否则返回匹配的受影响行数。
pub async fn set_delete_by_ids(
    conn: &mut SqliteConnection,
    ids: &[uuid::Uuid],
    delete: bool,
) -> Result<u64> {
    if ids.is_empty() {
        return Ok(0);
    }

    let now = now_as_i64()?;
    let mut qb = sqlx::QueryBuilder::<Sqlite>::new("UPDATE FOLDERS SET ");
    let mut sep = qb.separated(", ");

    if delete {
        sep.push("deleted_at = ").push_bind_unseparated(now);
    } else {
        sep.push("deleted_at = NULL");
    }
    sep.push("updated_at = ").push_bind_unseparated(now);

    qb.push(" WHERE id IN (");
    let mut seq = qb.separated(", ");
    for id in ids {
        seq.push_bind(id);
    }
    qb.push(")");

    let result = qb.build().execute(conn).await?;
    Ok(result.rows_affected())
}

pub async fn find_children_by_id(
    conn: &mut SqliteConnection,
    id: Option<uuid::Uuid>,
) -> Result<Vec<Folder>> {
    if let Some(id) = id {
        return Ok(sqlx::query_as(
            "SELECT * FROM FOLDERS
            WHERE parent_id = ? AND deleted_at IS NULL
            ",
        )
        .bind(id)
        .fetch_all(conn)
        .await?);
    } else {
        return Ok(sqlx::query_as(
            "SELECT * FROM FOLDERS
            WHERE parent_id IS NULL AND deleted_at  
            ",
        )
        .fetch_all(conn)
        .await?);
    }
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
        let f3 = create_folder(&mut conn, Some(f1.id), "日语").await?;
        let f4 = create_folder(&mut conn, Some(f1.id), "德语").await?;

        assert_eq!(f1.name, "语言");
        assert_eq!(f1.parent_id, None);
        assert_eq!(f1.deleted_at, None);

        assert!(exist_by_id(&mut conn, f2.id).await?);
        let f1 = update_folder_by_id(&mut conn, f1.id, Some("语言2"), None, None).await?;
        let f1 = update_folder_by_id(&mut conn, f1.id, None, None, None).await?;
        assert_eq!(f1.name, "语言2");

        let f1_sub = find_folder_subtree_by_id(&mut conn, Some(f1.id)).await?;
        let root_sub = find_folder_subtree_by_id(&mut conn, None).await?;

        assert_eq!(f1_sub.len(), 4);
        assert_eq!(root_sub.len(), 4);
        let f1_children = find_children_by_id(&mut conn, Some(f1.id)).await?;
        assert_eq!(f1_children.len(), 3);

        let deleted_vec = vec![f2.id, f3.id, f4.id];
        let deleted_lines = set_delete_by_ids(&mut conn, &deleted_vec, true).await?;

        assert_eq!(deleted_lines, 3);
        assert!(
            find_folder_by_id_with_deleted(&mut conn, f2.id)
                .await
                .unwrap()
                .deleted_at
                .is_some()
        );
        assert!(
            find_folder_by_id_with_deleted(&mut conn, f3.id)
                .await
                .unwrap()
                .deleted_at
                .is_some()
        );
        assert!(
            find_folder_by_id_with_deleted(&mut conn, f4.id)
                .await
                .unwrap()
                .deleted_at
                .is_some()
        );
        let restored_lines = set_delete_by_ids(&mut conn, &deleted_vec, false).await?;
        assert_eq!(restored_lines, 3);
        assert!(
            find_folder_by_id(&mut conn, f2.id)
                .await
                .unwrap()
                .deleted_at
                .is_none()
        );
        assert!(
            find_folder_by_id(&mut conn, f3.id)
                .await
                .unwrap()
                .deleted_at
                .is_none()
        );
        assert!(
            find_folder_by_id(&mut conn, f4.id)
                .await
                .unwrap()
                .deleted_at
                .is_none()
        );

        let deleted_lines = delete_folders_by_ids(&mut conn, &deleted_vec).await?;
        assert!(find_folder_by_id(&mut conn, f2.id).await.is_err());
        assert!(find_folder_by_id(&mut conn, f3.id).await.is_err());
        assert!(find_folder_by_id(&mut conn, f4.id).await.is_err());

        let f1_sub = find_folder_subtree_by_id(&mut conn, Some(f1.id)).await?;
        assert_eq!(deleted_lines, 3);
        assert_eq!(f1_sub.len(), 1);
        assert_eq!(f1_sub[0].id, f1.id);

        Ok(())
    }
}
