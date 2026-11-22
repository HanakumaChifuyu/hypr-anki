use anyhow::Result;
use axum::http::{StatusCode, header};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tower_http::cors::CorsLayer;

use crate::service::ServiceState;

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
    doc.info.description = Some("牌组、卡片、笔记类型管理与 FSRS 复习接口".into());
    doc
}

pub struct AppHandler;

impl AppHandler {
    fn router(services: ServiceState) -> Router {
        let router = Router::new()
            .nest("/deck", deck_handler::DeckHandler::router())
            .nest("/card", card_handler::CardHandler::router())
            .nest("/note-type", note_type_handler::NoteTypeHandler::router())
            .with_state(services)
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
    pub async fn launcher(listenadd: impl AsRef<str>, services: ServiceState) -> Result<()> {
        let listener = TcpListener::bind(listenadd.as_ref()).await?;
        let routers = AppHandler::router(services);
        axum::serve(listener, routers).await?;

        Ok(())
    }
}
