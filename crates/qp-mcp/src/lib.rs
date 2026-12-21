//! QuestPilot 本地只读 MCP（Model Context Protocol）JSON-RPC 2.0 HTTP 服务器。
//!
//! 安全边界：
//! 1. 仅绑定 `127.0.0.1` 回环地址，绝不监听外网接口；
//! 2. 默认关闭，需用户主动在设置页开启；
//! 3. 所有 `POST /mcp` 请求强制校验 `Authorization: Bearer <token>`（常量时间比对）；
//! 4. 仅暴露只读工具（`list_banks`、`search_questions`、`get_due_reviews`、`get_wrong_book`、`get_knowledge_mastery`），禁止写删库。

use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use qp_app::AppServices;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex, RwLock, oneshot};
use uuid::Uuid;

pub const DEFAULT_MCP_PORT: u16 = 38421;
const MAX_REQUEST_BODY_BYTES: usize = 512 * 1024;
const MAX_HEADER_BYTES: usize = 16 * 1024;

pub type ServicesProvider =
    Arc<dyn Fn() -> Pin<Box<dyn Future<Output = AppServices> + Send>> + Send + Sync>;

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct McpServerStatus {
    pub running: bool,
    pub port: u16,
    pub endpoint: String,
    pub token: String,
    pub request_count: u32,
}

struct RunningServer {
    port: u16,
    shutdown_tx: oneshot::Sender<()>,
    task: tokio::task::JoinHandle<()>,
}

/// 线程安全的本地 MCP 服务生命周期管理器。
pub struct LocalMcpManager {
    token: Arc<RwLock<String>>,
    request_count: Arc<AtomicU64>,
    running: Mutex<Option<RunningServer>>,
}

impl Default for LocalMcpManager {
    fn default() -> Self {
        Self::new()
    }
}

impl LocalMcpManager {
    pub fn new() -> Self {
        Self {
            token: Arc::new(RwLock::new(generate_bearer_token())),
            request_count: Arc::new(AtomicU64::new(0)),
            running: Mutex::new(None),
        }
    }

    pub async fn status(&self) -> McpServerStatus {
        let guard = self.running.lock().await;
        let token = self.token.read().await.clone();
        let count = self
            .request_count
            .load(Ordering::Relaxed)
            .min(u64::from(u32::MAX)) as u32;
        match guard.as_ref() {
            Some(active) => McpServerStatus {
                running: true,
                port: active.port,
                endpoint: format!("http://127.0.0.1:{}/mcp", active.port),
                token,
                request_count: count,
            },
            None => McpServerStatus {
                running: false,
                port: DEFAULT_MCP_PORT,
                endpoint: format!("http://127.0.0.1:{DEFAULT_MCP_PORT}/mcp"),
                token,
                request_count: count,
            },
        }
    }

    pub async fn rotate_token(&self) -> McpServerStatus {
        let next = generate_bearer_token();
        *self.token.write().await = next;
        self.status().await
    }

    pub async fn start(
        &self,
        requested_port: Option<u16>,
        provider: ServicesProvider,
    ) -> Result<McpServerStatus, String> {
        let mut guard = self.running.lock().await;
        if guard.is_some() {
            drop(guard);
            return Ok(self.status().await);
        }

        let port = requested_port.unwrap_or(DEFAULT_MCP_PORT);
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let listener = TcpListener::bind(addr)
            .await
            .map_err(|e| format!("绑定本地回环端口 127.0.0.1:{port} 失败: {e}"))?;
        let bound_port = listener
            .local_addr()
            .map_err(|e| format!("读取本地监听端口失败: {e}"))?
            .port();

        let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
        let token_ref = self.token.clone();
        let counter_ref = self.request_count.clone();

        let task = tokio::spawn(async move {
            tracing::info!(port = bound_port, "QuestPilot 本地只读 MCP 服务已启动");
            loop {
                tokio::select! {
                    _ = &mut shutdown_rx => {
                        tracing::info!(port = bound_port, "QuestPilot 本地 MCP 服务收到停机信号");
                        break;
                    }
                    accept_res = listener.accept() => {
                        let Ok((stream, _peer)) = accept_res else {
                            continue;
                        };
                        let token_clone = token_ref.clone();
                        let counter_clone = counter_ref.clone();
                        let provider_clone = provider.clone();

                        tokio::spawn(async move {
                            let _ = tokio::time::timeout(
                                Duration::from_secs(15),
                                handle_connection(stream, token_clone, counter_clone, provider_clone),
                            )
                            .await;
                        });
                    }
                }
            }
        });

        *guard = Some(RunningServer {
            port: bound_port,
            shutdown_tx,
            task,
        });
        drop(guard);
        Ok(self.status().await)
    }

    pub async fn stop(&self) -> McpServerStatus {
        let mut guard = self.running.lock().await;
        if let Some(mut active) = guard.take() {
            let _ = active.shutdown_tx.send(());
            if tokio::time::timeout(Duration::from_secs(3), &mut active.task)
                .await
                .is_err()
            {
                active.task.abort();
                let _ = active.task.await;
            }
        }
        drop(guard);
        self.status().await
    }
}

fn generate_bearer_token() -> String {
    format!("qp_{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

async fn write_json_response(
    stream: &mut TcpStream,
    status_line: &str,
    value: Value,
) -> std::io::Result<()> {
    let body = serde_json::to_vec(&value).unwrap_or_else(|_| b"{}".to_vec());
    let header = format!(
        "HTTP/1.1 {status_line}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes()).await?;
    stream.write_all(&body).await?;
    stream.flush().await
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

async fn handle_connection(
    mut stream: TcpStream,
    expected_token: Arc<RwLock<String>>,
    counter: Arc<AtomicU64>,
    provider: ServicesProvider,
) {
    let mut buf = Vec::<u8>::with_capacity(4096);
    let mut chunk = [0_u8; 4096];

    let header_end = loop {
        match stream.read(&mut chunk).await {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if let Some(pos) = find_header_end(&buf) {
                    break pos;
                }
                if buf.len() > MAX_HEADER_BYTES {
                    let _ = write_json_response(
                        &mut stream,
                        "431 Request Header Fields Too Large",
                        json!({ "error": "headers_too_large" }),
                    )
                    .await;
                    return;
                }
            }
        }
    };

    let header_text = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = header_text.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    let mut content_length: usize = 0;
    let mut auth_header = String::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim();
            if key == "content-length" {
                content_length = val.parse::<usize>().unwrap_or(0);
            } else if key == "authorization" {
                auth_header = val.to_string();
            }
        }
    }

    if path != "/mcp" {
        let _ = write_json_response(
            &mut stream,
            "404 Not Found",
            json!({ "error": "not_found", "hint": "POST /mcp with Bearer token" }),
        )
        .await;
        return;
    }

    if method != "POST" {
        let _ = write_json_response(
            &mut stream,
            "405 Method Not Allowed",
            json!({ "error": "method_not_allowed" }),
        )
        .await;
        return;
    }

    let supplied = auth_header.strip_prefix("Bearer ").unwrap_or("");
    let current_token = expected_token.read().await.clone();
    if !constant_time_eq(supplied.as_bytes(), current_token.as_bytes()) {
        let _ = write_json_response(
            &mut stream,
            "401 Unauthorized",
            json!({ "error": "unauthorized" }),
        )
        .await;
        return;
    }

    if content_length > MAX_REQUEST_BODY_BYTES {
        let _ = write_json_response(
            &mut stream,
            "413 Payload Too Large",
            json!({ "error": "payload_too_large" }),
        )
        .await;
        return;
    }

    let body_start = header_end + 4;
    let total_needed = body_start + content_length;
    while buf.len() < total_needed {
        match stream.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }

    let body_slice = if buf.len() >= total_needed {
        &buf[body_start..total_needed]
    } else {
        &buf[body_start..]
    };

    let payload: Value = match serde_json::from_slice(body_slice) {
        Ok(v) => v,
        Err(err) => {
            let _ = write_json_response(
                &mut stream,
                "200 OK",
                json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {err}") }
                }),
            )
            .await;
            return;
        }
    };

    counter.fetch_add(1, Ordering::Relaxed);
    let id = payload.get("id").cloned().unwrap_or(Value::Null);
    let rpc_method = payload
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let params = payload.get("params").cloned().unwrap_or_else(|| json!({}));

    let response = dispatch_jsonrpc(id, rpc_method, params, provider).await;
    let _ = write_json_response(&mut stream, "200 OK", response).await;
}

type ToolFuture<'a> = Pin<Box<dyn Future<Output = Result<Value, String>> + Send + 'a>>;
type ToolExecutor = for<'a> fn(&'a AppServices, &'a Value) -> ToolFuture<'a>;

/// 只读 MCP 工具单源注册表条目（同时驱动 `tools/list` 元数据与 `tools/call` 分派）。
struct McpToolSpec {
    name: &'static str,
    description: &'static str,
    input_schema: fn() -> Value,
    execute: ToolExecutor,
}

fn tool_arg_bank_id(args: &Value) -> Option<i64> {
    args.get("bankId").and_then(Value::as_i64)
}

fn tool_arg_limit(args: &Value) -> Option<u32> {
    args.get("limit")
        .and_then(Value::as_u64)
        .map(|v| v.min(100) as u32)
}

fn schema_list_banks() -> Value {
    json!({ "type": "object", "properties": {} })
}

fn exec_list_banks<'a>(
    app: &'a AppServices,
    _args: &'a Value,
) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send + 'a>> {
    Box::pin(async move {
        let banks = app.list_banks().await.map_err(|e| e.message)?;
        Ok(json!({ "banks": banks }))
    })
}

fn schema_search_questions() -> Value {
    json!({
        "type": "object",
        "properties": {
            "query": { "type": "string", "description": "搜索关键词或自然语言问题" },
            "bankId": { "type": "integer", "description": "可选题库 ID" },
            "limit": { "type": "integer", "description": "返回数量上限，默认 10" }
        },
        "required": ["query"]
    })
}

fn exec_search_questions<'a>(
    app: &'a AppServices,
    args: &'a Value,
) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send + 'a>> {
    Box::pin(async move {
        let query = args
            .get("query")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        if query.is_empty() {
            return Err("参数 query 不能为空".into());
        }
        let hits = app
            .search_questions_hybrid(tool_arg_bank_id(args), query, tool_arg_limit(args))
            .await
            .map_err(|e| e.message)?;
        Ok(json!({ "results": hits }))
    })
}

fn schema_bank_limit() -> Value {
    json!({
        "type": "object",
        "properties": {
            "bankId": { "type": "integer" },
            "limit": { "type": "integer" }
        }
    })
}

fn exec_get_due_reviews<'a>(
    app: &'a AppServices,
    args: &'a Value,
) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send + 'a>> {
    Box::pin(async move {
        let items = app
            .get_due_review_queue(tool_arg_bank_id(args), tool_arg_limit(args))
            .await
            .map_err(|e| e.message)?;
        Ok(json!({ "dueReviews": items }))
    })
}

fn exec_get_wrong_book<'a>(
    app: &'a AppServices,
    args: &'a Value,
) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send + 'a>> {
    Box::pin(async move {
        let (items, total) = app
            .get_wrong_book_items(
                tool_arg_bank_id(args),
                0,
                tool_arg_limit(args).unwrap_or(20),
            )
            .await
            .map_err(|e| e.message)?;
        Ok(json!({ "total": total, "items": items }))
    })
}

fn schema_bank_only() -> Value {
    json!({
        "type": "object",
        "properties": {
            "bankId": { "type": "integer" }
        }
    })
}

fn exec_get_knowledge_mastery<'a>(
    app: &'a AppServices,
    args: &'a Value,
) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send + 'a>> {
    Box::pin(async move {
        let mastery = app
            .get_knowledge_mastery(tool_arg_bank_id(args))
            .await
            .map_err(|e| e.message)?;
        Ok(json!({ "mastery": mastery }))
    })
}

const MCP_TOOLS: &[McpToolSpec] = &[
    McpToolSpec {
        name: "list_banks",
        description: "列出本地 QuestPilot 全部题库及题目数量（只读）",
        input_schema: schema_list_banks,
        execute: exec_list_banks,
    },
    McpToolSpec {
        name: "search_questions",
        description: "使用本地语义向量与全文索引检索题目（只读）",
        input_schema: schema_search_questions,
        execute: exec_search_questions,
    },
    McpToolSpec {
        name: "get_due_reviews",
        description: "查询 FSRS-5 到期待复习题目队列（只读）",
        input_schema: schema_bank_limit,
        execute: exec_get_due_reviews,
    },
    McpToolSpec {
        name: "get_wrong_book",
        description: "分页查询错题本条目（只读）",
        input_schema: schema_bank_limit,
        execute: exec_get_wrong_book,
    },
    McpToolSpec {
        name: "get_knowledge_mastery",
        description: "查询知识点 BKT 掌握度分布（只读）",
        input_schema: schema_bank_only,
        execute: exec_get_knowledge_mastery,
    },
];

async fn dispatch_jsonrpc(
    id: Value,
    method: &str,
    params: Value,
    provider: ServicesProvider,
) -> Value {
    match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": "2024-11-05",
                "capabilities": { "tools": {} },
                "serverInfo": {
                    "name": "questpilot-local-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }
        }),
        "tools/list" => {
            let tools: Vec<Value> = MCP_TOOLS
                .iter()
                .map(|spec| {
                    json!({
                        "name": spec.name,
                        "description": spec.description,
                        "inputSchema": (spec.input_schema)()
                    })
                })
                .collect();
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": { "tools": tools }
            })
        }
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let app = (provider)().await;
            match execute_tool(&app, name, &args).await {
                Ok(data) => {
                    let text = serde_json::to_string_pretty(&data).unwrap_or_default();
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": text }]
                        }
                    })
                }
                Err(err) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32000, "message": err }
                }),
            }
        }
        _ => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32601, "message": format!("Method not found: {method}") }
        }),
    }
}

async fn execute_tool(app: &AppServices, name: &str, args: &Value) -> Result<Value, String> {
    let Some(spec) = MCP_TOOLS.iter().find(|t| t.name == name) else {
        return Err(format!("未知的只读 MCP 工具: {name}"));
    };
    (spec.execute)(app, args).await
}

#[cfg(test)]
mod tests {
    use qp_domain::{CreateQuestionBankInput, CreateQuestionInput};
    use qp_store::{InMemorySecretStore, SqliteStore};

    use super::*;

    async fn send_raw_http(port: u16, auth_header: Option<&str>, body: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let mut req = format!(
            "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
            body.len()
        );
        if let Some(auth) = auth_header {
            req.push_str(&format!("Authorization: {auth}\r\n"));
        }
        req.push_str("\r\n");
        req.push_str(body);
        stream.write_all(req.as_bytes()).await.unwrap();

        let mut resp = String::new();
        stream.read_to_string(&mut resp).await.unwrap();
        let status_code = resp
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(0);
        let body_part = resp
            .split_once("\r\n\r\n")
            .map(|(_, b)| b.to_string())
            .unwrap_or_default();
        (status_code, body_part)
    }

    #[tokio::test]
    async fn local_mcp_enforces_bearer_auth_and_serves_readonly_tools() {
        let store = Arc::new(SqliteStore::open_in_memory().await.unwrap());
        let secrets = Arc::new(InMemorySecretStore::default());
        let app = AppServices::from_ports(store.ports(), secrets.clone());
        let bank = app
            .create_bank(CreateQuestionBankInput {
                name: "MCP 测试题库".into(),
                description: None,
            })
            .await
            .unwrap();
        app.create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: "MCP 协议基于 JSON-RPC 2.0 进行工具通信".into(),
                options: None,
                answer: "正确".into(),
                analysis: None,
            },
        )
        .await
        .unwrap();

        let provider: ServicesProvider = Arc::new(move || {
            let s = store.clone();
            let sec = secrets.clone();
            Box::pin(async move { AppServices::from_ports(s.ports(), sec) })
        });

        let manager = LocalMcpManager::new();
        let status = manager.start(Some(0), provider).await.unwrap();
        assert!(status.running);
        assert!(status.port > 0);

        // 1. 无 Token 或错误 Token 必须返回 401
        let (code_unauth, _) = send_raw_http(
            status.port,
            None,
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
        )
        .await;
        assert_eq!(code_unauth, 401);

        let (code_bad, _) = send_raw_http(
            status.port,
            Some("Bearer wrong_token"),
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
        )
        .await;
        assert_eq!(code_bad, 401);

        // 2. 携带合法 Bearer Token 可正常调用 initialize / tools/list / tools/call
        let auth = format!("Bearer {}", status.token);
        let (code_init, init_body) = send_raw_http(
            status.port,
            Some(&auth),
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#,
        )
        .await;
        assert_eq!(code_init, 200);
        assert!(init_body.contains("questpilot-local-mcp"));

        let (code_list, list_body) = send_raw_http(
            status.port,
            Some(&auth),
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        )
        .await;
        assert_eq!(code_list, 200);
        assert!(list_body.contains("list_banks"));
        assert!(list_body.contains("search_questions"));

        let (code_call, call_body) = send_raw_http(
            status.port,
            Some(&auth),
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_banks","arguments":{}}}"#,
        )
        .await;
        assert_eq!(code_call, 200);
        assert!(call_body.contains("MCP 测试题库"));

        let stopped = manager.stop().await;
        assert!(!stopped.running);
        assert_eq!(stopped.request_count, 3);
    }
}
