//! 开发态本地 HTTP 桥（`axum`，仅由可选特性 `dev-bridge` 启用，不进入正式桌面发布包）。
//!
//! 用途：
//! - 让前端在普通浏览器 / IDE 内置浏览器中通过 Vite 同源代理直连真实 Rust 后端与本地 SQLite；
//! - 复用 `AppState` / `AppServices` / `qp-ingest` / `qp-typeset` / OS 密钥链流式 AI 代理，无需重复维护两套业务代码；
//! - 通过 SSE 推送真实 SQLite `db-changed-event` 实时变更流与 `ai_proxy_stream` 分片流。
//!
//! 安全边界：
//! 1. 仅绑定 `127.0.0.1` 回环地址，绝不监听外网接口；
//! 2. 校验 `Host` 与 `Origin` 仅允许 `127.0.0.1` / `localhost`（防 DNS 重绑定与跨站请求）；
//! 3. 所有 `POST` 请求强制要求自定义头 `X-QuestPilot-Dev-Bridge: 1`（阻断外部网页简单请求 CSRF）。

use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{DefaultBodyLimit, Path as AxumPath, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use qp_app::{AiChatContextOptions, SaveApiProfileInput};
use qp_domain::{
    ApiConfig, AppError, ChatHistoryInput, CreatePromptInput, CreateQuestionBankInput,
    CreateQuestionInput, ErrorCode, FsrsRating, PracticeFinishInput, PracticeRecordInput,
    WrongBookPracticeResult,
};
use qp_store::{DATABASE_FILE_NAME, legacy_database_candidates, legacy_database_status};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::{BroadcastStream, ReceiverStream};
use url::Url;

use crate::ai;
use crate::commands::ai_proxy::{
    AiProxyStreamEvent, AiProxyStreamRequest, get_runtime_target_with_state,
    prepare_chat_context_with_state, stream_ai_proxy_with_state,
};
use crate::commands::question::{PaginatedQuestions, total_pages};
use crate::commands::settings::TestApiConfigInput;
use crate::commands::typeset::TypesetExportOptions;
use crate::commands::wrong_book::PaginatedWrongBookItems;
use crate::commands::{
    FileSaveResult, SnapshotResult, SuccessResult, ai_cmd, ai_tools, ingest, media, semantic_model,
    settings, typeset,
};
use crate::state::AppState;

pub const DEFAULT_DEV_BRIDGE_PORT: u16 = 38422;
pub const DEV_BRIDGE_HEADER: &str = "x-questpilot-dev-bridge";
const MAX_BODY_BYTES: usize = 48 * 1024 * 1024;
const APP_IDENTIFIER: &str = "com.questpilot.desktop";

#[derive(Debug, Deserialize)]
struct InvokeRequest {
    cmd: String,
    #[serde(default)]
    args: Value,
}

#[derive(Debug, Deserialize)]
struct AiProxyStreamBody {
    request: AiProxyStreamRequest,
}

/// 解析默认 SQLite 数据库路径：优先读 `QP_DEV_BRIDGE_DB`，否则对齐 Tauri 桌面端默认应用数据目录。
pub fn resolve_default_db_path() -> PathBuf {
    if let Some(custom) = std::env::var_os("QP_DEV_BRIDGE_DB")
        && !custom.is_empty()
    {
        return PathBuf::from(custom);
    }

    #[cfg(target_os = "windows")]
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return PathBuf::from(appdata)
            .join(APP_IDENTIFIER)
            .join(DATABASE_FILE_NAME);
    }

    #[cfg(not(target_os = "windows"))]
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg)
            .join(APP_IDENTIFIER)
            .join(DATABASE_FILE_NAME);
    }
    #[cfg(not(target_os = "windows"))]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home)
            .join(".local/share")
            .join(APP_IDENTIFIER)
            .join(DATABASE_FILE_NAME);
    }

    PathBuf::from("target")
        .join("dev-bridge")
        .join(DATABASE_FILE_NAME)
}

pub fn build_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/health", get(handle_health))
        .route("/invoke", post(handle_invoke))
        .route("/stream/ai-proxy", post(handle_ai_proxy_stream))
        .route("/events", get(handle_db_events))
        .route("/media/{filename}", get(handle_media_file))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(state)
}

async fn handle_media_file(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(filename): AxumPath<String>,
) -> Response {
    if let Err(resp) = verify_localhost_request(&headers, false) {
        return resp;
    }
    let state_clone = state.clone();
    let read_res = tokio::task::spawn_blocking(move || {
        media::read_media_file_with_state(&state_clone, &filename)
    })
    .await;
    match read_res {
        Ok(Ok((bytes, mime))) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, mime),
                (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
            ],
            bytes,
        )
            .into_response(),
        Ok(Err(err)) => app_error_response(err),
        Err(err) => app_error_response(AppError::config(format!("读取本地媒体任务失败: {err}"))),
    }
}

fn is_loopback_host(host: &str) -> bool {
    let bare = host
        .trim()
        .trim_start_matches('[')
        .split(']')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(bare.as_str(), "127.0.0.1" | "localhost" | "::1")
}

fn verify_localhost_request(
    headers: &HeaderMap,
    require_custom_header: bool,
) -> Result<(), Response> {
    if let Some(host_val) = headers.get("host").and_then(|v| v.to_str().ok())
        && !is_loopback_host(host_val)
    {
        return Err((
            StatusCode::FORBIDDEN,
            Json(AppError::new(
                ErrorCode::ValidationFailed,
                "Forbidden",
                "开发态 HTTP 桥仅允许本机回环 Host 访问",
            )),
        )
            .into_response());
    }

    if let Some(origin_val) = headers.get("origin").and_then(|v| v.to_str().ok()) {
        let allowed = Url::parse(origin_val).ok().is_some_and(|u| {
            matches!(u.scheme(), "http" | "https") && u.host_str().is_some_and(is_loopback_host)
        });
        if !allowed {
            return Err((
                StatusCode::FORBIDDEN,
                Json(AppError::new(
                    ErrorCode::ValidationFailed,
                    "Forbidden",
                    "开发态 HTTP 桥拒绝非本机 Origin 的跨域访问",
                )),
            )
                .into_response());
        }
    }

    if require_custom_header {
        let valid = headers
            .get(DEV_BRIDGE_HEADER)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.trim() == "1");
        if !valid {
            return Err((
                StatusCode::FORBIDDEN,
                Json(AppError::new(
                    ErrorCode::ValidationFailed,
                    "Forbidden",
                    "缺少必需的开发桥校验头 X-QuestPilot-Dev-Bridge: 1",
                )),
            )
                .into_response());
        }
    }

    Ok(())
}

fn app_error_response(error: AppError) -> Response {
    let status = match error.code {
        ErrorCode::DatabaseError | ErrorCode::DatabaseCorrupted | ErrorCode::InternalError => {
            StatusCode::INTERNAL_SERVER_ERROR
        }
        ErrorCode::NotFound
        | ErrorCode::BankNotFound
        | ErrorCode::QuestionNotFound
        | ErrorCode::PromptNotFound
        | ErrorCode::ChatNotFound => StatusCode::NOT_FOUND,
        ErrorCode::UnauthorizedPath => StatusCode::FORBIDDEN,
        _ => StatusCode::BAD_REQUEST,
    };
    (status, Json(error)).into_response()
}

fn arg_required<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T, AppError> {
    let val = args.get(key).cloned().ok_or_else(|| {
        AppError::new(
            ErrorCode::ValidationFailed,
            "Validation",
            format!("缺少必需参数: {key}"),
        )
    })?;
    serde_json::from_value(val).map_err(|err| {
        AppError::new(
            ErrorCode::ValidationFailed,
            "Validation",
            format!("参数 {key} 反序列化失败: {err}"),
        )
    })
}

fn arg_optional<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>, AppError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(val) => serde_json::from_value(val.clone())
            .map(Some)
            .map_err(|err| {
                AppError::new(
                    ErrorCode::ValidationFailed,
                    "Validation",
                    format!("可选参数 {key} 反序列化失败: {err}"),
                )
            }),
    }
}

fn to_json<T: serde::Serialize>(value: T) -> Result<Value, AppError> {
    serde_json::to_value(value).map_err(|err| {
        AppError::new(
            ErrorCode::InternalError,
            "Internal",
            format!("序列化响应失败: {err}"),
        )
    })
}

async fn handle_health(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Err(resp) = verify_localhost_request(&headers, false) {
        return resp;
    }
    Json(json!({
        "ok": true,
        "mode": "dev-bridge",
        "version": env!("CARGO_PKG_VERSION"),
        "dbPath": state.db_path().to_string_lossy(),
        "features": {
            "localBert": cfg!(feature = "local-bert"),
            "embeddedTypst": cfg!(feature = "embedded-typst"),
        }
    }))
    .into_response()
}

async fn handle_invoke(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(payload): Json<InvokeRequest>,
) -> Response {
    if let Err(resp) = verify_localhost_request(&headers, true) {
        return resp;
    }

    match dispatch_command(state.as_ref(), payload.cmd.as_str(), &payload.args).await {
        Ok(value) => (StatusCode::OK, Json(value)).into_response(),
        Err(error) => app_error_response(error),
    }
}

async fn handle_ai_proxy_stream(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<AiProxyStreamBody>,
) -> Response {
    if let Err(resp) = verify_localhost_request(&headers, true) {
        return resp;
    }

    let (tx, rx) = mpsc::channel::<AiProxyStreamEvent>(64);
    let state_clone = state.clone();
    tokio::spawn(async move {
        let tx_emit = tx.clone();
        let res = stream_ai_proxy_with_state(state_clone.as_ref(), body.request, |event| {
            let _ = tx_emit.try_send(event);
        })
        .await;
        if let Err(err) = res {
            let _ = tx
                .send(AiProxyStreamEvent::Error {
                    message: err.message,
                })
                .await;
        }
    });

    let stream = ReceiverStream::new(rx).map(|event| {
        let data = serde_json::to_string(&event).unwrap_or_else(|_| {
            "{\"type\":\"error\",\"message\":\"序列化流事件失败\"}".to_string()
        });
        Ok::<Event, Infallible>(Event::default().event("ai-proxy").data(data))
    });

    Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
        .into_response()
}

async fn handle_db_events(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Err(resp) = verify_localhost_request(&headers, false) {
        return resp;
    }

    let rx = state.subscribe_changes();
    let stream = BroadcastStream::new(rx).filter_map(|item| match item {
        Ok(batch) => serde_json::to_string(&batch)
            .ok()
            .map(|data| Ok::<Event, Infallible>(Event::default().event("db-changed").data(data))),
        Err(_) => None,
    });

    Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
        .into_response()
}

async fn dispatch_command(state: &AppState, cmd: &str, args: &Value) -> Result<Value, AppError> {
    match cmd {
        // ==================== 题库管理 ====================
        "question_bank_create" => {
            let data: CreateQuestionBankInput = arg_required(args, "data")?;
            to_json(state.services().await.create_bank(data).await?)
        }
        "question_bank_get_all" => to_json(state.services().await.list_banks().await?),
        "question_bank_get_by_id" => {
            let id: i64 = arg_required(args, "id")?;
            to_json(state.services().await.get_bank(id).await?)
        }
        "question_bank_update" => {
            let id: i64 = arg_required(args, "id")?;
            let data: CreateQuestionBankInput = arg_required(args, "data")?;
            to_json(state.services().await.update_bank(id, data).await?)
        }
        "question_bank_delete" => {
            let id: i64 = arg_required(args, "id")?;
            state.services().await.delete_bank(id).await?;
            Ok(Value::Null)
        }

        // ==================== 题目管理 ====================
        "question_create" => {
            let data: CreateQuestionInput = arg_required(args, "data")?;
            let bank_id: i64 = arg_required(args, "bankId")?;
            to_json(
                state
                    .services()
                    .await
                    .create_question(bank_id, data)
                    .await?,
            )
        }
        "question_create_batch" | "csv_import" => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let questions: Vec<CreateQuestionInput> = arg_required(args, "questions")?;
            to_json(
                state
                    .services()
                    .await
                    .import_questions(bank_id, questions)
                    .await?,
            )
        }
        "question_get_by_bank_id" => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let page = arg_optional::<u32>(args, "page")?.unwrap_or(1).max(1);
            let page_size = arg_optional::<u32>(args, "pageSize")?
                .unwrap_or(20)
                .clamp(1, 1000);
            let question_type = arg_optional::<String>(args, "questionType")?;
            let offset = (page - 1) * page_size;
            let (data, total) = state
                .services()
                .await
                .get_questions_paginated(bank_id, offset, page_size, question_type)
                .await?;
            to_json(PaginatedQuestions {
                data,
                total,
                page,
                page_size,
                total_pages: total_pages(total, page_size),
            })
        }
        "question_get_random" => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let limit = arg_optional::<u32>(args, "limit")?;
            let question_type = arg_optional::<String>(args, "questionType")?;
            to_json(
                state
                    .services()
                    .await
                    .get_random_questions(bank_id, limit, question_type)
                    .await?,
            )
        }
        "question_get_by_id" => {
            let id: i64 = arg_required(args, "id")?;
            to_json(state.services().await.get_question_by_id(id).await?)
        }
        "question_update" => {
            let id: i64 = arg_required(args, "id")?;
            let data: CreateQuestionInput = arg_required(args, "data")?;
            to_json(state.services().await.update_question(id, data).await?)
        }
        "question_delete" => {
            let ids: Vec<i64> = arg_required(args, "ids")?;
            state.services().await.delete_questions(&ids).await?;
            Ok(Value::Null)
        }
        "question_restore" => {
            let ids: Vec<i64> = arg_required(args, "ids")?;
            to_json(state.services().await.restore_questions(&ids).await?)
        }
        "question_list_trash" => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            to_json(state.services().await.list_trash_questions(bank_id).await?)
        }
        "question_list_revisions" => {
            let question_id: i64 = arg_required(args, "questionId")?;
            to_json(
                state
                    .services()
                    .await
                    .list_question_revisions(question_id)
                    .await?,
            )
        }
        "question_search" => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let keyword: String = arg_required(args, "keyword")?;
            let page = arg_optional::<u32>(args, "page")?.unwrap_or(1).max(1);
            let page_size = arg_optional::<u32>(args, "pageSize")?
                .unwrap_or(20)
                .clamp(1, 1000);
            let question_type = arg_optional::<String>(args, "questionType")?;
            let offset = (page - 1) * page_size;
            let (data, total) = state
                .services()
                .await
                .search_questions_paginated(bank_id, keyword, offset, page_size, question_type)
                .await?;
            to_json(PaginatedQuestions {
                data,
                total,
                page,
                page_size,
                total_pages: total_pages(total, page_size),
            })
        }
        "question_find_duplicates" => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            to_json(state.services().await.find_duplicates(bank_id).await?)
        }
        "question_find_semantic_duplicates" => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let threshold = arg_optional::<f64>(args, "threshold")?;
            to_json(
                state
                    .services()
                    .await
                    .find_semantic_duplicates(bank_id, threshold)
                    .await?,
            )
        }
        "question_find_similar" => {
            let question_id: i64 = arg_required(args, "questionId")?;
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(
                state
                    .services()
                    .await
                    .find_similar_questions(question_id, limit)
                    .await?,
            )
        }
        "question_search_semantic" => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            let query: String = arg_required(args, "query")?;
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(
                state
                    .services()
                    .await
                    .search_questions_semantic(bank_id, query, limit)
                    .await?,
            )
        }

        // ==================== 统计与数据库维护 ====================
        "stats_get_dashboard" => to_json(state.services().await.get_dashboard().await?),
        "stats_get_operation_logs" => {
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(state.services().await.get_operation_logs(limit).await?)
        }
        "stats_get_type_distribution" => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            to_json(
                state
                    .services()
                    .await
                    .get_type_distribution(bank_id)
                    .await?,
            )
        }
        "stats_get_activity_heatmap" => {
            let days = arg_optional::<u32>(args, "days")?;
            to_json(state.services().await.get_activity_heatmap(days).await?)
        }
        "db_health_status" => to_json(state.services().await.db_health().await?),
        "db_list_changes_since" => {
            let since_seq: i64 = arg_required(args, "sinceSeq")?;
            let limit = arg_optional::<u32>(args, "limit")?.unwrap_or(200);
            to_json(
                state
                    .services()
                    .await
                    .list_changes_since(since_seq, limit)
                    .await?,
            )
        }
        "db_subscribe_changes" => Ok(Value::Null),
        "db_create_snapshot" => {
            let target_path: String = arg_required(args, "targetPath")?;
            let safe_target = state.verify_snapshot_target(&target_path)?;
            let safe_str = safe_target.to_string_lossy().into_owned();
            state.services().await.create_snapshot(&safe_str).await?;
            to_json(SnapshotResult {
                success: true,
                path: safe_str,
            })
        }

        // ==================== 设置、配置、草稿与迁移 ====================
        "settings_get_theme" => to_json(state.services().await.get_theme().await?),
        "settings_set_theme" => {
            let theme: String = arg_required(args, "theme")?;
            state.services().await.set_theme(theme).await?;
            Ok(Value::Null)
        }
        "settings_get_locale" => to_json(state.services().await.get_locale().await?),
        "settings_set_locale" => {
            let locale: String = arg_required(args, "locale")?;
            state.services().await.set_locale(locale).await?;
            Ok(Value::Null)
        }
        "settings_get_wrong_book_threshold" => {
            to_json(state.services().await.get_wrong_book_threshold().await?)
        }
        "settings_set_wrong_book_threshold" => {
            let threshold: i64 = arg_required(args, "threshold")?;
            state
                .services()
                .await
                .set_wrong_book_threshold(threshold)
                .await?;
            Ok(Value::Null)
        }
        "settings_get_api_config" => to_json(state.services().await.get_public_api_config().await?),
        "settings_set_api_config" => {
            let config: ApiConfig = arg_required(args, "config")?;
            state.services().await.set_api_config(config).await?;
            to_json(SuccessResult::ok())
        }
        "settings_list_api_profiles" => to_json(state.services().await.list_api_profiles().await?),
        "settings_save_api_profile" => {
            let input: SaveApiProfileInput = arg_required(args, "input")?;
            to_json(state.services().await.save_api_profile(input).await?)
        }
        "settings_activate_api_profile" => {
            let profile_id: String = arg_required(args, "profileId")?;
            to_json(
                state
                    .services()
                    .await
                    .activate_api_profile(&profile_id)
                    .await?,
            )
        }
        "settings_delete_api_profile" => {
            let profile_id: String = arg_required(args, "profileId")?;
            to_json(
                state
                    .services()
                    .await
                    .delete_api_profile(&profile_id)
                    .await?,
            )
        }
        "settings_test_api_connection" => {
            let config = arg_optional::<TestApiConfigInput>(args, "config")?;
            settings::test_api_connection_with_state(state, config).await
        }
        "migration_get_legacy_status" => {
            let target_path = state.db_path();
            let candidates = legacy_database_candidates(target_path);
            to_json(legacy_database_status(target_path, &candidates).await?)
        }
        "migration_backup_and_replace_from_legacy" => {
            let legacy_path: String = arg_required(args, "legacyPath")?;
            let confirmation: String = arg_required(args, "confirmation")?;
            let candidates = legacy_database_candidates(state.db_path());
            to_json(
                state
                    .replace_from_legacy(Path::new(&legacy_path), &candidates, &confirmation)
                    .await?,
            )
        }
        "draft_save" => {
            let data: Value = arg_required(args, "data")?;
            state.services().await.save_draft(data).await?;
            to_json(SuccessResult::ok())
        }
        "draft_load" => to_json(state.services().await.load_draft().await?),
        "draft_clear" => {
            state.services().await.clear_draft().await?;
            to_json(SuccessResult::ok())
        }

        // ==================== Prompt 与聊天历史 ====================
        "prompt_get_all" => to_json(state.services().await.list_prompts().await?),
        "prompt_get_by_id" => {
            let id: i64 = arg_required(args, "id")?;
            to_json(state.services().await.get_prompt(id).await?)
        }
        "prompt_create" => {
            let data: CreatePromptInput = arg_required(args, "data")?;
            to_json(state.services().await.create_prompt(data).await?)
        }
        "prompt_update" => {
            let id: i64 = arg_required(args, "id")?;
            let data: CreatePromptInput = arg_required(args, "data")?;
            to_json(state.services().await.update_prompt(id, data).await?)
        }
        "prompt_delete" => {
            let id: i64 = arg_required(args, "id")?;
            state.services().await.delete_prompt(id).await?;
            to_json(SuccessResult::ok())
        }
        "chat_history_save" => {
            let data: ChatHistoryInput = arg_required(args, "data")?;
            to_json(state.services().await.save_chat_history(data).await?)
        }
        "chat_history_update" => {
            let id: i64 = arg_required(args, "id")?;
            let messages: Value = arg_required(args, "messages")?;
            to_json(
                state
                    .services()
                    .await
                    .update_chat_history(id, messages)
                    .await?,
            )
        }
        "chat_history_get_all" => {
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(state.services().await.list_chat_history(limit).await?)
        }
        "chat_history_get_by_id" => {
            let id: i64 = arg_required(args, "id")?;
            to_json(state.services().await.get_chat_history(id).await?)
        }
        "chat_history_delete" => {
            let id: i64 = arg_required(args, "id")?;
            state.services().await.delete_chat_history(id).await?;
            to_json(SuccessResult::ok())
        }

        // ==================== 练习、错题本、FSRS 与知识点 ====================
        "practice_save_record" => {
            let record: PracticeRecordInput = arg_required(args, "record")?;
            state.services().await.save_practice_record(record).await?;
            to_json(SuccessResult::ok())
        }
        "practice_finish_session" => {
            let input: PracticeFinishInput = arg_required(args, "input")?;
            state
                .services()
                .await
                .finish_practice_session(input)
                .await?;
            to_json(SuccessResult::ok())
        }
        "practice_get_records" => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(
                state
                    .services()
                    .await
                    .get_practice_records(bank_id, limit)
                    .await?,
            )
        }
        "practice_get_all_stats" => to_json(state.services().await.get_all_practice_stats().await?),
        "wrong_book_get_counts_by_bank" => {
            to_json(state.services().await.get_wrong_book_counts().await?)
        }
        "wrong_book_get_items" => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            let page = arg_optional::<u32>(args, "page")?.unwrap_or(1).max(1);
            let page_size = arg_optional::<u32>(args, "pageSize")?
                .unwrap_or(20)
                .clamp(1, 1000);
            let offset = (page - 1) * page_size;
            let (data, total) = state
                .services()
                .await
                .get_wrong_book_items(bank_id, offset, page_size)
                .await?;
            to_json(PaginatedWrongBookItems {
                data,
                total,
                page,
                page_size,
                total_pages: total_pages(total, page_size),
            })
        }
        "wrong_book_get_random_questions" => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(
                state
                    .services()
                    .await
                    .get_wrong_book_random(bank_id, limit)
                    .await?,
            )
        }
        "wrong_book_update_from_practice" => {
            let results: Vec<WrongBookPracticeResult> = arg_required(args, "results")?;
            let threshold = arg_optional::<i64>(args, "threshold")?;
            state
                .services()
                .await
                .update_wrong_book_from_practice(&results, threshold)
                .await?;
            to_json(SuccessResult::ok())
        }
        "wrong_book_remove_item" => {
            let question_id: i64 = arg_required(args, "questionId")?;
            state
                .services()
                .await
                .remove_wrong_book_item(question_id)
                .await?;
            to_json(SuccessResult::ok())
        }
        "wrong_book_clear" => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            state.services().await.clear_wrong_book(bank_id).await?;
            to_json(SuccessResult::ok())
        }
        "review_get_due_queue" => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(
                state
                    .services()
                    .await
                    .get_due_review_queue(bank_id, limit)
                    .await?,
            )
        }
        "review_submit_rating" => {
            let question_id: i64 = arg_required(args, "questionId")?;
            let rating: FsrsRating = arg_required(args, "rating")?;
            to_json(
                state
                    .services()
                    .await
                    .submit_review_rating(question_id, rating)
                    .await?,
            )
        }
        "review_get_forecast" => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            let days = arg_optional::<u32>(args, "days")?;
            to_json(
                state
                    .services()
                    .await
                    .get_review_forecast(bank_id, days)
                    .await?,
            )
        }
        "review_optimize_parameters" => {
            to_json(state.services().await.optimize_fsrs_parameters().await?)
        }
        "knowledge_point_list" => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            to_json(
                state
                    .services()
                    .await
                    .list_knowledge_points(bank_id)
                    .await?,
            )
        }
        "knowledge_point_create" => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let name: String = arg_required(args, "name")?;
            let parent_id = arg_optional::<i64>(args, "parentId")?;
            to_json(
                state
                    .services()
                    .await
                    .create_knowledge_point(bank_id, name, parent_id)
                    .await?,
            )
        }
        "knowledge_point_delete" => {
            let id: i64 = arg_required(args, "id")?;
            state.services().await.delete_knowledge_point(id).await?;
            to_json(SuccessResult::ok())
        }
        "knowledge_point_link_question" => {
            let question_id: i64 = arg_required(args, "questionId")?;
            let kp_ids: Vec<i64> = arg_required(args, "kpIds")?;
            state
                .services()
                .await
                .link_question_knowledge_points(question_id, kp_ids)
                .await?;
            to_json(SuccessResult::ok())
        }
        "knowledge_point_get_mastery" => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            to_json(
                state
                    .services()
                    .await
                    .get_knowledge_mastery(bank_id)
                    .await?,
            )
        }
        "knowledge_point_rename" => {
            let id: i64 = arg_required(args, "id")?;
            let name: String = arg_required(args, "name")?;
            to_json(
                state
                    .services()
                    .await
                    .rename_knowledge_point(id, name)
                    .await?,
            )
        }
        "knowledge_point_merge" => {
            let source_id: i64 = arg_required(args, "sourceId")?;
            let target_id: i64 = arg_required(args, "targetId")?;
            to_json(
                state
                    .services()
                    .await
                    .merge_knowledge_points(source_id, target_id)
                    .await?,
            )
        }
        "knowledge_point_list_question_links" => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            to_json(
                state
                    .services()
                    .await
                    .list_bank_question_knowledge_links(bank_id)
                    .await?,
            )
        }
        "knowledge_point_get_bank_overview" => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            to_json(
                state
                    .services()
                    .await
                    .get_bank_knowledge_overview(bank_id)
                    .await?,
            )
        }
        "knowledge_point_auto_classify_local" => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let force_rebuild = arg_optional::<bool>(args, "forceRebuild")?.unwrap_or(false);
            to_json(
                state
                    .services()
                    .await
                    .auto_classify_bank_local(bank_id, force_rebuild)
                    .await?,
            )
        }
        "knowledge_point_apply_ai_taxonomy" => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let assignments: Vec<qp_domain::AutoKnowledgeAssignment> =
                arg_required(args, "assignments")?;
            let replace_auto = arg_optional::<bool>(args, "replaceAuto")?.unwrap_or(true);
            to_json(
                state
                    .services()
                    .await
                    .apply_ai_knowledge_taxonomy(bank_id, assignments, replace_auto)
                    .await?,
            )
        }
        "settings_get_auto_knowledge_ai_enabled" => to_json(
            state
                .services()
                .await
                .get_auto_knowledge_ai_enabled()
                .await?,
        ),
        "settings_set_auto_knowledge_ai_enabled" => {
            let enabled: bool = arg_required(args, "enabled")?;
            to_json(
                state
                    .services()
                    .await
                    .set_auto_knowledge_ai_enabled(enabled)
                    .await?,
            )
        }

        // ==================== AI、文档摄取、排版、语义模型与 MCP ====================
        "ai_parse_questions" => {
            let content: String = arg_required(args, "content")?;
            ai_cmd::parse_questions_with_state(state, content).await
        }
        "ai_parse_questions_from_images" => {
            let images: Vec<ai::AiImageInput> = arg_required(args, "images")?;
            let extra_text = arg_optional::<String>(args, "extraText")?;
            ai_cmd::parse_questions_from_images_with_state(state, images, extra_text).await
        }
        "ai_grade_answer" => {
            let input: ai::AiGradeAnswerInput = arg_required(args, "input")?;
            to_json(ai_cmd::grade_answer_with_state(state, input).await?)
        }
        "ai_chat" => {
            let messages: Vec<ai::AiMessage> = arg_required(args, "messages")?;
            let prompt_id = arg_optional::<i64>(args, "promptId")?;
            let context_options = arg_optional::<AiChatContextOptions>(args, "contextOptions")?;
            ai_cmd::chat_with_state(state, messages, prompt_id, context_options).await
        }
        "ai_import_questions_direct" => {
            let content: String = arg_required(args, "content")?;
            let bank_id: i64 = arg_required(args, "bankId")?;
            to_json(ai_cmd::import_questions_direct_with_state(state, content, bank_id).await?)
        }
        "ai_get_runtime_target" => to_json(get_runtime_target_with_state(state).await?),
        "ai_prepare_chat_context" => {
            let messages: Vec<ai::AiMessage> = arg_required(args, "messages")?;
            let prompt_id = arg_optional::<i64>(args, "promptId")?;
            let context_options = arg_optional::<AiChatContextOptions>(args, "contextOptions")?;
            to_json(
                prepare_chat_context_with_state(state, messages, prompt_id, context_options)
                    .await?,
            )
        }
        "ai_proxy_abort" => {
            let request_id: String = arg_required(args, "requestId")?;
            to_json(state.abort_ai_proxy_request(request_id.trim()))
        }
        "ai_tool_get_questions_by_ids" => {
            let ids: Vec<i64> = arg_required(args, "ids")?;
            to_json(ai_tools::get_questions_by_ids_with_state(state, ids).await?)
        }
        "ai_tool_search_questions" => {
            let query: String = arg_required(args, "query")?;
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(ai_tools::search_questions_with_state(state, query, bank_id, limit).await?)
        }
        "ai_tool_list_bank_questions" => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            let only_without_analysis = arg_optional::<bool>(args, "onlyWithoutAnalysis")?;
            let question_type = arg_optional::<String>(args, "questionType")?;
            let page = arg_optional::<u32>(args, "page")?;
            let page_size = arg_optional::<u32>(args, "pageSize")?;
            to_json(
                ai_tools::list_bank_questions_with_state(
                    state,
                    bank_id,
                    only_without_analysis,
                    question_type,
                    page,
                    page_size,
                )
                .await?,
            )
        }
        "ai_tool_get_bank_outline" => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let only_without_analysis = arg_optional::<bool>(args, "onlyWithoutAnalysis")?;
            let question_type = arg_optional::<String>(args, "questionType")?;
            let page = arg_optional::<u32>(args, "page")?;
            let page_size = arg_optional::<u32>(args, "pageSize")?;
            to_json(
                ai_tools::get_bank_outline_with_state(
                    state,
                    bank_id,
                    only_without_analysis,
                    question_type,
                    page,
                    page_size,
                )
                .await?,
            )
        }
        "ai_tool_get_wrong_book_and_weakness" => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(ai_tools::get_wrong_book_and_weakness_with_state(state, bank_id, limit).await?)
        }
        "document_extract_bytes" => {
            let file_name: String = arg_required(args, "fileName")?;
            let data_base64: String = arg_required(args, "dataBase64")?;
            to_json(ingest::document_extract_bytes(file_name, data_base64).await?)
        }
        "typeset_preview_bank" => {
            let options: TypesetExportOptions = arg_required(args, "options")?;
            to_json(typeset::preview_bank_with_state(state, options).await?)
        }
        "semantic_model_get_status" => {
            to_json(semantic_model::build_status_with_state(state).await)
        }
        "semantic_model_abort_download" => to_json(state.abort_semantic_download()),
        "semantic_model_set_backend" => {
            let backend: String = arg_required(args, "backend")?;
            to_json(semantic_model::set_backend_with_state(state, backend).await?)
        }
        "semantic_model_delete" => to_json(semantic_model::delete_model_with_state(state).await?),
        "mcp_get_status" => to_json(state.mcp_status().await),
        "mcp_start" => {
            let port = arg_optional::<u16>(args, "port")?;
            to_json(state.mcp_start(port).await?)
        }
        "mcp_stop" => to_json(state.mcp_stop().await),
        "mcp_rotate_token" => to_json(state.mcp_rotate_token().await),

        // ==================== 本地题目图片媒体库 ====================
        "media_save_image_base64" => {
            let base64_data: String = arg_required(args, "base64Data")?;
            let media_dir = state.media_dir();
            let saved = tokio::task::spawn_blocking(move || {
                let bytes = media::decode_base64_image_payload(&base64_data)?;
                media::save_image_bytes(&media_dir, &bytes)
            })
            .await
            .map_err(|e| AppError::config(format!("保存题目图片任务失败: {e}")))??;
            to_json(saved)
        }

        // ==================== 网页采集伴随窗口（仅 Tauri 桌面原生可用） ====================
        "web_collector_open"
        | "web_collector_navigate"
        | "web_collector_nav_action"
        | "web_collector_extract"
        | "web_collector_list_pta_problem_sets"
        | "web_collector_clear_session"
        | "web_collector_close" => Err(AppError::config(
            "学习通网页采集窗口依赖 Tauri 原生 WebView2，请在桌面端运行（开发态可使用 pnpm run tauri:dev:lite）",
        )),

        // ==================== 原生窗口 / 对话框命令在浏览器桥中的平滑处理 ====================
        "csv_select_file" | "toml_select_file" | "ingest_select_file" => Ok(Value::Null),
        "csv_download_template" | "csv_export" | "typeset_export_bank" | "anki_export_apkg" => {
            to_json(FileSaveResult {
                success: false,
                cancelled: Some(true),
                file_path: None,
                count: None,
            })
        }
        "app_check_update" => Ok(json!({
            "hasUpdate": false,
            "currentVersion": format!("{} (dev-bridge)", env!("CARGO_PKG_VERSION")),
            "latestVersion": env!("CARGO_PKG_VERSION"),
            "releaseName": format!("v{}", env!("CARGO_PKG_VERSION")),
            "releaseNotes": "",
            "publishedAt": null,
            "htmlUrl": "https://github.com/Congmoow/QuestPilot/releases",
            "assetName": null,
            "assetUrl": null,
            "assetSize": null,
            "canDirectInstall": false
        })),
        "app_open_release_page" => Ok(Value::Null),
        "get_file_icon" => Ok(Value::String(String::new())),
        other => Err(AppError::config(format!(
            "开发态 HTTP 桥暂不支持桌面原生命令: {other}（如需完整原生文件弹窗请使用 Tauri 桌面窗口）"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;

    use tokio::net::TcpListener;

    use super::*;

    async fn spawn_test_bridge() -> (SocketAddr, tempfile::TempDir) {
        let dir = tempfile::tempdir().expect("创建临时测试目录失败");
        let db_path = dir.path().join("bridge-test.db");
        let state = Arc::new(
            AppState::initialize(db_path, &[])
                .await
                .expect("初始化测试 AppState 失败"),
        );
        let app = build_router(state);
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("绑定测试回环端口失败");
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        (addr, dir)
    }

    #[tokio::test]
    async fn dev_bridge_enforces_csrf_guard_and_runs_real_sqlite_roundtrip() {
        let (addr, _dir) = spawn_test_bridge().await;
        let client = reqwest::Client::new();
        let base = format!("http://{addr}");

        // 1. /health 探活
        let health: Value = client
            .get(format!("{base}/health"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(health["ok"], json!(true));
        assert_eq!(health["mode"], json!("dev-bridge"));

        // 2. 缺少自定义头应被 403 拦截
        let missing_header = client
            .post(format!("{base}/invoke"))
            .json(&json!({ "cmd": "question_bank_get_all", "args": {} }))
            .send()
            .await
            .unwrap();
        assert_eq!(missing_header.status(), reqwest::StatusCode::FORBIDDEN);

        // 3. 外部 Origin 应被 403 拦截
        let foreign_origin = client
            .post(format!("{base}/invoke"))
            .header(DEV_BRIDGE_HEADER, "1")
            .header("origin", "https://evil.example")
            .json(&json!({ "cmd": "question_bank_get_all", "args": {} }))
            .send()
            .await
            .unwrap();
        assert_eq!(foreign_origin.status(), reqwest::StatusCode::FORBIDDEN);

        // 4. 建立 SSE 实时事件监听，再执行真实 SQLite 建库 + 建题 + 分页查询 + 排版预览
        let mut sse_resp = client
            .get(format!("{base}/events"))
            .header("origin", "http://127.0.0.1:5173")
            .send()
            .await
            .unwrap();
        assert_eq!(sse_resp.status(), reqwest::StatusCode::OK);

        let bank: Value = client
            .post(format!("{base}/invoke"))
            .header(DEV_BRIDGE_HEADER, "1")
            .header("origin", "http://127.0.0.1:5173")
            .json(&json!({
                "cmd": "question_bank_create",
                "args": { "data": { "name": "HTTP桥实测题库", "description": "真实 SQLite" } }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let bank_id = bank["id"].as_i64().expect("应返回新建题库 id");
        assert_eq!(bank["name"], json!("HTTP桥实测题库"));

        // 验证 SSE 收到真实 SQLite 提交广播的 db-changed 事件
        let first_chunk = tokio::time::timeout(Duration::from_secs(3), sse_resp.chunk())
            .await
            .expect("等待 SSE 变更事件超时")
            .unwrap()
            .unwrap();
        let sse_text = String::from_utf8_lossy(&first_chunk);
        assert!(
            sse_text.contains("event: db-changed") && sse_text.contains("banks"),
            "unexpected SSE payload: {sse_text}"
        );

        let created_q: Value = client
            .post(format!("{base}/invoke"))
            .header(DEV_BRIDGE_HEADER, "1")
            .json(&json!({
                "cmd": "question_create",
                "args": {
                    "bankId": bank_id,
                    "data": {
                        "type": "boolean",
                        "content": "axum 本地 HTTP 桥直接读写 SQLite。",
                        "answer": "正确",
                        "analysis": "端到端集成测试验证"
                    }
                }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let q_id = created_q["id"].as_i64().unwrap();

        let page: Value = client
            .post(format!("{base}/invoke"))
            .header(DEV_BRIDGE_HEADER, "1")
            .json(&json!({
                "cmd": "question_get_by_bank_id",
                "args": { "bankId": bank_id, "page": 1, "pageSize": 20, "questionType": null }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(page["total"], json!(1));
        assert_eq!(page["data"][0]["id"], json!(q_id));

        let preview: Value = client
            .post(format!("{base}/invoke"))
            .header(DEV_BRIDGE_HEADER, "1")
            .json(&json!({
                "cmd": "typeset_preview_bank",
                "args": {
                    "options": {
                        "bankId": bank_id,
                        "title": "桥接排版测试卷",
                        "subtitle": null,
                        "template": "a4Standard",
                        "answerMode": "inlineRedAnalysis",
                        "showSealingLine": false,
                        "format": "pdf",
                        "questionIds": null
                    }
                }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(preview["questionCount"], json!(1));
        assert!(
            preview["htmlDocument"]
                .as_str()
                .unwrap_or_default()
                .contains("桥接排版测试卷")
        );
    }

    #[tokio::test]
    async fn dev_bridge_serves_saved_question_media_and_rejects_traversal() {
        let (addr, _dir) = spawn_test_bridge().await;
        let base = format!("http://{addr}");
        let client = reqwest::Client::new();

        // 1x1 透明 PNG
        let tiny_png_b64 = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNgAAAAAgAB4iG8MwAAAABJRU5ErkJggg==";
        let saved: Value = client
            .post(format!("{base}/invoke"))
            .header(DEV_BRIDGE_HEADER, "1")
            .json(&json!({
                "cmd": "media_save_image_base64",
                "args": { "base64Data": tiny_png_b64 }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let filename = saved["filename"].as_str().unwrap();
        assert!(saved["uri"].as_str().unwrap().starts_with("qp-media://"));

        let media_resp = client
            .get(format!("{base}/media/{filename}"))
            .send()
            .await
            .unwrap();
        assert_eq!(media_resp.status(), reqwest::StatusCode::OK);
        assert_eq!(
            media_resp
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok()),
            Some("image/png")
        );
        assert!(!media_resp.bytes().await.unwrap().is_empty());

        // 非法文件名必须返回 400
        let bad_resp = client
            .get(format!("{base}/media/not-a-valid-hash.svg"))
            .send()
            .await
            .unwrap();
        assert_eq!(bad_resp.status(), reqwest::StatusCode::BAD_REQUEST);

        // 网页采集窗命令在浏览器桥返回清晰桌面引导错误
        let wc_resp = client
            .post(format!("{base}/invoke"))
            .header(DEV_BRIDGE_HEADER, "1")
            .json(&json!({ "cmd": "web_collector_open", "args": {} }))
            .send()
            .await
            .unwrap();
        assert_eq!(wc_resp.status(), reqwest::StatusCode::BAD_REQUEST);
        let wc_body: Value = wc_resp.json().await.unwrap();
        assert!(
            wc_body["message"]
                .as_str()
                .unwrap_or_default()
                .contains("tauri:dev:lite")
        );
    }

    #[tokio::test]
    async fn dev_bridge_accounts_for_every_registered_tauri_command() {
        // 由专用路由或仅桌面原生处理的显式清单；任何新增 Tauri 命令必须加入 dispatch_command 或显式登记于此
        const DEDICATED_OR_DESKTOP_ONLY: &[&str] = &[
            "ai_proxy_stream", // 专用 SSE 路由 `/stream/ai-proxy`
            "csv_parse_file",
            "toml_parse_file",
            "read_text_file",
            "read_image_data_url",
            "semantic_model_download",
            "ingest_parse_file",
            "document_extract_file",
            "app_download_and_install_update",
        ];

        let dir = tempfile::tempdir().expect("创建临时测试目录失败");
        let state = Arc::new(
            AppState::initialize(dir.path().join("parity.db"), &[])
                .await
                .expect("初始化 AppState 失败"),
        );

        let mut unaccounted = Vec::new();
        for &cmd in crate::REGISTERED_COMMAND_NAMES {
            if DEDICATED_OR_DESKTOP_ONLY.contains(&cmd) {
                continue;
            }
            // 以空参数探测是否落入兜底 `other =>` 分支；业务参数报错均说明分支已显式匹配
            let res = dispatch_command(&state, cmd, &json!({})).await;
            if let Err(err) = res
                && err.message.contains("开发态 HTTP 桥暂不支持桌面原生命令:")
            {
                unaccounted.push(cmd);
            }
        }

        assert!(
            unaccounted.is_empty(),
            "以下已注册 Tauri 命令未在 dev_bridge::dispatch_command 中覆盖且未显式登记为桌面专用: {:?}",
            unaccounted
        );
    }
}
