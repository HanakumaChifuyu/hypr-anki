use super::RequestState;
use super::app_error::AppError;
use axum::{
    Json, Router,
    extract::{
        OriginalUri, Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    http::StatusCode,
    routing::{get, post},
};
use hypranki_service::services::note_type::{NoteTypeError, NoteTypeService, UpdateNoteType};
use hypranki_storage::models::note::{CreateNoteType, NoteType};
use tracing::{info, warn};

#[derive(utoipa::ToSchema)]
struct NoteTypeErrorResponse {
    success: bool,
    message: String,
}

pub struct NoteTypeHandler;

impl NoteTypeHandler {
    pub fn router() -> Router<RequestState> {
        Router::new()
            .route("/", post(create_type))
            .route("/list", get(list_types))
            .route(
                "/{id}",
                get(get_type).patch(update_type).delete(delete_type),
            )
    }

    fn service_error(error: anyhow::Error) -> AppError {
        match error.downcast_ref::<NoteTypeError>() {
            Some(NoteTypeError::TypeNotFound(_)) => {
                warn!(status = 404, error = %error, "笔记类型不存在");
                AppError::NotFound("笔记类型不存在或已被删除".into())
            }
            Some(NoteTypeError::InvalidInput(message)) => {
                warn!(status = 400, error = %error, "笔记类型校验失败");
                AppError::BadRequest(message.clone())
            }
            Some(NoteTypeError::TypeInUseForUpdate(_)) => {
                warn!(status = 400, error = %error, "笔记类型已被使用");
                AppError::BadRequest("该笔记类型已被使用，不能增删字段或修改字段名称和类型".into())
            }
            Some(NoteTypeError::TypeInUseForDelete(_)) => {
                warn!(status = 400, error = %error, "笔记类型已被使用");
                AppError::BadRequest("该笔记类型已被使用，请先删除关联的卡片或内容".into())
            }
            _ => AppError::InternalError(error),
        }
    }

    fn id(path: Result<Path<i64>, PathRejection>) -> Result<i64, AppError> {
        let Path(id) = path.map_err(|error| {
            warn!(error = %error, "笔记类型路径参数无效");
            AppError::BadRequest("无法识别要操作的笔记类型".into())
        })?;
        if id <= 0 {
            return Err(AppError::BadRequest("请选择有效的笔记类型".into()));
        }
        Ok(id)
    }

    fn body<T>(body: Result<Json<T>, JsonRejection>) -> Result<T, AppError> {
        body.map(|Json(value)| value).map_err(|error| {
            warn!(error = %error, "笔记类型请求数据格式错误");
            AppError::BadRequest("请求数据格式不正确，请检查必填项和字段类型".into())
        })
    }
}

#[derive(utoipa::OpenApi)]
#[openapi(paths(create_type, list_types, get_type, update_type, delete_type),
tags((name = "笔记类型", description = "笔记类型与字段配置")))]
pub struct ApiDoc;

#[utoipa::path(post, path = "/note-type", tag = "笔记类型", summary = "创建笔记类型",
request_body = CreateNoteType,
responses((status = 201, description = "创建成功", body = NoteType),
(status = 400, description = "请求数据或字段定义无效", body = NoteTypeErrorResponse),
(status = 500, description = "内部服务错误", body = NoteTypeErrorResponse)))]
#[tracing::instrument(name = "创建笔记类型", skip_all, fields(method = "POST", path = %uri.path()))]
async fn create_type(
    OriginalUri(uri): OriginalUri,
    State(state): State<RequestState>,
    body: Result<Json<CreateNoteType>, JsonRejection>,
) -> Result<(StatusCode, Json<NoteType>), AppError> {
    let input = NoteTypeHandler::body(body)?;
    let mut conn = state.acquire().await?;
    let result = NoteTypeService::create_type(&mut conn, &input)
        .await
        .map_err(NoteTypeHandler::service_error)?;
    info!(status = 201, "创建笔记类型成功");
    Ok((StatusCode::CREATED, Json(result)))
}

#[utoipa::path(get, path = "/note-type/list", tag = "笔记类型", summary = "查询笔记类型列表",
responses((status = 200, description = "按创建顺序返回全部类型", body = [NoteType]),
(status = 500, description = "内部服务错误", body = NoteTypeErrorResponse)))]
#[tracing::instrument(name = "查询笔记类型列表", skip_all, fields(method = "GET", path = %uri.path()))]
async fn list_types(
    OriginalUri(uri): OriginalUri,
    State(state): State<RequestState>,
) -> Result<Json<Vec<NoteType>>, AppError> {
    let mut conn = state.acquire().await?;
    let result = NoteTypeService::list_types(&mut conn)
        .await
        .map_err(NoteTypeHandler::service_error)?;
    info!(status = 200, count = result.len(), "查询笔记类型列表成功");
    Ok(Json(result))
}

#[utoipa::path(get, path = "/note-type/{id}", tag = "笔记类型", summary = "查询笔记类型详情",
params(("id" = i64, Path, description = "笔记类型标识", minimum = 1)),
responses((status = 200, description = "查询成功", body = NoteType),
(status = 400, description = "路径参数无效", body = NoteTypeErrorResponse),
(status = 404, description = "笔记类型不存在", body = NoteTypeErrorResponse),
(status = 500, description = "内部服务错误", body = NoteTypeErrorResponse)))]
#[tracing::instrument(name = "查询笔记类型详情", skip_all, fields(method = "GET", path = %uri.path()))]
async fn get_type(
    OriginalUri(uri): OriginalUri,
    State(state): State<RequestState>,
    path: Result<Path<i64>, PathRejection>,
) -> Result<Json<NoteType>, AppError> {
    let id = NoteTypeHandler::id(path)?;
    let mut conn = state.acquire().await?;
    let result = NoteTypeService::get_type(&mut conn, id)
        .await
        .map_err(NoteTypeHandler::service_error)?;
    info!(status = 200, "查询笔记类型详情成功");
    Ok(Json(result))
}

#[utoipa::path(patch, path = "/note-type/{id}", tag = "笔记类型", summary = "更新笔记类型",
description = "未提供的属性保持原值。fields 提供时整体替换；类型已被使用后，只能修改类型名称、字段顺序和可编辑属性。",
params(("id" = i64, Path, description = "笔记类型标识", minimum = 1)),
request_body = UpdateNoteType,
responses((status = 200, description = "更新成功", body = NoteType),
(status = 400, description = "请求无效或字段结构已被使用", body = NoteTypeErrorResponse),
(status = 404, description = "笔记类型不存在", body = NoteTypeErrorResponse),
(status = 500, description = "内部服务错误", body = NoteTypeErrorResponse)))]
#[tracing::instrument(name = "更新笔记类型", skip_all, fields(method = "PATCH", path = %uri.path()))]
async fn update_type(
    OriginalUri(uri): OriginalUri,
    State(state): State<RequestState>,
    path: Result<Path<i64>, PathRejection>,
    body: Result<Json<UpdateNoteType>, JsonRejection>,
) -> Result<Json<NoteType>, AppError> {
    let id = NoteTypeHandler::id(path)?;
    let input = NoteTypeHandler::body(body)?;
    let mut conn = state.acquire().await?;
    let result = NoteTypeService::update_type(&mut conn, id, &input)
        .await
        .map_err(NoteTypeHandler::service_error)?;
    info!(status = 200, "更新笔记类型成功");
    Ok(Json(result))
}

#[utoipa::path(delete, path = "/note-type/{id}", tag = "笔记类型", summary = "删除笔记类型",
params(("id" = i64, Path, description = "笔记类型标识", minimum = 1)),
responses((status = 204, description = "删除成功"),
(status = 400, description = "路径参数无效或类型已被使用", body = NoteTypeErrorResponse),
(status = 404, description = "笔记类型不存在", body = NoteTypeErrorResponse),
(status = 500, description = "内部服务错误", body = NoteTypeErrorResponse)))]
#[tracing::instrument(name = "删除笔记类型", skip_all, fields(method = "DELETE", path = %uri.path()))]
async fn delete_type(
    OriginalUri(uri): OriginalUri,
    State(state): State<RequestState>,
    path: Result<Path<i64>, PathRejection>,
) -> Result<StatusCode, AppError> {
    let id = NoteTypeHandler::id(path)?;
    let mut conn = state.acquire().await?;
    NoteTypeService::delete_type(&mut conn, id)
        .await
        .map_err(NoteTypeHandler::service_error)?;
    info!(status = 204, "删除笔记类型成功");
    Ok(StatusCode::NO_CONTENT)
}
