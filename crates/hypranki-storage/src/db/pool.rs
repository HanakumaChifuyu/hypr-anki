use std::path::Path;
use std::time::Duration;

use anyhow::Result;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Pool, Sqlite, SqliteConnection};

static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

#[derive(Debug, Clone)]
pub struct SqlitePool {
    pub inner_pool: Pool<Sqlite>,
}

impl SqlitePool {
    pub async fn init_pool(filename: impl AsRef<Path>) -> Result<Pool<Sqlite>> {
        let sqlite_option = SqliteConnectOptions::new()
            .filename(filename)
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(sqlx::sqlite::SqliteSynchronous::Normal)
            .busy_timeout(Duration::from_secs(5));

        Ok(SqlitePoolOptions::new()
            .max_connections(5)
            .min_connections(1)
            .acquire_timeout(Duration::from_secs(3))
            .idle_timeout(Duration::from_secs(10 * 60))
            .max_lifetime(Duration::from_secs(30 * 60))
            .connect_with(sqlite_option)
            .await?)
    }

    pub async fn init_in_memory_pool() -> Result<Pool<Sqlite>> {
        let sqlite_option = SqliteConnectOptions::new()
            .in_memory(true)
            .shared_cache(true)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));

        Ok(SqlitePoolOptions::new()
            .max_connections(1) // 或保持 min_connections(1)，确保连接不断开
            .min_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(sqlite_option)
            .await?)
    }

    pub async fn new(filename: impl AsRef<Path>) -> Result<Self> {
        let inner_pool = Self::init_pool(filename).await?;
        Ok(Self { inner_pool })
    }

    /// 使用内嵌迁移初始化数据库结构，并在后续启动时应用新增迁移。
    pub async fn initialize_database(&self) -> Result<()> {
        MIGRATOR.run(&self.inner_pool).await?;
        Ok(())
    }

    pub async fn migrate(&self, migr_dir: impl AsRef<Path>) -> Result<()> {
        let migrator = sqlx::migrate::Migrator::new(migr_dir.as_ref()).await?;
        migrator.run(&self.inner_pool).await?;
        Ok(())
    }

    pub async fn table_exist(conn: &mut SqliteConnection, table_name: &str) -> Result<bool> {
        Ok(sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?)",
        )
        .bind(table_name)
        .fetch_one(conn)
        .await?)
    }
}

#[cfg(test)]
pub mod test {
    use super::{Result, SqlitePool};

    #[tokio::test]
    pub async fn test_db_pool_building() -> Result<()> {
        let mem_pool = SqlitePool {
            inner_pool: SqlitePool::init_in_memory_pool().await?,
        };

        mem_pool.initialize_database().await?;
        let mut conn = mem_pool.inner_pool.acquire().await?;
        assert!(SqlitePool::table_exist(&mut conn, "DECKS").await?);
        Ok(())
    }
}
