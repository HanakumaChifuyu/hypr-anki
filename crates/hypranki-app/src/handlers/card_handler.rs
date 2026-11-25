use super::RequestState;
use super::app_error::AppError;
use axum::{
    Json, Router,
    extract::{
        OriginalUri, Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::StatusCode,
    routing::{get, patch, post},
};
use hypranki_storage::models::card::{Card, CardScheduleState, LearningFrom};
use serde::Deserialize;
use serde_json::Value;
use tracing::{info, warn};

pub struct CardCreateItem {
    note_type: i64,
}

/// 创建卡牌
async fn create_card(
    OriginalUri(uri): OriginalUri,
    State(state): State<RequestState>,
    Json(payload): Json<CardCreateItem>,
) {
}

pub struct CardHandler;
impl CardHandler {
    pub fn router() -> Router<RequestState> {
        Router::new().route("/", post(create_card))
    }
}
