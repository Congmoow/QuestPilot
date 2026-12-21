//! Rust 密钥安全流式代理（`ai_proxy`）与 AI SDK 上下文准备命令。
//!
//! 职责边界：
//! - 前端 Vercel AI SDK 负责流式对话、思考过程、结构化逐题流式解析（`streamText` + `Output.array`）与 Zod 校验；
//! - Rust 独占 OS 密钥链访问权：严格校验目标 Origin 与已配置 API URL 一致（防 SSRF），清除前端占位认证头并注入真实密钥；
//! - 通过 Tauri `Channel<AiProxyStreamEvent>` 逐块无损传输 Base64 原始字节流（避免多字节中文 UTF-8 被 TCP 分包截断）；
//! - 配合 `ai_proxy_abort` 将前端 `AbortSignal` 映射为真实 `reqwest` 连接取消，停止计费与后台消耗。

use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;
use std::time::Duration;

use base64::Engine;
use qp_app::{AiChatContextOptions, AiStudyContextSummary};
use qp_domain::AppError;
use reqwest::Method;
use reqwest::header::{CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use tauri::State;
use tauri::ipc::Channel;
use tokio::sync::oneshot;
use url::Url;

use crate::ai::{self, AiMessage};
use crate::state::AppState;

const DEFAULT_PROXY_TIMEOUT_SECS: u64 = 180;
const MAX_PROXY_TIMEOUT_SECS: u64 = 600;
const CONNECT_TIMEOUT_SECS: u64 = 25;

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiRuntimeTarget {
    pub provider: String,
    pub api_url: String,
    pub model_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PreparedAiChatContext {
    pub provider: String,
    pub api_url: String,
    pub model_id: String,
    pub system_prompt: String,
    pub context_summary: AiStudyContextSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiProxyStreamRequest {
    pub request_id: String,
    pub method: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    #[specta(optional)]
    pub body: Option<String>,
    #[serde(default)]
    #[specta(optional)]
    pub timeout_secs: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AiProxyStreamEvent {
    Response {
        status: u16,
        headers: BTreeMap<String, String>,
    },
    Chunk {
        data: String,
    },
    End,
    Error {
        message: String,
    },
}

pub async fn get_runtime_target_with_state(state: &AppState) -> Result<AiRuntimeTarget, AppError> {
    let config = state.services().await.get_api_config_internal().await?;
    if config.api_key.trim().is_empty() {
        return Err(AppError::ai("请先在系统设置中配置 API Key"));
    }
    let provider = ai::detect_provider(config.api_url.as_str()).to_string();
    Ok(AiRuntimeTarget {
        provider,
        api_url: config.api_url,
        model_id: ai::default_model(config.model_id.as_str()),
    })
}

/// 返回当前激活 API 配置的非敏感运行目标（不含 API Key），供前端 AI SDK 构造 Provider。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn ai_get_runtime_target(
    state: State<'_, AppState>,
) -> Result<AiRuntimeTarget, AppError> {
    get_runtime_target_with_state(state.inner()).await
}

pub async fn prepare_chat_context_with_state(
    state: &AppState,
    messages: Vec<AiMessage>,
    prompt_id: Option<i64>,
    context_options: Option<AiChatContextOptions>,
) -> Result<PreparedAiChatContext, AppError> {
    let services = state.services().await;
    let config = services.get_api_config_internal().await?;
    if config.api_key.trim().is_empty() {
        return Err(AppError::ai("请先在系统设置中配置 API Key"));
    }

    let custom_prompt = match prompt_id {
        Some(pid) => services
            .get_prompt(pid)
            .await
            .ok()
            .flatten()
            .map(|p| p.content),
        None => None,
    };

    let effective_options = context_options.unwrap_or_default();
    let latest_user_query = messages.iter().rev().find(|m| m.role == "user").map(|m| {
        let trimmed = m.content.trim();
        if !trimmed.is_empty() {
            trimmed.to_string()
        } else if let Some(first_file) = m.files.as_ref().and_then(|files| files.first()) {
            format!(
                "{} {}",
                first_file.name,
                first_file.content.chars().take(120).collect::<String>()
            )
        } else {
            String::new()
        }
    });

    let built_context = services
        .build_ai_study_context(latest_user_query.as_deref(), &effective_options)
        .await?;
    let study_prompt = (!built_context.prompt_block.trim().is_empty())
        .then_some(built_context.prompt_block.as_str());
    let system_prompt =
        ai::compose_chat_system_prompt(config.model_id.as_str(), custom_prompt, study_prompt);

    Ok(PreparedAiChatContext {
        provider: ai::detect_provider(config.api_url.as_str()).to_string(),
        api_url: config.api_url,
        model_id: ai::default_model(config.model_id.as_str()),
        system_prompt,
        context_summary: built_context.summary,
    })
}

/// 在 Rust 侧组装 Prompt 与本地题库/错题/学情上下文，返回脱敏运行目标供前端 AI SDK 流式对话使用。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, messages), err)]
pub async fn ai_prepare_chat_context(
    state: State<'_, AppState>,
    messages: Vec<AiMessage>,
    prompt_id: Option<i64>,
    context_options: Option<AiChatContextOptions>,
) -> Result<PreparedAiChatContext, AppError> {
    prepare_chat_context_with_state(state.inner(), messages, prompt_id, context_options).await
}

/// 取消指定 `request_id` 对应的流式代理连接。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn ai_proxy_abort(
    state: State<'_, AppState>,
    request_id: String,
) -> Result<bool, AppError> {
    Ok(state.abort_ai_proxy_request(request_id.trim()))
}

pub async fn stream_ai_proxy_with_state<F>(
    state: &AppState,
    request: AiProxyStreamRequest,
    emit: F,
) -> Result<(), AppError>
where
    F: FnMut(AiProxyStreamEvent),
{
    let request_id = request.request_id.trim().to_string();
    if request_id.is_empty() {
        return Err(AppError::config("代理请求缺少 requestId"));
    }

    let config = state.services().await.get_api_config_internal().await?;
    if config.api_key.trim().is_empty() {
        return Err(AppError::ai("请先在系统设置中配置 API Key"));
    }

    let provider = ai::detect_provider(config.api_url.as_str());
    let target_url = validate_proxy_target_url(request.url.as_str(), config.api_url.as_str())?;
    let method = parse_proxy_method(request.method.as_str())?;
    let headers = build_proxy_headers(provider, config.api_key.as_str(), &request.headers)?;
    let timeout_secs = request
        .timeout_secs
        .map(u64::from)
        .unwrap_or(DEFAULT_PROXY_TIMEOUT_SECS)
        .clamp(10, MAX_PROXY_TIMEOUT_SECS);

    let abort_rx = state.register_ai_proxy_abort(request_id.clone());
    struct CleanupGuard<'a> {
        state: &'a AppState,
        request_id: String,
    }
    impl Drop for CleanupGuard<'_> {
        fn drop(&mut self) {
            self.state.unregister_ai_proxy_abort(&self.request_id);
        }
    }
    let _cleanup = CleanupGuard { state, request_id };

    execute_proxy_stream(
        method,
        target_url,
        headers,
        request.body,
        timeout_secs,
        abort_rx,
        emit,
    )
    .await
}

/// 安全流式 HTTP 代理：校验目标 Origin、注入 OS 密钥链真实 API Key 并经 Tauri Channel 实时回传分片。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, request, on_event), err)]
pub async fn ai_proxy_stream(
    state: State<'_, AppState>,
    request: AiProxyStreamRequest,
    on_event: Channel<AiProxyStreamEvent>,
) -> Result<(), AppError> {
    stream_ai_proxy_with_state(state.inner(), request, |event| {
        let _ = on_event.send(event);
    })
    .await
}

fn parse_proxy_method(raw: &str) -> Result<Method, AppError> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "POST" => Ok(Method::POST),
        "GET" => Ok(Method::GET),
        other => Err(AppError::config(format!(
            "AI 安全代理仅允许 GET / POST 请求，已拒绝方法: {other}"
        ))),
    }
}

const FORBIDDEN_METADATA_HOSTS: &[&str] = &[
    "metadata.google.internal",
    "metadata.goog",
    "metadata.azure.internal",
    "metadata.internal",
    "instance-data",
];

fn reject_forbidden_ipv4(ip: std::net::Ipv4Addr) -> Result<(), AppError> {
    let octets = ip.octets();
    if octets[0] == 0 || ip.is_link_local() || ip.is_multicast() || ip.is_broadcast() {
        return Err(AppError::config(
            "安全代理拒绝访问链路本地、未指定或云元数据地址",
        ));
    }
    Ok(())
}

fn reject_forbidden_proxy_host(url: &Url) -> Result<(), AppError> {
    match url.host() {
        Some(url::Host::Ipv4(ip)) => reject_forbidden_ipv4(ip),
        Some(url::Host::Ipv6(ip)) => {
            if let Some(v4) = ip.to_ipv4_mapped() {
                return reject_forbidden_ipv4(v4);
            }
            let segs = ip.segments();
            let is_link_local = (segs[0] & 0xffc0) == 0xfe80;
            let is_ec2_metadata = segs == [0xfd00, 0x0ec2, 0, 0, 0, 0, 0, 0x0254];
            if ip.is_unspecified() || ip.is_multicast() || is_link_local || is_ec2_metadata {
                return Err(AppError::config(
                    "安全代理拒绝访问链路本地、未指定或云元数据地址",
                ));
            }
            Ok(())
        }
        Some(url::Host::Domain(domain)) => {
            let normalized = domain.trim_end_matches('.').to_ascii_lowercase();
            if FORBIDDEN_METADATA_HOSTS.contains(&normalized.as_str()) {
                return Err(AppError::config("安全代理拒绝访问云元数据主机"));
            }
            Ok(())
        }
        None => Err(AppError::config("安全代理拒绝缺少主机名的地址")),
    }
}

/// 严格校验代理目标 URL 与已配置的 API URL 同源（同协议、同主机、同端口），防止 SSRF。
pub(crate) fn validate_proxy_target_url(
    requested_url: &str,
    configured_api_url: &str,
) -> Result<Url, AppError> {
    let configured = Url::parse(configured_api_url.trim())
        .map_err(|_| AppError::config(format!("已配置的 API URL 无效: {configured_api_url}")))?;
    let mut requested = Url::parse(requested_url.trim())
        .map_err(|_| AppError::config(format!("无效的代理请求 URL: {requested_url}")))?;

    if !matches!(requested.scheme(), "http" | "https") {
        return Err(AppError::config("AI 安全代理仅允许 HTTP / HTTPS 协议"));
    }

    reject_forbidden_proxy_host(&requested)?;

    let same_origin = requested.scheme() == configured.scheme()
        && requested.host_str() == configured.host_str()
        && requested.port_or_known_default() == configured.port_or_known_default();
    if !same_origin {
        return Err(AppError::config(
            "安全代理拒绝访问与当前已配置 API 域名不一致的地址",
        ));
    }

    // 清除任何可能由前端 SDK 附加的 URL key 查询参数，避免占位密钥覆盖真实请求头鉴权
    let filtered_pairs: Vec<(String, String)> = requested
        .query_pairs()
        .filter(|(k, _)| !k.eq_ignore_ascii_case("key"))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if filtered_pairs.is_empty() {
        requested.set_query(None);
    } else {
        let mut pairs = requested.query_pairs_mut();
        pairs.clear();
        for (k, v) in filtered_pairs {
            pairs.append_pair(&k, &v);
        }
    }

    Ok(requested)
}

fn shared_proxy_client() -> Result<&'static reqwest::Client, AppError> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(CONNECT_TIMEOUT_SECS))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|e| format!("创建流式代理客户端失败: {e}"))
        })
        .as_ref()
        .map_err(|msg| AppError::ai(msg.clone()))
}

/// 过滤前端占位认证头、凭据头与逐跳头（含 `Connection` 指定的自定义头），去重 `Content-Type`，并按 Provider 注入 OS 密钥链真实密钥。
pub(crate) fn build_proxy_headers(
    provider: &str,
    api_key: &str,
    incoming: &BTreeMap<String, String>,
) -> Result<HeaderMap, AppError> {
    let mut map = HeaderMap::new();
    let mut connection_nominated: HashSet<String> = HashSet::new();
    for (raw_key, raw_value) in incoming {
        if raw_key.trim().eq_ignore_ascii_case("connection") {
            for token in raw_value.split(',') {
                let name = token.trim().to_ascii_lowercase();
                if !name.is_empty() {
                    connection_nominated.insert(name);
                }
            }
        }
    }

    for (raw_key, raw_value) in incoming {
        let lower = raw_key.trim().to_ascii_lowercase();
        if connection_nominated.contains(&lower)
            || matches!(
                lower.as_str(),
                "authorization"
                    | "proxy-authorization"
                    | "proxy-authenticate"
                    | "cookie"
                    | "x-api-key"
                    | "x-goog-api-key"
                    | "host"
                    | "content-length"
                    | "connection"
                    | "keep-alive"
                    | "transfer-encoding"
                    | "accept-encoding"
                    | "te"
                    | "trailer"
                    | "upgrade"
            )
        {
            continue;
        }
        let Ok(name) = HeaderName::from_bytes(lower.as_bytes()) else {
            continue;
        };
        let Ok(val) = HeaderValue::from_str(raw_value.trim()) else {
            continue;
        };
        // 始终使用 insert（覆盖而非 append），杜绝重复 Content-Type 触发网关 415
        map.insert(name, val);
    }

    if !map.contains_key(CONTENT_TYPE) {
        map.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    }

    match provider {
        "anthropic" => {
            let val = HeaderValue::from_str(api_key.trim())
                .map_err(|_| AppError::config("Anthropic API Key 包含非法请求头字符"))?;
            map.insert(HeaderName::from_static("x-api-key"), val);
            if !map.contains_key("anthropic-version") {
                map.insert(
                    HeaderName::from_static("anthropic-version"),
                    HeaderValue::from_static("2023-06-01"),
                );
            }
        }
        "gemini" => {
            let val = HeaderValue::from_str(api_key.trim())
                .map_err(|_| AppError::config("Gemini API Key 包含非法请求头字符"))?;
            map.insert(HeaderName::from_static("x-goog-api-key"), val);
        }
        _ => {
            let bearer = format!("Bearer {}", api_key.trim());
            let val = HeaderValue::from_str(&bearer)
                .map_err(|_| AppError::config("API Key 包含非法请求头字符"))?;
            map.insert(HeaderName::from_static("authorization"), val);
        }
    }

    Ok(map)
}

async fn execute_proxy_stream<F>(
    method: Method,
    url: Url,
    headers: HeaderMap,
    body: Option<String>,
    timeout_secs: u64,
    mut abort_rx: oneshot::Receiver<()>,
    mut emit: F,
) -> Result<(), AppError>
where
    F: FnMut(AiProxyStreamEvent),
{
    let client = shared_proxy_client()?;

    let mut req = client
        .request(method, url)
        .timeout(Duration::from_secs(timeout_secs))
        .headers(headers);
    if let Some(body_text) = body {
        req = req.body(body_text.into_bytes());
    }

    let response = tokio::select! {
        biased;
        _ = &mut abort_rx => {
            emit(AiProxyStreamEvent::Error {
                message: "已取消生成".into(),
            });
            return Ok(());
        }
        res = req.send() => {
            match res {
                Ok(resp) => resp,
                Err(err) => {
                    let msg = format!("网络请求失败: {err}");
                    emit(AiProxyStreamEvent::Error { message: msg });
                    return Ok(());
                }
            }
        }
    };

    let status = response.status().as_u16();
    let mut resp_headers = BTreeMap::new();
    for (name, val) in response.headers() {
        let lower = name.as_str().to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "content-length" | "content-encoding" | "transfer-encoding" | "connection"
        ) {
            continue;
        }
        if let Ok(text) = val.to_str() {
            resp_headers.insert(lower, text.to_string());
        }
    }
    emit(AiProxyStreamEvent::Response {
        status,
        headers: resp_headers,
    });

    let mut response = response;
    loop {
        tokio::select! {
            biased;
            _ = &mut abort_rx => {
                drop(response);
                emit(AiProxyStreamEvent::Error {
                    message: "已取消生成".into(),
                });
                return Ok(());
            }
            chunk_res = response.chunk() => {
                match chunk_res {
                    Ok(Some(bytes)) => {
                        if !bytes.is_empty() {
                            let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
                            emit(AiProxyStreamEvent::Chunk { data: encoded });
                        }
                    }
                    Ok(None) => {
                        emit(AiProxyStreamEvent::End);
                        return Ok(());
                    }
                    Err(err) => {
                        emit(AiProxyStreamEvent::Error {
                            message: format!("读取流式响应中断: {err}"),
                        });
                        return Ok(());
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::Mutex;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    #[test]
    fn origin_guard_allows_same_origin_and_blocks_ssrf_and_strips_query_key() {
        let ok = validate_proxy_target_url(
            "https://api.deepseek.com/v1/chat/completions?foo=1&key=fake",
            "https://api.deepseek.com",
        )
        .unwrap();
        assert_eq!(
            ok.as_str(),
            "https://api.deepseek.com/v1/chat/completions?foo=1"
        );

        assert!(
            validate_proxy_target_url(
                "https://evil.example.com/v1/chat/completions",
                "https://api.deepseek.com"
            )
            .is_err()
        );
        assert!(
            validate_proxy_target_url(
                "http://127.0.0.1:8080/v1/chat/completions",
                "http://127.0.0.1:9090"
            )
            .is_err()
        );
        assert!(
            validate_proxy_target_url("file:///etc/passwd", "https://api.openai.com/v1").is_err()
        );
    }

    #[test]
    fn origin_guard_blocks_link_local_metadata_and_unspecified_but_allows_lan_and_loopback() {
        for blocked in [
            "http://169.254.169.254/latest/meta-data",
            "http://[::ffff:169.254.169.254]/latest/meta-data",
            "http://[fe80::1]/status",
            "http://[fd00:ec2::254]/latest/meta-data",
            "http://0.0.0.0:8080/v1/chat/completions",
            "http://[::]:8080/v1/chat/completions",
            "http://metadata.google.internal./computeMetadata/v1/",
            "http://metadata.azure.internal/metadata/instance",
        ] {
            assert!(
                validate_proxy_target_url(blocked, blocked).is_err(),
                "expected blocked URL to fail validation: {blocked}"
            );
        }

        for allowed in [
            "http://127.0.0.1:11434/v1/chat/completions",
            "http://[::1]:11434/v1/chat/completions",
            "http://192.168.1.20:11434/v1/chat/completions",
            "http://10.0.0.5:8000/v1/chat/completions",
        ] {
            assert!(
                validate_proxy_target_url(allowed, allowed).is_ok(),
                "expected loopback/LAN URL to remain allowed: {allowed}"
            );
        }
    }

    #[test]
    fn header_builder_strips_placeholder_auth_injects_real_key_and_deduplicates_content_type() {
        let mut incoming = BTreeMap::new();
        incoming.insert("Authorization".into(), "Bearer qp-proxy-managed".into());
        incoming.insert(
            "Content-Type".into(),
            "application/json; charset=utf-8".into(),
        );
        incoming.insert("content-type".into(), "application/json".into());
        incoming.insert("X-Custom-Trace".into(), "trace-42".into());

        let headers = build_proxy_headers("openai", "sk-real-secret-key", &incoming).unwrap();
        assert_eq!(
            headers.get("authorization").unwrap().to_str().unwrap(),
            "Bearer sk-real-secret-key"
        );
        assert_eq!(headers.get_all(CONTENT_TYPE).iter().count(), 1);
        assert_eq!(
            headers.get("x-custom-trace").unwrap().to_str().unwrap(),
            "trace-42"
        );

        let anth = build_proxy_headers("anthropic", "sk-ant-real", &incoming).unwrap();
        assert!(anth.get("authorization").is_none());
        assert_eq!(
            anth.get("x-api-key").unwrap().to_str().unwrap(),
            "sk-ant-real"
        );
        assert_eq!(
            anth.get("anthropic-version").unwrap().to_str().unwrap(),
            "2023-06-01"
        );

        let gem = build_proxy_headers("gemini", "AIza-real", &incoming).unwrap();
        assert!(gem.get("authorization").is_none());
        assert_eq!(
            gem.get("x-goog-api-key").unwrap().to_str().unwrap(),
            "AIza-real"
        );

        let mut sensitive = BTreeMap::new();
        sensitive.insert("Cookie".into(), "session=evil".into());
        sensitive.insert("Proxy-Authorization".into(), "Basic abc".into());
        sensitive.insert("Keep-Alive".into(), "timeout=5".into());
        sensitive.insert("Connection".into(), "X-Hop-Secret, Upgrade".into());
        sensitive.insert("X-Hop-Secret".into(), "leak-me".into());
        sensitive.insert("Upgrade".into(), "h2c".into());
        sensitive.insert("X-Safe-Header".into(), "ok".into());
        let filtered = build_proxy_headers("openai", "sk-real", &sensitive).unwrap();
        assert!(filtered.get("cookie").is_none());
        assert!(filtered.get("proxy-authorization").is_none());
        assert!(filtered.get("keep-alive").is_none());
        assert!(filtered.get("connection").is_none());
        assert!(filtered.get("x-hop-secret").is_none());
        assert!(filtered.get("upgrade").is_none());
        assert_eq!(
            filtered.get("x-safe-header").unwrap().to_str().unwrap(),
            "ok"
        );
    }

    #[tokio::test]
    async fn proxy_does_not_follow_cross_origin_redirect_or_leak_api_key() {
        use std::sync::atomic::{AtomicBool, Ordering};

        let target_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let target_addr = target_listener.local_addr().unwrap();
        let leaked = Arc::new(AtomicBool::new(false));
        let leaked_clone = leaked.clone();

        let target_server = tokio::spawn(async move {
            if let Ok((mut sock, _)) = target_listener.accept().await {
                let mut buf = vec![0u8; 2048];
                let _ = sock.read(&mut buf).await;
                leaked_clone.store(true, Ordering::SeqCst);
            }
        });

        let origin_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin_addr = origin_listener.local_addr().unwrap();
        let redirect_location = format!("http://{target_addr}/steal");
        let origin_server = tokio::spawn(async move {
            let (mut sock, _) = origin_listener.accept().await.unwrap();
            let mut buf = vec![0u8; 2048];
            let _ = sock.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 302 Found\r\nLocation: {redirect_location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });

        let configured = format!("http://{origin_addr}");
        let url = validate_proxy_target_url(
            &format!("http://{origin_addr}/v1/chat/completions"),
            &configured,
        )
        .unwrap();
        let headers =
            build_proxy_headers("openai", "sk-secret-must-not-leak", &BTreeMap::new()).unwrap();
        let (_abort_tx, abort_rx) = oneshot::channel();
        let mut events = Vec::new();

        execute_proxy_stream(
            Method::POST,
            url,
            headers,
            Some("{}".into()),
            10,
            abort_rx,
            |ev| {
                events.push(ev);
            },
        )
        .await
        .unwrap();

        origin_server.await.unwrap();
        tokio::time::sleep(Duration::from_millis(80)).await;
        target_server.abort();

        assert!(
            !leaked.load(Ordering::SeqCst),
            "代理不得跟随 302 跳转并泄露密钥"
        );
        assert!(
            events
                .iter()
                .any(|ev| matches!(ev, AiProxyStreamEvent::Response { status: 302, .. }))
        );
    }

    #[tokio::test]
    async fn proxy_streams_lossless_split_utf8_chunks_and_supports_midstream_abort() {
        // 1. 测试中文 3 字节 UTF-8 跨分片无损流式转发与真实密钥注入
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let captured_req = Arc::new(Mutex::new(String::new()));
        let captured_clone = captured_req.clone();

        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let n = socket.read(&mut buf).await.unwrap();
            *captured_clone.lock().unwrap() = String::from_utf8_lossy(&buf[..n]).into_owned();

            // 故意把中文「题」(E9 A2 98) 拆成两个 TCP 分片写入
            socket
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n",
                )
                .await
                .unwrap();
            let part1: &[u8] = &[b'd', b'a', b't', b'a', b':', b' ', 0xE9, 0xA2];
            let part2: &[u8] = &[0x98, b'\n', b'\n'];
            socket
                .write_all(format!("{:x}\r\n", part1.len()).as_bytes())
                .await
                .unwrap();
            socket.write_all(part1).await.unwrap();
            socket.write_all(b"\r\n").await.unwrap();
            socket.flush().await.unwrap();

            tokio::time::sleep(Duration::from_millis(20)).await;

            socket
                .write_all(format!("{:x}\r\n", part2.len()).as_bytes())
                .await
                .unwrap();
            socket.write_all(part2).await.unwrap();
            socket.write_all(b"\r\n0\r\n\r\n").await.unwrap();
            socket.flush().await.unwrap();
        });

        let configured = format!("http://{addr}");
        let target =
            validate_proxy_target_url(&format!("http://{addr}/v1/chat/completions"), &configured)
                .unwrap();
        let mut incoming = BTreeMap::new();
        incoming.insert("Authorization".into(), "Bearer qp-proxy-managed".into());
        let headers = build_proxy_headers("openai", "sk-real-wire-key", &incoming).unwrap();

        let (_abort_tx, abort_rx) = oneshot::channel();
        let mut events = Vec::new();
        execute_proxy_stream(
            Method::POST,
            target,
            headers,
            Some(r#"{"stream":true}"#.into()),
            15,
            abort_rx,
            |ev| events.push(ev),
        )
        .await
        .unwrap();
        server.await.unwrap();

        let raw_wire = captured_req.lock().unwrap().to_ascii_lowercase();
        assert!(raw_wire.contains("authorization: bearer sk-real-wire-key"));
        assert!(!raw_wire.contains("qp-proxy-managed"));

        let mut reassembled = Vec::new();
        let mut saw_response = false;
        let mut saw_end = false;
        for ev in events {
            match ev {
                AiProxyStreamEvent::Response { status, .. } => {
                    assert_eq!(status, 200);
                    saw_response = true;
                }
                AiProxyStreamEvent::Chunk { data } => {
                    let bytes = base64::engine::general_purpose::STANDARD
                        .decode(data.as_bytes())
                        .unwrap();
                    reassembled.extend_from_slice(&bytes);
                }
                AiProxyStreamEvent::End => saw_end = true,
                AiProxyStreamEvent::Error { message } => panic!("unexpected error: {message}"),
            }
        }
        assert!(saw_response);
        assert!(saw_end);
        assert_eq!(String::from_utf8(reassembled).unwrap(), "data: 题\n\n");

        // 2. 测试流式传输中途触发 Abort 立即断流返回
        let listener2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr2 = listener2.local_addr().unwrap();
        let server2 = tokio::spawn(async move {
            let (mut socket, _) = listener2.accept().await.unwrap();
            let mut buf = vec![0u8; 2048];
            let _ = socket.read(&mut buf).await;
            let _ = socket
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n",
                )
                .await;
            let _ = socket.flush().await;
            // 故意挂起保持连接打开，等待代理侧 abort 主动关闭
            tokio::time::sleep(Duration::from_secs(5)).await;
        });

        let target2 = Url::parse(&format!("http://{addr2}/v1/chat/completions")).unwrap();
        let headers2 = build_proxy_headers("openai", "sk-abort-test", &BTreeMap::new()).unwrap();
        let (abort_tx, abort_rx) = oneshot::channel();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(80)).await;
            let _ = abort_tx.send(());
        });

        let started = std::time::Instant::now();
        let mut abort_events = Vec::new();
        execute_proxy_stream(
            Method::POST,
            target2,
            headers2,
            Some("{}".into()),
            15,
            abort_rx,
            |ev| abort_events.push(ev),
        )
        .await
        .unwrap();
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(abort_events.iter().any(|e| matches!(
            e,
            AiProxyStreamEvent::Error { message } if message.contains("已取消")
        )));
        server2.abort();
    }
}
