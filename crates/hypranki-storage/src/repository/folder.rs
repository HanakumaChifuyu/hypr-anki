use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use serde::{Deserialize, Serialize};
use sqlx::{Sqlite, SqliteConnection};

use crate::models::folder::Folder;

/// 文件夹变更的同步载荷，用于记录本地写操作并在远端同步时重放。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FolderSyncPayload {
    /// 新增文件夹操作。
    Insert {
        id: uuid::Uuid,
        name: String,
        parent_folder: Option<uuid::Uuid>,
        created_at: i64,
        updated_at: i64,
    },
    /// 按单个 `id` 删除文件夹操作。
    Delete { id: uuid::Uuid },
    /// 按 `ids` 批量删除文件夹操作。
    DeleteByIds { ids: Vec<uuid::Uuid> },
    /// 按 `id` 部分更新文件夹操作。
    Update {
        id: uuid::Uuid,
        name: Option<String>,
        parent_id: Option<Option<uuid::Uuid>>,
        update_at: i64,
    },
}

impl FolderSyncPayload {
    /// 将该同步载荷应用到本地数据库（待实现）。
    pub async fn apply(&self, conn: &mut SqliteConnection) -> Result<u64> {
        Ok(match self {
            FolderSyncPayload::Insert {
                id,
                name,
                parent_folder,
                created_at,
                updated_at,
            } => {
                upsert_folder_row(conn, *id, name, *parent_folder, *created_at, *updated_at).await?
            }
            FolderSyncPayload::Delete { id } => delete_by_id(conn, *id).await?.0,
            FolderSyncPayload::DeleteByIds { ids } => delete_by_ids(conn, ids).await?.0,
            FolderSyncPayload::Update {
                id,
                name,
                parent_id,
                update_at,
            } => update_folder_raw(conn, *id, name.as_deref(), *parent_id, *update_at).await?,
        })
    }
}

fn now() -> Result<i64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_millis()
        .try_into()?)
}

async fn upsert_folder_row(
    conn: &mut SqliteConnection,
    id: uuid::Uuid,
    name: &str,
    parent_folder: Option<uuid::Uuid>,
    create_at: i64,
    updated_at: i64,
) -> Result<u64> {
    let result = sqlx::query(
        "INSERT INTO FOLDERS (id, name, parent_id, created_at, updated_at)
VALUES (?, ?, ?, ?, ?)
ON CONFLICT(id) DO UPDATE SET
name = excluded.name,
parent_id = excluded.parent_id,
updated_at = excluded.updated_at
WHERE FOLDERS.updated_at <= excluded.updated_at",
    )
    .bind(id)
    .bind(name)
    .bind(parent_folder)
    .bind(create_at)
    .bind(updated_at)
    .execute(conn)
    .await?;
    Ok(result.rows_affected())
}

async fn update_folder_raw(
    conn: &mut SqliteConnection,
    id: uuid::Uuid,
    name: Option<&str>,
    parent_id: Option<Option<uuid::Uuid>>,
    updated_at: i64,
) -> Result<u64> {
    let mut qb = sqlx::QueryBuilder::<Sqlite>::new("UPDATE FOLDERS SET ");

    let mut sep = qb.separated(", ");

    if let Some(name) = name {
        sep.push("name = ").push_bind_unseparated(name);
    };

    if let Some(parent) = parent_id {
        sep.push("parent_id = ").push_bind_unseparated(parent);
    };

    sep.push("updated_at = ").push_bind_unseparated(updated_at);
    qb.push(" WHERE id = ").push_bind(id);
    qb.push(" AND updated_at <= ").push_bind(updated_at);
    let folder = qb.build().execute(conn).await?;
    Ok(folder.rows_affected())
}

/// 在 `FOLDERS` 表中创建一个文件夹记录，并返回 `(Folder, FolderPayload)`。
///
/// - `parent_folder`：`None` 表示创建在根目录，`Some(pid)` 表示挂载在指定父文件夹下。
/// - 返回的 [`FolderPayload::Insert`] 可供上层收集用于增量同步。
pub async fn create_folder(
    conn: &mut SqliteConnection,
    parent_folder: Option<uuid::Uuid>,
    name: &str,
) -> Result<(Folder, FolderSyncPayload)> {
    let now = now()?;
    let uuid = uuid::Uuid::now_v7();

    let folder = sqlx::query_as::<_, Folder>(
        "INSERT INTO FOLDERS (id, name, parent_id, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?)
         RETURNING id, name, parent_id, created_at, updated_at",
    )
    .bind(uuid)
    .bind(name)
    .bind(parent_folder)
    .bind(now)
    .bind(now)
    .fetch_one(conn)
    .await?;

    Ok((
        folder,
        FolderSyncPayload::Insert {
            id: uuid,
            name: name.into(),
            created_at: now,
            updated_at: now,
            parent_folder: parent_folder,
        },
    ))
}

/// 按 `id` 查询文件夹；未找到时返回错误。
pub async fn find_by_id(conn: &mut SqliteConnection, id: uuid::Uuid) -> Result<Folder> {
    let folder = sqlx::query_as(
        "SELECT id, name, parent_id, created_at, updated_at
         FROM FOLDERS
         WHERE id = ? ",
    )
    .bind(id)
    .fetch_one(conn)
    .await?;

    Ok(folder)
}

/// 查询所有文件夹，按 `id` 升序排列。
pub async fn find_all(conn: &mut SqliteConnection) -> Result<Vec<Folder>> {
    Ok(sqlx::query_as(
        "SELECT id, name, parent_id, created_at, updated_at
         FROM FOLDERS
         ORDER BY id ASC",
    )
    .fetch_all(conn)
    .await?)
}

/// 判断指定 `id` 的文件夹是否存在。
pub async fn exist_by_id(conn: &mut SqliteConnection, id: uuid::Uuid) -> Result<bool> {
    let folder = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM FOLDERS WHERE id = ? ) ")
        .bind(id)
        .fetch_one(conn)
        .await?;
    Ok(folder)
}

/// 按 `id` 硬删除单个文件夹，并返回 `(deleted, FolderPayload)`。
///
/// - `deleted` 表示是否确实删除了记录（影响行数大于 0）。
/// - 返回的 [`FolderPayload::Delete`] 可供上层收集用于增量同步。
pub async fn delete_by_id(
    conn: &mut SqliteConnection,
    id: uuid::Uuid,
) -> Result<(u64, FolderSyncPayload)> {
    let result = sqlx::query("DELETE FROM FOLDERS WHERE id = ?")
        .bind(id)
        .execute(conn)
        .await?;

    Ok((result.rows_affected(), FolderSyncPayload::Delete { id: id }))
}

/// 按 `id` 部分更新文件夹信息并返回更新后的完整实体。
///
/// - `name`：`Some` 时更新名称，`None` 时保持不变。
/// - `parent_id`：`None` 时保持不变，`Some(None)` 时移至根目录（置为 `NULL`），`Some(Some(pid))` 时修改父文件夹。
/// - 每次调用都会将 `updated_at` 更新为当前时间戳；目标 `id` 不存在时返回错误。
pub async fn update_folder_by_id(
    conn: &mut SqliteConnection,
    id: uuid::Uuid,
    name: Option<&str>,
    parent_id: Option<Option<uuid::Uuid>>,
) -> Result<(Folder, FolderSyncPayload)> {
    let now = now()?;
    let mut qb = sqlx::QueryBuilder::<Sqlite>::new("UPDATE FOLDERS SET ");

    let mut sep = qb.separated(", ");

    if let Some(name) = name {
        sep.push("name = ").push_bind_unseparated(name);
    };

    if let Some(parent) = parent_id {
        sep.push("parent_id = ").push_bind_unseparated(parent);
    };

    sep.push("updated_at = ").push_bind_unseparated(now);
    qb.push(" WHERE id =  ").push_bind(id);
    qb.push(" RETURNING id, name, parent_id, created_at, updated_at");
    let folder = qb.build_query_as::<Folder>().fetch_one(conn).await?;
    Ok((
        folder,
        FolderSyncPayload::Update {
            id,
            name: name.map(str::to_owned),
            parent_id,
            update_at: now,
        },
    ))
}

/// 递归查询指定根节点下的所有文件夹子树，按 `depth` 升序、`name` 升序排列。
///
/// - `root_id` 为 `Some(id)` 时，以该文件夹为起点（含自身）向下递归；若节点不存在则返回空列表。
/// - `root_id` 为 `None` 时，从所有根文件夹（`parent_id IS NULL`）开始向下递归。
/// - 递归深度上限为 128 层（`depth < 128`），作为防死循环保护。
pub async fn find_subtree_by_id(
    conn: &mut SqliteConnection,
    root_id: Option<uuid::Uuid>,
) -> Result<Vec<Folder>> {
    let mut qb = sqlx::QueryBuilder::<Sqlite>::new(
        "WITH RECURSIVE folder_tree AS (
                SELECT
                    id, name, parent_id, created_at, updated_at, 
                    0 AS depth
                FROM FOLDERS",
    );

    match root_id {
        Some(root) => qb.push(" WHERE id = ").push_bind(root),
        None => qb.push(" WHERE parent_id IS NULL"),
    };
    qb.push(
        "
                UNION ALL
                SELECT
                    f.id, f.name, f.parent_id, f.created_at, f.updated_at, 
                    ft.depth + 1 AS depth
                FROM FOLDERS f
                INNER JOIN folder_tree ft ON f.parent_id = ft.id
                  AND ft.depth < 128
            )
            SELECT id, name, parent_id, created_at, updated_at
            FROM folder_tree
            ORDER BY depth ASC, name ASC",
    );
    Ok(qb.build_query_as().fetch_all(conn).await?)
}

/// 按 `ids` 批量硬删除文件夹，并返回 `(rows_affected, FolderPayload)`。
///
/// - `ids` 为空时直接返回 `(0, FolderPayload::DeleteByIds { ids: vec![] })`。
/// - 否则返回本次 `DELETE` 语句直接影响的行数及对应的 [`FolderPayload::DeleteByIds`]。
pub async fn delete_by_ids(
    conn: &mut SqliteConnection,
    ids: &[uuid::Uuid],
) -> Result<(u64, FolderSyncPayload)> {
    if ids.is_empty() {
        return Ok((0, FolderSyncPayload::DeleteByIds { ids: Vec::new() }));
    }

    let mut qb = sqlx::QueryBuilder::<Sqlite>::new("DELETE FROM FOLDERS WHERE id IN (");
    let mut seq = qb.separated(", ");
    for id in ids {
        seq.push_bind(id);
    }
    qb.push(")");

    let result = qb.build().execute(conn).await?;
    Ok((
        result.rows_affected(),
        FolderSyncPayload::DeleteByIds { ids: ids.to_vec() },
    ))
}

/// 查询指定父文件夹下的直接子文件夹列表。
///
/// - `id` 为 `Some(pid)` 时返回 `parent_id = pid` 的子文件夹。
/// - `id` 为 `None` 时返回所有根文件夹（`parent_id IS NULL`）。
pub async fn find_children_by_id(
    conn: &mut SqliteConnection,
    id: Option<uuid::Uuid>,
) -> Result<Vec<Folder>> {
    if let Some(id) = id {
        return Ok(sqlx::query_as(
            "SELECT * FROM FOLDERS
            WHERE parent_id = ?
            ",
        )
        .bind(id)
        .fetch_all(conn)
        .await?);
    } else {
        return Ok(sqlx::query_as(
            "SELECT * FROM FOLDERS
            WHERE parent_id IS NULL",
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

        let (f1, _) = create_folder(&mut conn, None, "语言").await?;
        let (f2, _) = create_folder(&mut conn, Some(f1.id), "英语").await?;
        let (f3, _) = create_folder(&mut conn, Some(f1.id), "日语").await?;
        let (f4, _) = create_folder(&mut conn, Some(f1.id), "德语").await?;

        assert_eq!(f1.name, "语言");
        assert_eq!(f1.parent_id, None);

        assert!(exist_by_id(&mut conn, f2.id).await?);
        let (f1, _) = update_folder_by_id(&mut conn, f1.id, Some("语言2"), None).await?;
        let (f1, _) = update_folder_by_id(&mut conn, f1.id, None, None).await?;
        assert_eq!(f1.name, "语言2");

        let f1_sub = find_subtree_by_id(&mut conn, Some(f1.id)).await?;
        let root_sub = find_subtree_by_id(&mut conn, None).await?;

        assert_eq!(f1_sub.len(), 4);
        assert_eq!(root_sub.len(), 4);
        let f1_children = find_children_by_id(&mut conn, Some(f1.id)).await?;
        assert_eq!(f1_children.len(), 3);

        let deleted_vec = vec![f2.id, f3.id, f4.id];

        let (deleted_lines, _) = delete_by_ids(&mut conn, &deleted_vec).await?;
        assert!(find_by_id(&mut conn, f2.id).await.is_err());
        assert!(find_by_id(&mut conn, f3.id).await.is_err());
        assert!(find_by_id(&mut conn, f4.id).await.is_err());

        let f1_sub = find_subtree_by_id(&mut conn, Some(f1.id)).await?;
        assert_eq!(deleted_lines, 3);
        assert_eq!(f1_sub.len(), 1);
        assert_eq!(f1_sub[0].id, f1.id);

        Ok(())
    }

    #[tokio::test]
    async fn test_folder_sync() -> Result<()> {
        let pool = setup_pool().await?;
        let mut conn = pool.inner_pool.acquire().await?;

        let (f1, f1_sync) = create_folder(&mut conn, None, "语言").await?;
        delete_by_id(&mut conn, f1.id).await?;

        f1_sync.apply(&mut conn).await?;
        let f1_2 = find_by_id(&mut conn, f1.id).await?;
        assert_eq!(f1_2.created_at, f1.created_at);
        assert_eq!(f1_2.name, f1.name);
        assert_eq!(f1_2.id, f1.id);

        let (_, f1_update) = update_folder_by_id(&mut conn, f1.id, Some("英语"), None).await?;
        match &f1_update {
            FolderSyncPayload::Update { name, .. } => assert_eq!(name.as_deref().unwrap(), "英语"),
            _ => panic!(),
        };
        assert_eq!(f1_update.apply(&mut conn).await?, 1);

        Ok(())
    }
}
