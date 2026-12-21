//! Tauri 内置伴随网页采集窗口（聚焦学习通作业导入，零 Tauri IPC 权限隔离）。
//!
//! 安全边界：
//! - 窗口标签固定为 `"web-collector"`，绝不写入 `capabilities/main.json`，外部页面零 Tauri 命令调用权限；
//! - 仅放行公网 `http://` / `https://` URL，严格拒绝 `file://`、`javascript:`、`tauri://` 与本机回环地址（防探测本地 MCP / dev-bridge）；
//! - 独立 WebView2 数据目录 `web-collector-profile` 持久保留学习通登录态，与主窗口 Cookie/存储完全隔离；
//! - 通过 `on_new_window` 拦截 `target="_blank"` / `window.open`，避免弹出失控野窗；
//! - 仅在用户点击「采集当前页」时由 Rust 主动调用 `eval_with_callback` 读取只读 DOM，并通过 `spawn_blocking` 读取 `cookies_for_url` 并发抓图落盘至 `media/`。

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use qp_domain::{AppError, ErrorCode};
use reqwest::header::{COOKIE, REFERER, USER_AGENT};
use serde::{Deserialize, Serialize};
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::{
    AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use tauri_specta::Event;
use tokio::sync::{Semaphore, oneshot};
use url::Url;

use crate::commands::media::{self, MAX_QUESTION_IMAGE_BYTES};
use crate::commands::web_collector_pta::{
    self, PtaProblemSetSummary, extract_pta_problem_set_id, is_pintia_host,
};
use crate::commands::{SuccessResult, app_data_dir};
use crate::state::AppState;

pub const WEB_COLLECTOR_LABEL: &str = "web-collector";
pub const DEFAULT_CHAOXING_URL: &str = "https://i.chaoxing.com";
pub const DEFAULT_PTA_URL: &str = web_collector_pta::DEFAULT_PTA_URL;
const EXTRACT_TIMEOUT_SECS: u64 = 15;
const IMAGE_DOWNLOAD_TIMEOUT_SECS: u64 = 15;
const MAX_CONCURRENT_IMAGE_DOWNLOADS: usize = 6;
const SESSION_COOKIE_PERSIST_DAYS: u64 = 14;
pub(super) const COLLECTOR_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

static COLLECTOR_ALLOW_CLOSE: AtomicBool = AtomicBool::new(false);

const EXTRACT_SCRIPT: &str = include_str!("web_collector_extract.js");

/// 伴随采集窗推送给主窗口的强类型状态事件。
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum WebCollectorEvent {
    Opened {
        url: String,
        title: String,
        detected_site: String,
    },
    Navigated {
        url: String,
        title: String,
        loading: bool,
        detected_site: String,
    },
    Closed,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum WebCollectorNavAction {
    Back,
    Forward,
    Reload,
    Focus,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WebCollectorStatus {
    pub open: bool,
    pub url: Option<String>,
    pub title: Option<String>,
    pub loading: bool,
    pub detected_site: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WebCollectorRawOption {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WebCollectorRawQuestion {
    #[serde(rename = "type")]
    pub question_type: String,
    pub content: String,
    pub options: Vec<WebCollectorRawOption>,
    pub answer: String,
    pub analysis: String,
    pub answer_uncertain: bool,
    pub image_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WebCollectorExtractPayload {
    pub url: String,
    pub title: String,
    pub detected_site: String,
    pub strategy: String,
    pub questions: Vec<WebCollectorRawQuestion>,
    pub raw_page_text: String,
    pub warnings: Vec<String>,
    pub has_font_obfuscation: bool,
    pub cross_origin_frame_urls: Vec<String>,
    pub localized_image_count: u32,
    pub failed_image_count: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ScriptImageItem {
    pub index: usize,
    pub src: String,
    #[serde(default)]
    pub alt: String,
    #[serde(default)]
    pub inline_data_url: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScriptExtractResult {
    ok: bool,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    detected_site: String,
    #[serde(default)]
    strategy: String,
    #[serde(default)]
    questions: Vec<WebCollectorRawQuestion>,
    #[serde(default)]
    raw_page_text: String,
    #[serde(default)]
    images: Vec<ScriptImageItem>,
    #[serde(default)]
    warnings: Vec<String>,
    #[serde(default)]
    has_font_obfuscation: bool,
    #[serde(default)]
    cross_origin_frame_urls: Vec<String>,
}

const BLOCKED_METADATA_HOSTS: &[&str] = &[
    "metadata.google.internal",
    "metadata.goog",
    "metadata.azure.internal",
    "metadata.internal",
    "instance-data",
];

fn is_blocked_ipv4(v4: std::net::Ipv4Addr) -> bool {
    v4.is_loopback()
        || v4.is_unspecified()
        || v4.octets()[0] == 0
        || v4.is_link_local()
        || v4.is_multicast()
        || v4.is_broadcast()
}

fn is_blocked_local_host(host: &str) -> bool {
    let lower = host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if lower.is_empty()
        || lower == "localhost"
        || lower.ends_with(".localhost")
        || BLOCKED_METADATA_HOSTS.contains(&lower.as_str())
    {
        return true;
    }
    if let Ok(ip) = lower.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => is_blocked_ipv4(v4),
            IpAddr::V6(v6) => {
                if let Some(mapped) = v6.to_ipv4_mapped() {
                    return is_blocked_ipv4(mapped);
                }
                let segs = v6.segments();
                let is_link_local = (segs[0] & 0xffc0) == 0xfe80;
                let is_ec2_metadata = segs == [0xfd00, 0x0ec2, 0, 0, 0, 0, 0, 0x0254];
                v6.is_loopback()
                    || v6.is_unspecified()
                    || v6.is_multicast()
                    || is_link_local
                    || is_ec2_metadata
            }
        };
    }
    false
}

/// 严格校验采集窗允许访问的 URL：仅放行公网 `http/https`，阻止本地文件协议与回环 SSRF。
pub fn validate_collector_url(raw: &str) -> Result<Url, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::new(
            ErrorCode::ValidationFailed,
            "Validation",
            "请输入有效的网页地址",
        ));
    }
    let normalized = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let parsed = Url::parse(&normalized).map_err(|e| {
        AppError::new(
            ErrorCode::ValidationFailed,
            "Validation",
            format!("网址格式无效: {e}"),
        )
    })?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(AppError::new(
            ErrorCode::ValidationFailed,
            "Validation",
            "仅支持 http:// 或 https:// 网页地址",
        ));
    }
    let host = parsed.host_str().unwrap_or_default();
    if is_blocked_local_host(host) {
        return Err(AppError::new(
            ErrorCode::UnauthorizedPath,
            "Security",
            "安全限制：网页采集窗口不允许访问本机回环地址",
        ));
    }
    Ok(parsed)
}

pub fn detect_site_from_url(url: &Url) -> &'static str {
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    if host == "chaoxing.com" || host.ends_with(".chaoxing.com") {
        "chaoxing"
    } else if is_pintia_host(&host) {
        "pta"
    } else {
        "generic"
    }
}

/// 仅对采集支持的教学平台域名（学习通 / 学银在线 / PTA）将会话 Cookie 提升为持久化 Cookie，
/// 避免关闭采集窗或重启 QuestPilot 时被 WebView2 清理导致反复扫码/重新登录。
pub(crate) fn is_persistable_collector_cookie_domain(domain: &str) -> bool {
    let clean = domain
        .trim()
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    clean == "chaoxing.com"
        || clean.ends_with(".chaoxing.com")
        || clean == "xueyinonline.com"
        || clean.ends_with(".xueyinonline.com")
        || clean == "pintia.cn"
        || clean.ends_with(".pintia.cn")
}

/// 仅提升无明确到期时间的会话 Cookie（`is_session == true` 或 `expires < 0.0`），
/// 绝不复活 `expires == 0.0` 或已过期的删除指令 Cookie，也保留服务端已下发的长效到期时间。
pub(crate) fn should_promote_session_cookie(is_session: bool, expires: f64) -> bool {
    is_session || expires < 0.0
}

fn should_navigate_existing_collector(
    current_url: Option<&Url>,
    requested_raw: Option<&str>,
    target_url: &Url,
) -> bool {
    let Some(raw) = requested_raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let Some(cur) = current_url else {
        return true;
    };
    if detect_site_from_url(cur) != detect_site_from_url(target_url) {
        return true;
    }
    let norm_target = target_url.as_str().trim_end_matches('/');
    let is_site_home = norm_target.eq_ignore_ascii_case(DEFAULT_CHAOXING_URL.trim_end_matches('/'))
        || norm_target.eq_ignore_ascii_case(DEFAULT_PTA_URL.trim_end_matches('/'));
    if is_site_home {
        return false;
    }
    let _ = raw;
    cur.as_str().trim_end_matches('/') != norm_target
}

/// Windows WebView2：直接经 `ICoreWebView2CookieManager` 将学习通/PTA 的会话 Cookie
/// 原地升级为 14 天持久化 Cookie（完整保留 `.chaoxing.com` 前导点通配域名、HttpOnly、Secure、SameSite）。
/// 采用纯异步 COM 回调，不调用 `wait_with_pump`，零 UI 线程死锁风险。
#[cfg(windows)]
pub(crate) fn persist_collector_session_cookies(win: &WebviewWindow) {
    use webview2_com::{
        GetCookiesCompletedHandler, Microsoft::Web::WebView2::Win32::ICoreWebView2_2, take_pwstr,
    };
    use windows::core::{BOOL, Interface, PCWSTR, PWSTR};

    let _ = win.with_webview(|wv| {
        let Ok(core) = (unsafe { wv.controller().CoreWebView2() }) else {
            return;
        };
        let Ok(webview2) = core.cast::<ICoreWebView2_2>() else {
            return;
        };
        let Ok(cookie_manager) = (unsafe { webview2.CookieManager() }) else {
            return;
        };
        let cm_for_cb = cookie_manager.clone();
        let handler = GetCookiesCompletedHandler::create(Box::new(move |error_code, cookies| {
            if error_code.is_err() {
                return Ok(());
            }
            let Some(cookies) = cookies else {
                return Ok(());
            };
            unsafe {
                let mut count = 0u32;
                if cookies.Count(&mut count).is_err() {
                    return Ok(());
                }
                let target_expires = (std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs()
                    + SESSION_COOKIE_PERSIST_DAYS * 86_400)
                    as f64;
                let mut promoted = 0usize;
                for idx in 0..count {
                    let Ok(cookie) = cookies.GetValueAtIndex(idx) else {
                        continue;
                    };
                    let mut raw_domain = PWSTR::null();
                    if cookie.Domain(&mut raw_domain).is_err() {
                        continue;
                    }
                    let domain = take_pwstr(raw_domain);
                    if !is_persistable_collector_cookie_domain(&domain) {
                        continue;
                    }
                    let mut is_session: BOOL = false.into();
                    let mut expires: f64 = 0.0;
                    let _ = cookie.IsSession(&mut is_session);
                    let _ = cookie.Expires(&mut expires);
                    if !should_promote_session_cookie(is_session.as_bool(), expires) {
                        continue;
                    }
                    if cookie.SetExpires(target_expires).is_ok()
                        && cm_for_cb.AddOrUpdateCookie(&cookie).is_ok()
                    {
                        promoted += 1;
                    }
                }
                if promoted > 0 {
                    tracing::debug!(promoted, "已将网页采集会话 Cookie 持久化至独立配置目录");
                }
            }
            Ok(())
        }));
        let _ = unsafe { cookie_manager.GetCookies(PCWSTR::null(), &handler) };
    });
}

#[cfg(not(windows))]
pub(crate) fn persist_collector_session_cookies(_win: &WebviewWindow) {}

/// 立即清空 WebView2 CookieManager 中的全部 Cookie（消除与 `clear_all_browsing_data` 异步清理之间的竞态）。
#[cfg(windows)]
fn delete_all_collector_cookies(win: &WebviewWindow) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_2;
    use windows::core::Interface;

    let _ = win.with_webview(|wv| {
        if let Ok(core) = unsafe { wv.controller().CoreWebView2() }
            && let Ok(webview2) = core.cast::<ICoreWebView2_2>()
            && let Ok(cookie_manager) = unsafe { webview2.CookieManager() }
        {
            let _ = unsafe { cookie_manager.DeleteAllCookies() };
        }
    });
}

#[cfg(not(windows))]
fn delete_all_collector_cookies(_win: &WebviewWindow) {}

/// 主窗口退出时放行并优雅关闭伴随采集窗（同时触发最后一次会话 Cookie 持久化），防止隐藏窗阻塞进程退出。
pub(crate) fn shutdown_collector_on_app_exit(app: &AppHandle) {
    COLLECTOR_ALLOW_CLOSE.store(true, Ordering::SeqCst);
    if let Some(win) = app.get_webview_window(WEB_COLLECTOR_LABEL) {
        persist_collector_session_cookies(&win);
        let _ = win.close();
    }
}

/// 兼容 WebView2 `ExecuteScriptWithResult` 直接返回 JSON 对象或双层 JSON 字符串的解包逻辑。
pub fn unwrap_eval_json(raw: &str) -> Result<serde_json::Value, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "null" || trimmed == "undefined" {
        return Err(AppError::config(
            "页面提取脚本未返回有效结果，请待页面完全加载后重试",
        ));
    }
    let first: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|e| AppError::config(format!("解析页面提取结果失败: {e}")))?;
    if let Some(inner_str) = first.as_str() {
        serde_json::from_str(inner_str)
            .map_err(|e| AppError::config(format!("解析内层页面提取结果失败: {e}")))
    } else {
        Ok(first)
    }
}

fn current_window_status(win: &WebviewWindow) -> WebCollectorStatus {
    let url = win.url().ok();
    let detected_site = url
        .as_ref()
        .map(detect_site_from_url)
        .unwrap_or("generic")
        .to_string();
    WebCollectorStatus {
        open: true,
        url: url.map(|u| u.to_string()),
        title: win.title().ok(),
        loading: false,
        detected_site,
    }
}

fn emit_collector_event(app: &AppHandle, event: WebCollectorEvent) {
    if let Err(err) = event.emit(app) {
        tracing::debug!(error = %err, "推送 WebCollectorEvent 失败");
    }
}

fn replace_placeholders_in_text(text: &str, replacements: &HashMap<usize, String>) -> String {
    if !text.contains("[[QP_IMG:") {
        return text.to_string();
    }
    let mut out = text.to_string();
    for (idx, replacement) in replacements {
        let token = format!("[[QP_IMG:{idx}]]");
        if out.contains(&token) {
            out = out.replace(&token, replacement);
        }
    }
    out
}

async fn download_and_localize_images(
    win: &WebviewWindow,
    media_dir: std::path::PathBuf,
    page_url: &str,
    images: Vec<ScriptImageItem>,
) -> (HashMap<usize, String>, u32, u32, Vec<String>) {
    if images.is_empty() {
        return (HashMap::new(), 0, 0, Vec::new());
    }

    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(IMAGE_DOWNLOAD_TIMEOUT_SECS))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 {
                return attempt.error("图片重定向次数过多");
            }
            if validate_collector_url(attempt.url().as_str()).is_err() {
                return attempt.error("图片重定向目标被安全策略拦截");
            }
            attempt.follow()
        }))
        .build()
    {
        Ok(c) => Arc::new(c),
        Err(err) => {
            let mut map = HashMap::new();
            for item in &images {
                map.insert(item.index, "[图片加载失败]".to_string());
            }
            return (
                map,
                0,
                images.len() as u32,
                vec![format!("初始化图片下载客户端失败: {err}")],
            );
        }
    };

    let semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT_IMAGE_DOWNLOADS));
    let mut tasks = Vec::with_capacity(images.len());

    for item in images {
        let client = client.clone();
        let semaphore = semaphore.clone();
        let media_dir = media_dir.clone();
        let win_clone = win.clone();
        let referer = page_url.to_string();

        tasks.push(tokio::spawn(async move {
            let _permit = semaphore.acquire_owned().await;
            let alt = if item.alt.trim().is_empty() {
                "配图".to_string()
            } else {
                item.alt
                    .trim()
                    .replace(['[', ']', '(', ')', '\n', '\r'], "")
            };

            // 1. 优先使用页面内同步捕获的 DataURL（同源无跨域污染图）
            if let Some(inline) = item.inline_data_url.as_deref()
                && !inline.trim().is_empty()
            {
                let media_dir_clone = media_dir.clone();
                let inline_owned = inline.to_string();
                let saved = tokio::task::spawn_blocking(move || {
                    let bytes = media::decode_base64_image_payload(&inline_owned)?;
                    media::save_image_bytes(&media_dir_clone, &bytes)
                })
                .await;
                if let Ok(Ok(asset)) = saved {
                    return (item.index, Ok(format!("![{alt}]({})", asset.uri)));
                }
            }

            // 2. 跨域 CDN 图片：携带 WebView2 对应域名 Cookie + Referer 下载并校验落盘
            let parsed_url = match validate_collector_url(&item.src) {
                Ok(u) => u,
                Err(err) => return (item.index, Err(err.message)),
            };

            let cookie_url = parsed_url.clone();
            let cookie_header = tokio::task::spawn_blocking(move || {
                win_clone.cookies_for_url(cookie_url).ok().map(|cookies| {
                    cookies
                        .into_iter()
                        .map(|c| format!("{}={}", c.name(), c.value()))
                        .collect::<Vec<_>>()
                        .join("; ")
                })
            })
            .await
            .ok()
            .flatten()
            .filter(|s| !s.is_empty());

            let mut req = client
                .get(parsed_url.clone())
                .header(USER_AGENT, COLLECTOR_USER_AGENT);
            if !referer.is_empty() {
                req = req.header(REFERER, referer);
            }
            if let Some(cookie_val) = cookie_header {
                req = req.header(COOKIE, cookie_val);
            }

            let resp = match req.send().await {
                Ok(r) => r,
                Err(err) => return (item.index, Err(format!("下载图片失败: {err}"))),
            };
            if !resp.status().is_success() {
                return (
                    item.index,
                    Err(format!("图片响应异常 HTTP {}", resp.status().as_u16())),
                );
            }
            if let Some(len) = resp.content_length()
                && len as usize > MAX_QUESTION_IMAGE_BYTES
            {
                return (item.index, Err("图片超过 10MB 体积上限".to_string()));
            }
            let bytes = match resp.bytes().await {
                Ok(b) => b.to_vec(),
                Err(err) => return (item.index, Err(format!("读取图片字节失败: {err}"))),
            };

            let saved =
                tokio::task::spawn_blocking(move || media::save_image_bytes(&media_dir, &bytes))
                    .await;
            match saved {
                Ok(Ok(asset)) => (item.index, Ok(format!("![{alt}]({})", asset.uri))),
                Ok(Err(err)) => (item.index, Err(err.message)),
                Err(err) => (item.index, Err(format!("保存图片任务异常: {err}"))),
            }
        }));
    }

    let mut replacements = HashMap::new();
    let mut localized_count = 0u32;
    let mut failed_count = 0u32;

    for task in tasks {
        match task.await {
            Ok((idx, Ok(markdown))) => {
                replacements.insert(idx, markdown);
                localized_count += 1;
            }
            Ok((idx, Err(reason))) => {
                tracing::debug!(image_index = idx, reason = %reason, "题目图片本地化失败");
                replacements.insert(idx, "[图片加载失败]".to_string());
                failed_count += 1;
            }
            Err(_) => {
                failed_count += 1;
            }
        }
    }

    let mut extra_warnings = Vec::new();
    if failed_count > 0 {
        extra_warnings.push(format!(
            "有 {failed_count} 张网页图片下载失败（已标记为 [图片加载失败]），可在题目编辑中手动补传。"
        ));
    }

    (replacements, localized_count, failed_count, extra_warnings)
}

/// 打开或聚焦独立的网页采集伴随窗口（默认进入学习通官网，独立目录持久保留登录态）。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(app), err)]
pub async fn web_collector_open(
    app: AppHandle,
    url: Option<String>,
) -> Result<WebCollectorStatus, AppError> {
    let target_raw = url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_CHAOXING_URL);
    let parsed_url = validate_collector_url(target_raw)?;

    COLLECTOR_ALLOW_CLOSE.store(false, Ordering::SeqCst);

    if let Some(existing) = app.get_webview_window(WEB_COLLECTOR_LABEL) {
        let current_url = existing.url().ok();
        if should_navigate_existing_collector(current_url.as_ref(), url.as_deref(), &parsed_url) {
            let _ = existing.navigate(parsed_url.clone());
        }
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        let status = current_window_status(&existing);
        emit_collector_event(
            &app,
            WebCollectorEvent::Opened {
                url: status.url.clone().unwrap_or_else(|| parsed_url.to_string()),
                title: status.title.clone().unwrap_or_default(),
                detected_site: status.detected_site.clone(),
            },
        );
        return Ok(status);
    }

    let profile_dir = app_data_dir(&app)?.join("web-collector-profile");
    if let Err(err) = std::fs::create_dir_all(&profile_dir) {
        tracing::warn!(error = %err, "预创建网页采集独立配置目录失败，将交由 WebView 运行时创建");
    }
    let detected_site = detect_site_from_url(&parsed_url).to_string();

    let app_for_new_win = app.clone();
    let app_for_load = app.clone();
    let app_for_title = app.clone();
    let app_for_close = app.clone();

    let window = WebviewWindowBuilder::new(
        &app,
        WEB_COLLECTOR_LABEL,
        WebviewUrl::External(parsed_url.clone()),
    )
    .title("QuestPilot 网页采集 · 学习通 / PTA")
    .inner_size(1120.0, 780.0)
    .min_inner_size(820.0, 600.0)
    .resizable(true)
    .center()
    .data_directory(profile_dir)
    .user_agent(COLLECTOR_USER_AGENT)
    .on_navigation(|nav_url| {
        nav_url.as_str() == "about:blank"
            || (matches!(nav_url.scheme(), "http" | "https")
                && !is_blocked_local_host(nav_url.host_str().unwrap_or_default()))
    })
    .on_new_window(move |new_url, _features| {
        if matches!(new_url.scheme(), "http" | "https")
            && !is_blocked_local_host(new_url.host_str().unwrap_or_default())
            && let Some(win) = app_for_new_win.get_webview_window(WEB_COLLECTOR_LABEL)
        {
            let _ = win.navigate(new_url);
        }
        NewWindowResponse::Deny
    })
    .on_page_load(move |win, payload| {
        let nav_url = payload.url();
        let site = detect_site_from_url(nav_url).to_string();
        let loading = matches!(payload.event(), PageLoadEvent::Started);
        if !loading && site != "generic" {
            persist_collector_session_cookies(&win);
            let win_delayed = win.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_secs(2)).await;
                persist_collector_session_cookies(&win_delayed);
            });
        }
        let title = win.title().unwrap_or_default();
        emit_collector_event(
            &app_for_load,
            WebCollectorEvent::Navigated {
                url: nav_url.to_string(),
                title,
                loading,
                detected_site: site,
            },
        );
    })
    .on_document_title_changed(move |win, title| {
        let url_opt = win.url().ok();
        let site = url_opt
            .as_ref()
            .map(detect_site_from_url)
            .unwrap_or("generic")
            .to_string();
        let url_str = url_opt.map(|u| u.to_string()).unwrap_or_default();
        emit_collector_event(
            &app_for_title,
            WebCollectorEvent::Navigated {
                url: url_str,
                title,
                loading: false,
                detected_site: site,
            },
        );
    })
    .build()
    .map_err(|e| AppError::config(format!("创建网页采集窗口失败: {e}")))?;

    let win_for_close = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            persist_collector_session_cookies(&win_for_close);
            if !COLLECTOR_ALLOW_CLOSE.load(Ordering::SeqCst) {
                // 单次会话内关闭采集窗仅隐藏而非销毁 WebView2 进程，避免会话 Cookie 被立即清空
                api.prevent_close();
                let _ = win_for_close.hide();
                emit_collector_event(&app_for_close, WebCollectorEvent::Closed);
            }
        }
        WindowEvent::Destroyed => {
            emit_collector_event(&app_for_close, WebCollectorEvent::Closed);
        }
        _ => {}
    });

    emit_collector_event(
        &app,
        WebCollectorEvent::Opened {
            url: parsed_url.to_string(),
            title: "QuestPilot 网页采集 · 学习通 / PTA".to_string(),
            detected_site: detected_site.clone(),
        },
    );

    Ok(WebCollectorStatus {
        open: true,
        url: Some(parsed_url.to_string()),
        title: Some("QuestPilot 网页采集 · 学习通 / PTA".to_string()),
        loading: true,
        detected_site,
    })
}

/// 导航伴随采集窗至指定公网地址。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(app), err)]
pub async fn web_collector_navigate(
    app: AppHandle,
    url: String,
) -> Result<WebCollectorStatus, AppError> {
    let parsed_url = validate_collector_url(&url)?;
    let Some(win) = app.get_webview_window(WEB_COLLECTOR_LABEL) else {
        return web_collector_open(app, Some(parsed_url.to_string())).await;
    };
    win.navigate(parsed_url.clone())
        .map_err(|e| AppError::config(format!("跳转网页失败: {e}")))?;
    let _ = win.set_focus();
    Ok(WebCollectorStatus {
        open: true,
        url: Some(parsed_url.to_string()),
        title: win.title().ok(),
        loading: true,
        detected_site: detect_site_from_url(&parsed_url).to_string(),
    })
}

/// 控制伴随采集窗前进、后退、刷新或置顶聚焦。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(app), err)]
pub async fn web_collector_nav_action(
    app: AppHandle,
    action: WebCollectorNavAction,
) -> Result<WebCollectorStatus, AppError> {
    let Some(win) = app.get_webview_window(WEB_COLLECTOR_LABEL) else {
        return Ok(WebCollectorStatus {
            open: false,
            url: None,
            title: None,
            loading: false,
            detected_site: "generic".to_string(),
        });
    };

    match action {
        WebCollectorNavAction::Back => {
            win.eval("window.history.back();")
                .map_err(|e| AppError::config(format!("后退操作失败: {e}")))?;
        }
        WebCollectorNavAction::Forward => {
            win.eval("window.history.forward();")
                .map_err(|e| AppError::config(format!("前进操作失败: {e}")))?;
        }
        WebCollectorNavAction::Reload => {
            win.eval("window.location.reload();")
                .map_err(|e| AppError::config(format!("刷新页面失败: {e}")))?;
        }
        WebCollectorNavAction::Focus => {
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
        }
    }

    Ok(current_window_status(&win))
}

/// 从当前打开的伴随采集窗执行只读 DOM 提取，并自动将题目图片本地化落盘为 `qp-media://<sha256>.<ext>`。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(app, state), err)]
pub async fn web_collector_extract(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<WebCollectorExtractPayload, AppError> {
    let Some(win) = app.get_webview_window(WEB_COLLECTOR_LABEL) else {
        return Err(AppError::config(
            "请先打开网页采集窗口并进入目标作业/题集页",
        ));
    };
    persist_collector_session_cookies(&win);

    let mut pta_fallback_warning: Option<String> = None;
    if let Ok(current_url) = win.url()
        && detect_site_from_url(&current_url) == "pta"
        && let Some(problem_set_id) = extract_pta_problem_set_id(current_url.as_str())
    {
        match web_collector_pta::extract_pta_problem_set(&win, &problem_set_id).await {
            Ok(mut pta) if !pta.questions.is_empty() => {
                let (replacements, localized_image_count, failed_image_count, img_warnings) =
                    download_and_localize_images(
                        &win,
                        state.media_dir(),
                        current_url.as_str(),
                        pta.images,
                    )
                    .await;
                for q in &mut pta.questions {
                    q.content = replace_placeholders_in_text(&q.content, &replacements);
                    for opt in &mut q.options {
                        opt.text = replace_placeholders_in_text(&opt.text, &replacements);
                    }
                    q.analysis = replace_placeholders_in_text(&q.analysis, &replacements);
                }
                let raw_page_text = replace_placeholders_in_text(&pta.raw_page_text, &replacements);
                pta.warnings.extend(img_warnings);

                return Ok(WebCollectorExtractPayload {
                    url: current_url.to_string(),
                    title: pta.title,
                    detected_site: "pta".to_string(),
                    strategy: "pta_api".to_string(),
                    questions: pta.questions,
                    raw_page_text,
                    warnings: pta.warnings,
                    has_font_obfuscation: false,
                    cross_origin_frame_urls: Vec::new(),
                    localized_image_count,
                    failed_image_count,
                });
            }
            Ok(pta) => {
                pta_fallback_warning =
                    pta.warnings.into_iter().next().or_else(|| {
                        Some("PTA 题集接口未返回题目，已回退为页面正文提取。".to_string())
                    });
            }
            Err(err) => {
                pta_fallback_warning = Some(format!(
                    "PTA 接口提取未成功（{}），已回退为页面正文提取。",
                    err.message
                ));
            }
        }
    }

    let (tx, rx) = oneshot::channel::<String>();
    let tx_slot = Arc::new(std::sync::Mutex::new(Some(tx)));
    let tx_cb = tx_slot.clone();

    win.eval_with_callback(EXTRACT_SCRIPT, move |raw| {
        if let Ok(mut guard) = tx_cb.lock()
            && let Some(sender) = guard.take()
        {
            let _ = sender.send(raw);
        }
    })
    .map_err(|e| AppError::config(format!("执行网页提取脚本失败: {e}")))?;

    let raw_json = tokio::time::timeout(Duration::from_secs(EXTRACT_TIMEOUT_SECS), rx)
        .await
        .map_err(|_| AppError::config("提取当前页超时（15 秒），请确认页面已加载完成后重试"))?
        .map_err(|_| AppError::config("提取通道意外关闭，请重试"))?;

    let value = unwrap_eval_json(&raw_json)?;
    let mut parsed: ScriptExtractResult = serde_json::from_value(value)
        .map_err(|e| AppError::config(format!("提取结果结构解析失败: {e}")))?;

    if !parsed.ok {
        return Err(AppError::config(
            parsed
                .error
                .unwrap_or_else(|| "网页提取脚本执行异常".to_string()),
        ));
    }

    let (replacements, localized_image_count, failed_image_count, img_warnings) =
        download_and_localize_images(&win, state.media_dir(), &parsed.url, parsed.images).await;

    for q in &mut parsed.questions {
        q.content = replace_placeholders_in_text(&q.content, &replacements);
        for opt in &mut q.options {
            opt.text = replace_placeholders_in_text(&opt.text, &replacements);
        }
        q.analysis = replace_placeholders_in_text(&q.analysis, &replacements);
    }
    let raw_page_text = replace_placeholders_in_text(&parsed.raw_page_text, &replacements);
    if let Some(warning) = pta_fallback_warning {
        parsed.warnings.insert(0, warning);
    }
    parsed.warnings.extend(img_warnings);

    Ok(WebCollectorExtractPayload {
        url: parsed.url,
        title: parsed.title,
        detected_site: parsed.detected_site,
        strategy: parsed.strategy,
        questions: parsed.questions,
        raw_page_text,
        warnings: parsed.warnings,
        has_font_obfuscation: parsed.has_font_obfuscation,
        cross_origin_frame_urls: parsed.cross_origin_frame_urls,
        localized_image_count,
        failed_image_count,
    })
}

/// 清除伴随采集窗的独立登录态（Cookie / LocalStorage / 缓存）。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(app), err)]
pub async fn web_collector_clear_session(app: AppHandle) -> Result<SuccessResult, AppError> {
    if let Some(win) = app.get_webview_window(WEB_COLLECTOR_LABEL) {
        delete_all_collector_cookies(&win);
        win.clear_all_browsing_data()
            .map_err(|e| AppError::config(format!("清除采集窗登录态失败: {e}")))?;
        let target_home = win
            .url()
            .ok()
            .filter(|u| detect_site_from_url(u) == "pta")
            .map(|_| DEFAULT_PTA_URL)
            .unwrap_or(DEFAULT_CHAOXING_URL);
        let default_url = Url::parse(target_home)
            .map_err(|e| AppError::config(format!("解析默认网址失败: {e}")))?;
        let _ = win.navigate(default_url);
        return Ok(SuccessResult::ok());
    }

    // 窗口未打开时直接清理独立 profile 目录，保证离线也能彻底退出登录
    let profile_dir = app_data_dir(&app)?.join("web-collector-profile");
    if profile_dir.exists() {
        std::fs::remove_dir_all(&profile_dir)
            .map_err(|e| AppError::config(format!("清理独立登录态目录失败: {e}")))?;
    }
    Ok(SuccessResult::ok())
}

/// 读取当前已登录 PTA（拼题A）账号的题集列表，便于在采集面板一键跳转目标题集。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(app), err)]
pub async fn web_collector_list_pta_problem_sets(
    app: AppHandle,
) -> Result<Vec<PtaProblemSetSummary>, AppError> {
    let Some(win) = app.get_webview_window(WEB_COLLECTOR_LABEL) else {
        return Err(AppError::config("请先打开网页采集窗口并登录 PTA"));
    };
    persist_collector_session_cookies(&win);
    web_collector_pta::fetch_pta_problem_sets(&win).await
}

/// 关闭（隐藏）伴随采集窗，保留独立进程与持久化登录态以便下次秒开。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(app), err)]
pub async fn web_collector_close(app: AppHandle) -> Result<SuccessResult, AppError> {
    if let Some(win) = app.get_webview_window(WEB_COLLECTOR_LABEL) {
        persist_collector_session_cookies(&win);
        let _ = win.hide();
    }
    emit_collector_event(&app, WebCollectorEvent::Closed);
    Ok(SuccessResult::ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_collector_url_allows_public_http_and_blocks_ssrf_or_non_http() {
        let cx = validate_collector_url("https://i.chaoxing.com/base").unwrap();
        assert_eq!(detect_site_from_url(&cx), "chaoxing");

        let pta = validate_collector_url("https://pintia.cn/problem-sets/dashboard").unwrap();
        assert_eq!(detect_site_from_url(&pta), "pta");

        let bare = validate_collector_url("mooc1.chaoxing.com/mooc2/work/view").unwrap();
        assert_eq!(bare.scheme(), "https");
        assert_eq!(detect_site_from_url(&bare), "chaoxing");

        let other = validate_collector_url("https://example.edu.cn/quiz").unwrap();
        assert_eq!(detect_site_from_url(&other), "generic");

        assert!(validate_collector_url("file:///C:/Windows/win.ini").is_err());
        assert!(validate_collector_url("javascript:alert(1)").is_err());
        assert!(validate_collector_url("tauri://localhost").is_err());
        assert!(validate_collector_url("http://127.0.0.1:38421/mcp").is_err());
        assert!(validate_collector_url("http://localhost:38422/health").is_err());
        assert!(validate_collector_url("http://[::1]:5173").is_err());
    }

    #[test]
    fn unwrap_eval_json_handles_direct_object_and_double_encoded_string() {
        let direct = unwrap_eval_json(r#"{"ok":true,"strategy":"chaoxing_v2"}"#).unwrap();
        assert_eq!(direct["ok"], serde_json::json!(true));

        let double_encoded =
            unwrap_eval_json(r#""{\"ok\":true,\"strategy\":\"chaoxing_v1\"}""#).unwrap();
        assert_eq!(double_encoded["strategy"], serde_json::json!("chaoxing_v1"));

        assert!(unwrap_eval_json("null").is_err());
        assert!(unwrap_eval_json("").is_err());
    }

    #[test]
    fn persists_only_supported_platform_session_cookies_and_preserves_current_site_page() {
        assert!(is_persistable_collector_cookie_domain(".chaoxing.com"));
        assert!(is_persistable_collector_cookie_domain(
            "passport2.chaoxing.com"
        ));
        assert!(is_persistable_collector_cookie_domain(".xueyinonline.com"));
        assert!(is_persistable_collector_cookie_domain("pintia.cn"));
        assert!(is_persistable_collector_cookie_domain(".pintia.cn"));
        assert!(!is_persistable_collector_cookie_domain("evilchaoxing.com"));
        assert!(!is_persistable_collector_cookie_domain("example.com"));

        assert!(should_promote_session_cookie(true, -1.0));
        assert!(should_promote_session_cookie(false, -1.0));
        assert!(!should_promote_session_cookie(false, 0.0));
        assert!(!should_promote_session_cookie(false, 1_800_000_000.0));

        let cx_work = Url::parse("https://mooc1.chaoxing.com/mooc2/work/view?id=1").unwrap();
        let cx_home = Url::parse(DEFAULT_CHAOXING_URL).unwrap();
        let pta_home = Url::parse(DEFAULT_PTA_URL).unwrap();
        let pta_set = Url::parse("https://pintia.cn/problem-sets/1000001/exam/overview").unwrap();

        // 已在学习通作业页重新点「打开学习通」时保留当前页，不踢回首页
        assert!(!should_navigate_existing_collector(
            Some(&cx_work),
            Some(DEFAULT_CHAOXING_URL),
            &cx_home,
        ));
        // 从学习通切到 PTA 时必须立即跳转
        assert!(should_navigate_existing_collector(
            Some(&cx_work),
            Some(DEFAULT_PTA_URL),
            &pta_home,
        ));
        // 在 PTA 首页点具体题集链接时必须跳转
        assert!(should_navigate_existing_collector(
            Some(&pta_home),
            Some(pta_set.as_str()),
            &pta_set,
        ));
    }
}
