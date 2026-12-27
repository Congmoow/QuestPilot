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
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{DefaultBodyLimit, Path as AxumPath, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use qp_domain::{AppError, ErrorCode};
use qp_store::DATABASE_FILE_NAME;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::ReceiverStream;
use url::Url;

mod dispatch;

use crate::commands::ai_proxy::{
    AiProxyStreamEvent, AiProxyStreamRequest, stream_ai_proxy_with_state,
};
use crate::commands::media;
use crate::state::AppState;
use dispatch::dispatch_command;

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
        Err(err) => app_error_response(AppError::internal(format!("读取本地媒体任务失败: {err}"))),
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

async fn send_proxy_event(
    tx: &mpsc::Sender<AiProxyStreamEvent>,
    event: AiProxyStreamEvent,
) -> Result<(), AppError> {
    tx.send(event)
        .await
        .map_err(|_| AppError::io("AI 流式接收端已断开"))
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
    tokio::spawn(async move {
        // 浏览器断开时即使上游尚未发来响应头，也应停止本次请求并注销取消句柄。
        let res = tokio::select! {
            biased;
            _ = tx.closed() => return,
            result = stream_ai_proxy_with_state(&state, body.request, |event| send_proxy_event(&tx, event)) => result,
        };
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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EventCursor {
    since_seq: Option<i64>,
}

async fn handle_db_events(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<EventCursor>,
) -> Response {
    if let Err(resp) = verify_localhost_request(&headers, false) {
        return resp;
    }

    // EventSource 重连时仍使用最初的 URL，优先采纳浏览器记录的最后一个事件序号。
    let cursor = match headers.get("last-event-id") {
        Some(raw) => raw.to_str().ok().and_then(|id| id.parse::<i64>().ok()),
        None => query.since_seq,
    };
    if cursor.is_some_and(|seq| seq < 0)
        || (headers.contains_key("last-event-id") && cursor.is_none())
    {
        return app_error_response(AppError::validation(
            ErrorCode::ValidationFailed,
            "变更游标必须是非负整数",
        ));
    }
    let feed = crate::change_feed::ChangeFeed::subscribe(&state);
    let (tx, rx) = mpsc::channel(8);
    tokio::spawn(async move {
        tokio::select! {
            _ = tx.closed() => {}
            _ = feed.resume(cursor, |batch| async { tx.send(batch).await.is_ok() }) => {}
        }
    });
    let stream = ReceiverStream::new(rx).map(|batch| {
        Event::default()
            .event("db-changed")
            .id(batch.latest_seq.to_string())
            .json_data(batch)
    });

    Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
        .into_response()
}

#[cfg(test)]
mod tests {
    use std::net::SocketAddr;

    use tokio::net::TcpListener;

    use super::*;

    #[tokio::test]
    async fn dev_bridge_ai_stream_waits_for_slow_consumers_and_reports_disconnect() {
        let (tx, mut rx) = mpsc::channel(1);
        let task = tokio::spawn(async move {
            for index in 0..128 {
                send_proxy_event(
                    &tx,
                    AiProxyStreamEvent::Chunk {
                        data: index.to_string(),
                    },
                )
                .await
                .unwrap();
            }
            send_proxy_event(&tx, AiProxyStreamEvent::End)
                .await
                .unwrap();
        });
        for index in 0..128 {
            tokio::task::yield_now().await;
            let event = rx.recv().await.unwrap();
            assert!(
                matches!(event, AiProxyStreamEvent::Chunk { data } if data == index.to_string())
            );
        }
        assert!(matches!(rx.recv().await, Some(AiProxyStreamEvent::End)));
        task.await.unwrap();
        let (tx, rx) = mpsc::channel(1);
        drop(rx);
        assert!(
            send_proxy_event(&tx, AiProxyStreamEvent::End)
                .await
                .is_err()
        );
    }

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
    async fn dev_bridge_sse_reconnects_at_last_event_id_and_replays_the_remaining_rows() {
        let (addr, _dir) = spawn_test_bridge().await;
        let client = reqwest::Client::new();
        let base = format!("http://{addr}");
        for name in ["事件甲", "事件乙"] {
            client
                .post(format!("{base}/invoke"))
                .header(DEV_BRIDGE_HEADER, "1")
                .json(&json!({"cmd": "question_bank_create", "args": {"data": {"name": name}}}))
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap();
        }
        let mut response = client
            .get(format!("{base}/events?sinceSeq=0"))
            .header("Last-Event-ID", "1")
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
        let block = tokio::time::timeout(Duration::from_secs(3), async {
            let mut frame = Vec::new();
            while !frame.windows(2).any(|pair| pair == b"\n\n") {
                frame.extend_from_slice(&response.chunk().await.unwrap().unwrap());
            }
            String::from_utf8(frame).unwrap()
        })
        .await
        .expect("重连后应立即补发已有变更");
        assert!(block.lines().any(|line| line == "id: 2"), "{block}");
        let payload: Value = serde_json::from_str(
            block
                .lines()
                .find_map(|line| line.strip_prefix("data: "))
                .unwrap(),
        )
        .unwrap();
        assert_eq!(payload["latestSeq"], 2);
        assert_eq!(payload["events"].as_array().unwrap().len(), 1);
        assert_eq!(payload["events"][0]["seq"], 2);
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
    async fn dev_bridge_distinguishes_unknown_commands_and_malformed_arguments() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::initialize(dir.path().join("errors.db"), &[])
            .await
            .unwrap();
        let unknown = dispatch_command(&state, "not_a_questpilot_command", &json!({}))
            .await
            .unwrap_err();
        assert_eq!(unknown.code, ErrorCode::NotFound);
        assert_eq!(app_error_response(unknown).status(), StatusCode::NOT_FOUND);
        let malformed = dispatch_command(
            &state,
            "settings_set_wrong_book_threshold",
            &json!({
                "threshold": "不应出现在错误信息中的原始值",
            }),
        )
        .await
        .unwrap_err();
        assert_eq!(malformed.code, ErrorCode::ValidationFailed);
        assert_eq!(malformed.kind, "Validation");
        assert!(malformed.message.contains("threshold"));
        assert!(!malformed.message.contains("原始值"));
        let desktop_only = dispatch_command(&state, "read_text_file", &json!({}))
            .await
            .unwrap_err();
        assert_ne!(desktop_only.code, ErrorCode::NotFound);
        assert_eq!(
            app_error_response(desktop_only).status(),
            StatusCode::BAD_REQUEST
        );
    }

    #[tokio::test]
    async fn dev_bridge_migration_uses_the_running_database_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("custom").join("bridge.db");
        let state = AppState::initialize(path.clone(), &[]).await.unwrap();
        let status = dispatch_command(&state, "migration_get_legacy_status", &json!({}))
            .await
            .unwrap();
        assert_eq!(status["targetPath"], path.to_string_lossy().as_ref());
        assert_eq!(status["targetExists"], true);
        let rejected = dispatch_command(
            &state,
            "migration_backup_and_replace_from_legacy",
            &json!({"legacyPath": path, "confirmation": ""}),
        )
        .await
        .unwrap_err();
        assert_eq!(rejected.code, ErrorCode::LegacyMigrationRejected);
        assert!(state.services().await.db_health().await.unwrap().ok);
    }

    #[tokio::test]
    async fn dev_bridge_settings_round_trip_preserves_the_desktop_contract() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::initialize(dir.path().join("settings.db"), &[])
            .await
            .unwrap();
        let saved = dispatch_command(&state, "settings_set_theme", &json!({"theme":"dark"}))
            .await
            .unwrap();
        assert!(saved.is_null());
        let loaded = dispatch_command(&state, "settings_get_theme", &json!({}))
            .await
            .unwrap();
        assert_eq!(loaded, json!("dark"));
        let invalid = dispatch_command(&state, "settings_set_theme", &json!({"theme":"purple"}))
            .await
            .unwrap_err();
        assert_eq!(invalid.code, ErrorCode::InvalidTheme);
        assert_eq!(invalid.kind, "Validation");
        assert_eq!(state.services().await.get_theme().await.unwrap(), "dark");
        let public = dispatch_command(&state, "settings_get_api_config", &json!({}))
            .await
            .unwrap();
        assert_eq!(public["apiKey"], "");
        assert_eq!(public["hasApiKey"], false);
        assert!(public["apiKeyPreview"].is_string());
    }
}
