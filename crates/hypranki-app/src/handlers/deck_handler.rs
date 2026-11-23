use axum::extract::{
    OriginalUri, Path, State,
    rejection::{JsonRejection, PathRejection},
};
use axum::http::StatusCode;
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use hypranki_service::services::deck::{DeckNotFound, DeckService, DeckValidationError};
use hypranki_storage::models::deck::{CreateDeck, Deck, UpdateDeck};
use serde::Deserialize;
use tracing::{info, warn};

use super::RequestState;
use super::app_error::AppError;

#[derive(Deserialize, utoipa::ToSchema)]
struct RenameDeck {
    name: String,
}

#[derive(Deserialize, utoipa::ToSchema)]
struct MoveDeck {
    // 显式 null 表示移动到根目录；不传字段视为参数错误。
    #[serde(deserialize_with = "Option::<i64>::deserialize")]
    #[schema(required = true, nullable = true)]
    parent_id: Option<i64>,
}

#[derive(utoipa::ToSchema)]
struct ErrorResponse {
    /// 请求失败时为 false。
    success: bool,
    message: String,
}

#[derive(utoipa::OpenApi)]
#[openapi(
    info(title = "HyprAnki API", description = "牌组管理接口"),
    paths(list_deck, get_deck, create_deck,
        update_deck, rename_deck, move_deck,
        delete_subtree),
    tags((name = "牌组", description = "牌组与文件夹的查询和管理"))
)]
pub struct ApiDoc;

pub struct DeckHandler;

impl DeckHandler {
    pub fn router() -> Router<RequestState> {
        Router::new()
            .route("/list", get(list_deck))
            .route("/", post(create_deck))
            .route(
                "/{id}",
                get(get_deck).patch(update_deck).delete(delete_subtree),
            )
            .route("/{id}/rename", patch(rename_deck))
            .route("/{id}/move", patch(move_deck))
    }

    // 数据库错误优先处理，避免泄露内部信息；目标不存在有独立的类型。
    fn service_error(error: anyhow::Error) -> AppError {
        if error.downcast_ref::<sqlx::Error>().is_some() {
            AppError::InternalError(error)
        } else if error.downcast_ref::<DeckNotFound>().is_some() {
            warn!(status = 404, error = %error, "牌组不存在");
            AppError::NotFound("牌组不存在或已被删除".into())
        } else if let Some(validation) = error.downcast_ref::<DeckValidationError>() {
            warn!(status = 400, error = %error, "牌组操作校验失败");
            AppError::BadRequest(validation.user_message().into())
        } else {
            AppError::InternalError(error)
        }
    }

    fn id(path: Result<Path<i64>, PathRejection>) -> Result<i64, AppError> {
        let Path(id) = path.map_err(|error| {
            warn!(error = %error, "牌组路径参数无效");
            AppError::BadRequest("无法识别要操作的牌组".into())
        })?;
        if id <= 0 {
            return Err(AppError::BadRequest("请选择有效的牌组".into()));
        }
        Ok(id)
    }

    fn body<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, AppError> {
        body.map(|Json(value)| value).map_err(|error| {
            warn!(error = %error, "牌组请求数据格式错误");
            AppError::BadRequest("请求数据格式不正确，请检查必填项和字段类型".into())
        })
    }
}

#[utoipa::path(get, path = "/deck/list", tag = "牌组", summary = "查询牌组列表（先序排列）",
    responses((status = 200, description = "成功", body = [Deck]),
        (status = 500, description = "内部服务错误", body = ErrorResponse))) ]
#[tracing::instrument(name = "查询牌组列表", skip_all, fields(method = "GET", path = %uri.path()))]
async fn list_deck(
    OriginalUri(uri): OriginalUri,
    State(state): State<RequestState>,
) -> Result<Json<Vec<Deck>>, AppError> {
    info!("开始查询牌组列表");
    // 无用户输入的查询失败意味着数据库或已有树数据异常。
    let mut conn = state.acquire().await?;
    let decks = DeckService::list(&mut conn)
        .await
        .map_err(AppError::InternalError)?;
    info!(status = 200, count = decks.len(), "查询牌组列表成功");
    Ok(Json(decks))
}

#[utoipa::path(get, path = "/deck/{id}", tag = "牌组", summary = "获取单个牌组",
    params(("id" = i64, Path, description = "牌组 ID（正整数）", minimum = 1)),
    responses((status = 200, description = "成功", body = Deck),
        (status = 400, description = "参数或业务校验失败", body = ErrorResponse),
        (status = 404, description = "目标牌组不存在", body = ErrorResponse),
        (status = 500, description = "内部服务错误", body = ErrorResponse))) ]
#[tracing::instrument(name = "查询单个牌组", skip_all, fields(method = "GET", path = %uri.path()))]
async fn get_deck(
    OriginalUri(uri): OriginalUri,
    State(state): State<RequestState>,
    path: Result<Path<i64>, PathRejection>,
) -> Result<Json<Deck>, AppError> {
    let id = DeckHandler::id(path)?;
    let mut conn = state.acquire().await?;
    let deck = DeckService::get(&mut conn, id)
        .await
        .map_err(DeckHandler::service_error)?;
    info!(status = 200, id, "查询牌组成功");
    Ok(Json(deck))
}

#[utoipa::path(post, path = "/deck", tag = "牌组", summary = "创建牌组",
    request_body = CreateDeck,
    responses((status = 201, description = "成功", body = Deck),
        (status = 400, description = "参数或业务校验失败", body = ErrorResponse),
        (status = 500, description = "内部服务错误", body = ErrorResponse))) ]
#[tracing::instrument(name = "创建牌组", skip_all, fields(method = "POST", path = %uri.path()))]
async fn create_deck(
    OriginalUri(uri): OriginalUri,
    State(state): State<RequestState>,
    body: Result<Json<CreateDeck>, JsonRejection>,
) -> Result<(StatusCode, Json<Deck>), AppError> {
    let input = DeckHandler::body(body)?;
    let mut conn = state.acquire().await?;
    let deck = DeckService::create(&mut conn, &input)
        .await
        .map_err(DeckHandler::service_error)?;
    info!(status = 201, id = deck.id, "创建牌组成功");
    Ok((StatusCode::CREATED, Json(deck)))
}

#[utoipa::path(patch, path = "/deck/{id}", tag = "牌组", summary = "部分更新牌组；省略 parent_id 保持不变，null 移到根目录",
    params(("id" = i64, Path, description = "牌组 ID（正整数）", minimum = 1)),
    request_body = UpdateDeck,
    responses((status = 200, description = "成功", body = Deck),
        (status = 400, description = "参数或业务校验失败", body = ErrorResponse),
        (status = 404, description = "目标牌组不存在", body = ErrorResponse),
        (status = 500, description = "内部服务错误", body = ErrorResponse))) ]
#[tracing::instrument(name = "更新牌组", skip_all, fields(method = "PATCH", path = %uri.path()))]
async fn update_deck(
    OriginalUri(uri): OriginalUri,
    State(state): State<RequestState>,
    path: Result<Path<i64>, PathRejection>,
    body: Result<Json<UpdateDeck>, JsonRejection>,
) -> Result<Json<Deck>, AppError> {
    let id = DeckHandler::id(path)?;
    let input = DeckHandler::body(body)?;
    let mut conn = state.acquire().await?;
    let deck = DeckService::update(&mut conn, id, &input)
        .await
        .map_err(DeckHandler::service_error)?;
    info!(status = 200, id, "更新牌组成功");
    Ok(Json(deck))
}

#[utoipa::path(patch, path = "/deck/{id}/rename", tag = "牌组", summary = "重命名牌组",
    params(("id" = i64, Path, description = "牌组 ID（正整数）", minimum = 1)),
    request_body = RenameDeck,
    responses((status = 200, description = "成功", body = Deck),
        (status = 400, description = "参数或业务校验失败", body = ErrorResponse),
        (status = 404, description = "目标牌组不存在", body = ErrorResponse),
        (status = 500, description = "内部服务错误", body = ErrorResponse))) ]
#[tracing::instrument(name = "重命名牌组", skip_all, fields(method = "PATCH", path = %uri.path()))]
async fn rename_deck(
    OriginalUri(uri): OriginalUri,
    State(state): State<RequestState>,
    path: Result<Path<i64>, PathRejection>,
    body: Result<Json<RenameDeck>, JsonRejection>,
) -> Result<Json<Deck>, AppError> {
    let id = DeckHandler::id(path)?;
    let input = DeckHandler::body(body)?;
    let mut conn = state.acquire().await?;
    let deck = DeckService::rename(&mut conn, id, input.name)
        .await
        .map_err(DeckHandler::service_error)?;
    info!(status = 200, id, "重命名牌组成功");
    Ok(Json(deck))
}

#[utoipa::path(patch, path = "/deck/{id}/move", tag = "牌组", summary = "移动牌组及子树；parent_id 必传，null 表示根目录",
    params(("id" = i64, Path, description = "牌组 ID（正整数）", minimum = 1)),
    request_body = MoveDeck,
    responses((status = 200, description = "成功", body = Deck),
        (status = 400, description = "参数或业务校验失败", body = ErrorResponse),
        (status = 404, description = "目标牌组不存在", body = ErrorResponse),
        (status = 500, description = "内部服务错误", body = ErrorResponse))) ]
#[tracing::instrument(name = "移动牌组子树", skip_all, fields(method = "PATCH", path = %uri.path()))]
async fn move_deck(
    OriginalUri(uri): OriginalUri,
    State(state): State<RequestState>,
    path: Result<Path<i64>, PathRejection>,
    body: Result<Json<MoveDeck>, JsonRejection>,
) -> Result<Json<Deck>, AppError> {
    let id = DeckHandler::id(path)?;
    let input = DeckHandler::body(body)?;
    let parent_id = input.parent_id;
    let mut conn = state.acquire().await?;
    let deck = DeckService::move_to(&mut conn, id, parent_id)
        .await
        .map_err(DeckHandler::service_error)?;
    info!(status = 200, id, ?parent_id, "移动牌组成功");
    Ok(Json(deck))
}

#[utoipa::path(delete, path = "/deck/{id}", tag = "牌组", summary = "删除牌组及全部后代，返回删除的 ID",
    params(("id" = i64, Path, description = "牌组 ID（正整数）", minimum = 1)),
    responses((status = 200, description = "成功", body = [i64]),
        (status = 400, description = "参数或业务校验失败", body = ErrorResponse),
        (status = 404, description = "目标牌组不存在", body = ErrorResponse),
        (status = 500, description = "内部服务错误", body = ErrorResponse))) ]
#[tracing::instrument(name = "删除牌组子树", skip_all, fields(method = "DELETE", path = %uri.path()))]
async fn delete_subtree(
    OriginalUri(uri): OriginalUri,
    State(state): State<RequestState>,
    path: Result<Path<i64>, PathRejection>,
) -> Result<Json<Vec<i64>>, AppError> {
    let id = DeckHandler::id(path)?;
    let mut conn = state.acquire().await?;
    let deleted = DeckService::delete_subtree(&mut conn, id)
        .await
        .map_err(DeckHandler::service_error)?;
    info!(status = 200, id, count = deleted.len(), "删除牌组子树成功");
    Ok(Json(deleted))
}
