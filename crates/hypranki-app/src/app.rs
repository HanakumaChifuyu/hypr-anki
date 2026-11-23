use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::handlers::{AppHandler, RequestState};
use crate::infra::InfraState;

#[derive(Debug)]
pub struct AppState {
    infra_state: InfraState,
}

impl AppState {
    pub async fn new(
        custom_project: Option<&Path>,
        custom_config_file: Option<&Path>,
    ) -> Result<Self> {
        let infra_state = InfraState::new(custom_project, custom_config_file).await?;
        infra_state
            .sqlite_pool()
            .initialize_database()
            .await
            .context("初始化数据库失败")
            .inspect_err(
                |error| tracing::error!(error = %format!("{error:#}"), "应用初始化失败"),
            )?;
        Ok(Self { infra_state })
    }

    /// 组装请求依赖并运行服务器，退出后释放基础设施资源。
    pub async fn run(self, listen_addr: impl AsRef<str>) -> Result<()> {
        let state = RequestState::new(self.infra_state.sqlite_pool().clone());
        let result = AppHandler::launcher(listen_addr, state).await;
        if let Err(error) = &result {
            tracing::error!(error = %format!("{error:#}"), "应用服务器运行失败");
        }
        // 日志守卫必须存活到服务器退出，包括启动失败的情况。
        drop(self);
        result
    }
}
