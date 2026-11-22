use anyhow::Result;
use hypranki_storage::db::pool::SqlitePool;
use std::path::{Path, PathBuf};

use crate::app::FromRef;

use self::app_config::AppOptions;
use self::app_logger::AppLogger;
use self::app_path::AppPath;
pub mod app_config;
pub mod app_logger;
pub mod app_path;

#[derive(Debug)]
pub struct InfraState {
    app_path: AppPath,
    sqlite_pool: SqlitePool,
    app_logger: AppLogger,
    app_options: AppOptions,
}

impl FromRef<InfraState> for AppPath {
    fn from_ref(input: &InfraState) -> Self {
        input.app_path.clone()
    }
}

impl FromRef<InfraState> for SqlitePool {
    fn from_ref(input: &InfraState) -> Self {
        input.sqlite_pool.clone()
    }
}

impl InfraState {
    pub async fn new(
        custom_project: Option<&Path>,
        custom_config_file: Option<&Path>,
    ) -> Result<Self> {
        let app_path = AppPath::new(custom_project)?;
        let sqlite_pool = SqlitePool::new(app_path.db_path()).await?;
        let app_logger = AppLogger::new(app_path.cache_dir().join("log"), "hypr_anki.log", None);
        let app_options = AppOptions::load(custom_config_file, &app_path);

        Ok(Self {
            app_path,
            sqlite_pool,
            app_logger,
            app_options,
        })
    }

    pub fn app_path(&self) -> &AppPath {
        &self.app_path
    }

    pub fn sqlite_pool(&self) -> &SqlitePool {
        &self.sqlite_pool
    }
    pub fn app_logger(&self) -> &AppLogger {
        &self.app_logger
    }
}
