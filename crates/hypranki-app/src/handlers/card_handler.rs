use super::app_error::AppError;
use crate::service::ServiceState;
use axum::{
    Json, Router,
    extract::{
        OriginalUri, Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::StatusCode,
    routing::{get, patch, post},
};
use hypranki_service::services::card::{
    CardDetails, CardError, CardListQuery, CardPage, CreateCardInput, ReviewAnswer, ReviewResult,
};
use hypranki_storage::{models::card::Card, repository::card::CardReview};
use serde::Deserialize;
use serde_json::Value;
use tracing::{info, warn};

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct UpdateContent {
    /// 完整字段对象，包含未改变的只读字段。
    content: Value,
    #[serde(default)]
    reset_memory: bool,
}
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct MoveCard {
    deck_id: i64,
}
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct ChangeTemplate {
    template_id: i64,
}
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct DuplicateCard {
    deck_id: i64,
    template_id: i64,
}
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
struct ReviewCard {
    answer: ReviewAnswer,
}
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct DueQuery {
    limit: u32,
}
impl Default for DueQuery {
    fn default() -> Self {
        Self { limit: 50 }
    }
}
#[derive(utoipa::ToSchema)]
struct CardErrorResponse {
    success: bool,
    message: String,
}

pub struct CardHandler;
impl CardHandler {
    pub fn router() -> Router<ServiceState> {
        Router::new()
            .route("/", post(create_card))
            .route("/list", get(list_cards))
            .route("/due", get(list_due))
            .route("/{id}", get(get_card).delete(delete_card))
            .route("/{id}/content", patch(update_content))
            .route("/{id}/move", patch(move_card))
            .route("/{id}/template", patch(change_template))
            .route("/{id}/duplicate", post(duplicate_card))
            .route("/{id}/reset-memory", post(reset_memory))
            .route("/{id}/review", post(review_card))
            .route("/{id}/review/preview", post(preview_review))
            .route("/{id}/reviews", get(review_history))
    }
    fn service_error(error: anyhow::Error) -> AppError {
        match error.downcast_ref::<CardError>() {
            Some(CardError::NotFound(_)) => {
                warn!(status = 404, error = %error, "卡片不存在");
                AppError::NotFound("卡片不存在或已被删除".into())
            }
            Some(CardError::InvalidInput(message)) => {
                warn!(status = 400, error = ?error, "卡片操作校验失败");
                AppError::BadRequest(message.clone())
            }
            // 数据库、FSRS、损坏的记忆状态和其他意外错误均不向客户端暴露细节。
            _ => AppError::InternalError(error),
        }
    }
    fn positive_id(id: i64) -> Result<i64, AppError> {
        if id <= 0 {
            return Err(AppError::BadRequest("请选择有效的卡片、牌组或模板".into()));
        }
        Ok(id)
    }
    fn id(path: Result<Path<i64>, PathRejection>) -> Result<i64, AppError> {
        let Path(id) = path.map_err(|error| {
            warn!(error = %error, "卡片路径参数无效");
            AppError::BadRequest("无法识别要操作的卡片".into())
        })?;
        Self::positive_id(id)
    }
    fn body<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, AppError> {
        body.map(|Json(value)| value).map_err(|error| {
            warn!(error = %error, "卡片请求数据格式错误");
            AppError::BadRequest("请求数据格式不正确，请检查必填项和字段类型".into())
        })
    }
    fn query<T>(query: Result<Query<T>, QueryRejection>) -> Result<T, AppError> {
        query.map(|Query(value)| value).map_err(|error| {
            warn!(error = %error, "卡片查询条件格式错误");
            AppError::BadRequest("查询条件格式不正确，请检查分页和筛选条件".into())
        })
    }
}

#[derive(utoipa::OpenApi)]
#[openapi(paths(create_card, list_cards, list_due, get_card, update_content, move_card, change_template, duplicate_card, delete_card, reset_memory, review_card, preview_review, review_history), tags((name = "卡片", description = "卡片管理与后端 FSRS 复习")))]
pub struct ApiDoc;
#[utoipa::path(post, path = "/card", tag = "卡片", summary = "创建卡片",
request_body = CreateCardInput,
responses((status = 201, description = "成功", body = Card), (status = 400, description = "参数或业务校验失败", body = CardErrorResponse),(status = 500, description = "内部服务错误", body = CardErrorResponse)))]
#[tracing::instrument(name = "创建卡片", skip_all, fields(method = "POST", path = %uri.path()))]
async fn create_card(
    OriginalUri(uri): OriginalUri,
    State(state): State<ServiceState>,
    body: Result<Json<CreateCardInput>, JsonRejection>,
) -> Result<(StatusCode, Json<Card>), AppError> {
    let input = CardHandler::body(body)?;
    CardHandler::positive_id(input.note_type_id)?;
    CardHandler::positive_id(input.template_id)?;
    CardHandler::positive_id(input.deck_id)?;
    let result = state
        .card_service
        .create(&input)
        .await
        .map_err(CardHandler::service_error)?;
    info!(status = 201, "创建卡片成功");
    Ok((StatusCode::CREATED, Json(result)))
}

#[utoipa::path(get, path = "/card/list", tag = "卡片", summary = "分页查询卡片",
params(("deck_id" = Option<i64>, Query, description = "牌组筛选", minimum = 1), ("page" = Option<u32>, Query, description = "页码，默认 1", minimum = 1), ("page_size" = Option<u32>, Query, description = "每页数量，默认 50", minimum = 1, maximum = 200)),
responses((status = 200, description = "成功", body = CardPage), (status = 400, description = "参数或业务校验失败", body = CardErrorResponse),(status = 500, description = "内部服务错误", body = CardErrorResponse)))]
#[tracing::instrument(name = "分页查询卡片", skip_all, fields(method = "GET", path = %uri.path()))]
async fn list_cards(
    OriginalUri(uri): OriginalUri,
    State(state): State<ServiceState>,
    query: Result<Query<CardListQuery>, QueryRejection>,
) -> Result<Json<CardPage>, AppError> {
    let query = CardHandler::query(query)?;
    let result = state
        .card_service
        .list(&query)
        .await
        .map_err(CardHandler::service_error)?;
    info!(status = 200, "分页查询卡片成功");
    Ok(Json(result))
}

#[utoipa::path(get, path = "/card/due", tag = "卡片", summary = "查询到期卡片",
params(("limit" = Option<u32>, Query, description = "返回数量，默认 50", minimum = 1, maximum = 200)),
responses((status = 200, description = "成功", body = [Card]), (status = 400, description = "参数或业务校验失败", body = CardErrorResponse),(status = 500, description = "内部服务错误", body = CardErrorResponse)))]
#[tracing::instrument(name = "查询到期卡片", skip_all, fields(method = "GET", path = %uri.path()))]
async fn list_due(
    OriginalUri(uri): OriginalUri,
    State(state): State<ServiceState>,
    query: Result<Query<DueQuery>, QueryRejection>,
) -> Result<Json<Vec<Card>>, AppError> {
    let query = CardHandler::query(query)?;
    if !(1..=200).contains(&query.limit) {
        return Err(AppError::BadRequest("limit 必须在 1 到 200 之间".into()));
    }
    let result = state
        .card_service
        .list_due(query.limit)
        .await
        .map_err(CardHandler::service_error)?;
    info!(status = 200, "查询到期卡片成功");
    Ok(Json(result))
}

#[utoipa::path(get, path = "/card/{id}", tag = "卡片", summary = "查询卡片详情",
params(("id" = i64, Path, description = "卡片 ID", minimum = 1)),
responses((status = 200, description = "成功", body = CardDetails), (status = 400, description = "参数或业务校验失败", body = CardErrorResponse),(status = 404, description = "卡片不存在", body = CardErrorResponse),(status = 500, description = "内部服务错误", body = CardErrorResponse)))]
#[tracing::instrument(name = "查询卡片详情", skip_all, fields(method = "GET", path = %uri.path()))]
async fn get_card(
    OriginalUri(uri): OriginalUri,
    State(state): State<ServiceState>,
    path: Result<Path<i64>, PathRejection>,
) -> Result<Json<CardDetails>, AppError> {
    let id = CardHandler::id(path)?;
    let result = state
        .card_service
        .get(id)
        .await
        .map_err(CardHandler::service_error)?;
    info!(status = 200, "查询卡片详情成功");
    Ok(Json(result))
}

#[utoipa::path(patch, path = "/card/{id}/content", tag = "卡片", summary = "更新卡片完整内容",
params(("id" = i64, Path, description = "卡片 ID", minimum = 1)),
request_body = UpdateContent,
responses((status = 200, description = "成功", body = Card), (status = 400, description = "参数或业务校验失败", body = CardErrorResponse),(status = 404, description = "卡片不存在", body = CardErrorResponse),(status = 500, description = "内部服务错误", body = CardErrorResponse)))]
#[tracing::instrument(name = "更新卡片完整内容", skip_all, fields(method = "PATCH", path = %uri.path()))]
async fn update_content(
    OriginalUri(uri): OriginalUri,
    State(state): State<ServiceState>,
    path: Result<Path<i64>, PathRejection>,
    body: Result<Json<UpdateContent>, JsonRejection>,
) -> Result<Json<Card>, AppError> {
    let id = CardHandler::id(path)?;
    let input = CardHandler::body(body)?;
    let result = state
        .card_service
        .update_content(id, input.content, input.reset_memory)
        .await
        .map_err(CardHandler::service_error)?;
    info!(status = 200, "更新卡片完整内容成功");
    Ok(Json(result))
}

#[utoipa::path(patch, path = "/card/{id}/move", tag = "卡片", summary = "移动卡片",
params(("id" = i64, Path, description = "卡片 ID", minimum = 1)),
request_body = MoveCard,
responses((status = 200, description = "成功", body = Card), (status = 400, description = "参数或业务校验失败", body = CardErrorResponse),(status = 404, description = "卡片不存在", body = CardErrorResponse),(status = 500, description = "内部服务错误", body = CardErrorResponse)))]
#[tracing::instrument(name = "移动卡片", skip_all, fields(method = "PATCH", path = %uri.path()))]
async fn move_card(
    OriginalUri(uri): OriginalUri,
    State(state): State<ServiceState>,
    path: Result<Path<i64>, PathRejection>,
    body: Result<Json<MoveCard>, JsonRejection>,
) -> Result<Json<Card>, AppError> {
    let id = CardHandler::id(path)?;
    let input = CardHandler::body(body)?;
    CardHandler::positive_id(input.deck_id)?;
    let result = state
        .card_service
        .move_to(id, input.deck_id)
        .await
        .map_err(CardHandler::service_error)?;
    info!(status = 200, "移动卡片成功");
    Ok(Json(result))
}

#[utoipa::path(patch, path = "/card/{id}/template", tag = "卡片", summary = "更换卡片模板",
params(("id" = i64, Path, description = "卡片 ID", minimum = 1)),
request_body = ChangeTemplate,
responses((status = 200, description = "成功", body = Card), (status = 400, description = "参数或业务校验失败", body = CardErrorResponse),(status = 404, description = "卡片不存在", body = CardErrorResponse),(status = 500, description = "内部服务错误", body = CardErrorResponse)))]
#[tracing::instrument(name = "更换卡片模板", skip_all, fields(method = "PATCH", path = %uri.path()))]
async fn change_template(
    OriginalUri(uri): OriginalUri,
    State(state): State<ServiceState>,
    path: Result<Path<i64>, PathRejection>,
    body: Result<Json<ChangeTemplate>, JsonRejection>,
) -> Result<Json<Card>, AppError> {
    let id = CardHandler::id(path)?;
    let input = CardHandler::body(body)?;
    CardHandler::positive_id(input.template_id)?;
    let result = state
        .card_service
        .change_template(id, input.template_id)
        .await
        .map_err(CardHandler::service_error)?;
    info!(status = 200, "更换卡片模板成功");
    Ok(Json(result))
}

#[utoipa::path(post, path = "/card/{id}/duplicate", tag = "卡片", summary = "复制为独立卡片",
params(("id" = i64, Path, description = "卡片 ID", minimum = 1)),
request_body = DuplicateCard,
responses((status = 201, description = "成功", body = Card), (status = 400, description = "参数或业务校验失败", body = CardErrorResponse),(status = 404, description = "卡片不存在", body = CardErrorResponse),(status = 500, description = "内部服务错误", body = CardErrorResponse)))]
#[tracing::instrument(name = "复制为独立卡片", skip_all, fields(method = "POST", path = %uri.path()))]
async fn duplicate_card(
    OriginalUri(uri): OriginalUri,
    State(state): State<ServiceState>,
    path: Result<Path<i64>, PathRejection>,
    body: Result<Json<DuplicateCard>, JsonRejection>,
) -> Result<(StatusCode, Json<Card>), AppError> {
    let id = CardHandler::id(path)?;
    let input = CardHandler::body(body)?;
    CardHandler::positive_id(input.deck_id)?;
    CardHandler::positive_id(input.template_id)?;
    let result = state
        .card_service
        .duplicate(id, input.deck_id, input.template_id)
        .await
        .map_err(CardHandler::service_error)?;
    info!(status = 201, "复制为独立卡片成功");
    Ok((StatusCode::CREATED, Json(result)))
}

#[utoipa::path(delete, path = "/card/{id}", tag = "卡片", summary = "删除卡片及独占内容",
params(("id" = i64, Path, description = "卡片 ID", minimum = 1)),
responses((status = 204, description = "成功"), (status = 400, description = "参数或业务校验失败", body = CardErrorResponse),(status = 404, description = "卡片不存在", body = CardErrorResponse),(status = 500, description = "内部服务错误", body = CardErrorResponse)))]
#[tracing::instrument(name = "删除卡片及独占内容", skip_all, fields(method = "DELETE", path = %uri.path()))]
async fn delete_card(
    OriginalUri(uri): OriginalUri,
    State(state): State<ServiceState>,
    path: Result<Path<i64>, PathRejection>,
) -> Result<StatusCode, AppError> {
    let id = CardHandler::id(path)?;
    state
        .card_service
        .delete(id)
        .await
        .map_err(CardHandler::service_error)?;
    info!(status = 204, "删除卡片及独占内容成功");
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/card/{id}/reset-memory", tag = "卡片", summary = "重置卡片记忆并保留历史",
params(("id" = i64, Path, description = "卡片 ID", minimum = 1)),
responses((status = 200, description = "成功", body = Card), (status = 400, description = "参数或业务校验失败", body = CardErrorResponse),(status = 404, description = "卡片不存在", body = CardErrorResponse),(status = 500, description = "内部服务错误", body = CardErrorResponse)))]
#[tracing::instrument(name = "重置卡片记忆并保留历史", skip_all, fields(method = "POST", path = %uri.path()))]
async fn reset_memory(
    OriginalUri(uri): OriginalUri,
    State(state): State<ServiceState>,
    path: Result<Path<i64>, PathRejection>,
) -> Result<Json<Card>, AppError> {
    let id = CardHandler::id(path)?;
    let result = state
        .card_service
        .reset_memory(id)
        .await
        .map_err(CardHandler::service_error)?;
    info!(status = 200, "重置卡片记忆并保留历史成功");
    Ok(Json(result))
}

#[utoipa::path(post, path = "/card/{id}/review", tag = "卡片", summary = "提交复习并更新记忆状态",
params(("id" = i64, Path, description = "卡片 ID", minimum = 1)),
request_body = ReviewCard,
responses((status = 200, description = "成功", body = ReviewResult), (status = 400, description = "参数或业务校验失败", body = CardErrorResponse),(status = 404, description = "卡片不存在", body = CardErrorResponse),(status = 500, description = "内部服务错误", body = CardErrorResponse)))]
#[tracing::instrument(name = "提交复习并更新记忆状态", skip_all, fields(method = "POST", path = %uri.path()))]
async fn review_card(
    OriginalUri(uri): OriginalUri,
    State(state): State<ServiceState>,
    path: Result<Path<i64>, PathRejection>,
    body: Result<Json<ReviewCard>, JsonRejection>,
) -> Result<Json<ReviewResult>, AppError> {
    let id = CardHandler::id(path)?;
    let input = CardHandler::body(body)?;
    let result = state
        .card_service
        .review(id, input.answer)
        .await
        .map_err(CardHandler::service_error)?;
    info!(status = 200, "提交复习并更新记忆状态成功");
    Ok(Json(result))
}

#[utoipa::path(post, path = "/card/{id}/review/preview", tag = "卡片", summary = "预览复习结果（不写入）",
params(("id" = i64, Path, description = "卡片 ID", minimum = 1)),
request_body = ReviewCard,
responses((status = 200, description = "成功", body = ReviewResult), (status = 400, description = "参数或业务校验失败", body = CardErrorResponse),(status = 404, description = "卡片不存在", body = CardErrorResponse),(status = 500, description = "内部服务错误", body = CardErrorResponse)))]
#[tracing::instrument(name = "预览复习结果（不写入）", skip_all, fields(method = "POST", path = %uri.path()))]
async fn preview_review(
    OriginalUri(uri): OriginalUri,
    State(state): State<ServiceState>,
    path: Result<Path<i64>, PathRejection>,
    body: Result<Json<ReviewCard>, JsonRejection>,
) -> Result<Json<ReviewResult>, AppError> {
    let id = CardHandler::id(path)?;
    let input = CardHandler::body(body)?;
    let result = state
        .card_service
        .preview_review(id, input.answer)
        .await
        .map_err(CardHandler::service_error)?;
    info!(status = 200, "预览复习结果（不写入）成功");
    Ok(Json(result))
}

#[utoipa::path(get, path = "/card/{id}/reviews", tag = "卡片", summary = "查询卡片复习历史",
params(("id" = i64, Path, description = "卡片 ID", minimum = 1)),
responses((status = 200, description = "成功", body = [CardReview]), (status = 400, description = "参数或业务校验失败", body = CardErrorResponse),(status = 404, description = "卡片不存在", body = CardErrorResponse),(status = 500, description = "内部服务错误", body = CardErrorResponse)))]
#[tracing::instrument(name = "查询卡片复习历史", skip_all, fields(method = "GET", path = %uri.path()))]
async fn review_history(
    OriginalUri(uri): OriginalUri,
    State(state): State<ServiceState>,
    path: Result<Path<i64>, PathRejection>,
) -> Result<Json<Vec<CardReview>>, AppError> {
    let id = CardHandler::id(path)?;
    let result = state
        .card_service
        .review_history(id)
        .await
        .map_err(CardHandler::service_error)?;
    info!(status = 200, "查询卡片复习历史成功");
    Ok(Json(result))
}
