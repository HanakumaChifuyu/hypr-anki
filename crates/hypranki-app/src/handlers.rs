use anyhow::Result;
use axum::http::{StatusCode, header};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tower_http::cors::CorsLayer;

use hypranki_storage::db::pool::SqlitePool;
use sqlx::{Sqlite, pool::PoolConnection};

use self::app_error::AppError;

use utoipa::OpenApi;
use utoipa_scalar::{Scalar, Servable};

pub mod app_error;
pub mod card_handler;
pub mod deck_handler;
pub mod note_type_handler;

pub fn openapi() -> utoipa::openapi::OpenApi {
    let mut doc = deck_handler::ApiDoc::openapi();
    doc.merge(card_handler::ApiDoc::openapi());
    doc.merge(note_type_handler::ApiDoc::openapi());
    doc.info.description = Some("牌组、卡片和笔记类型管理接口".into());
    doc
}

#[derive(Clone)]
pub struct RequestState {
    pool: SqlitePool,
}

impl RequestState {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }

    async fn acquire(&self) -> Result<PoolConnection<Sqlite>, AppError> {
        Ok(self
            .pool
            .inner()
            .acquire()
            .await
            .map_err(anyhow::Error::from)?)
    }
}

pub struct AppHandler;

impl AppHandler {
    fn router(state: RequestState) -> Router {
        let router = Router::new()
            .nest("/deck", deck_handler::DeckHandler::router())
            .nest("/card", card_handler::CardHandler::router())
            .nest("/note-type", note_type_handler::NoteTypeHandler::router())
            .with_state(state)
            .route(
                "/api-docs/openapi.json",
                get(|| async {
                    (
                        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
                        Json(openapi()),
                    )
                }),
            )
            .merge(Scalar::with_url("/scalar", openapi()));

        #[cfg(debug_assertions)]
        let router = router.layer(CorsLayer::permissive());

        router
    }

    /// 启动所有handler
    pub async fn launcher(listenadd: impl AsRef<str>, state: RequestState) -> Result<()> {
        let listener = TcpListener::bind(listenadd.as_ref()).await?;
        let routers = AppHandler::router(state);
        axum::serve(listener, routers).await?;

        Ok(())
    }
}
