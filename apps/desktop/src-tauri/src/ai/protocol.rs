//! 多厂商 LLM 协议抽象层（OpenAI Compatible / Anthropic Messages / Gemini GenerateContent）。
//!
//! 统一封装：
//! - 显式配置的 `provider` 优先于 URL 主机名推断；
//! - URL 规范化；
//! - 请求体适配与多模态图片块转换；
//! - 响应文本提取；
//! - HTTP 鉴权头注入（供 `crate::ai` 与 `commands::ai_proxy` 共用）。

use std::collections::BTreeMap;

use qp_domain::{AppError, ErrorCode};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use serde_json::{Value, json};
use url::Url;

use crate::ai::prompts::default_model;
use crate::ai::{AiConfig, AiRequest};

pub(crate) const MAX_OUTPUT_TOKENS: u64 = 8192;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind {
    OpenAi,
    Anthropic,
    Gemini,
}

impl ProviderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
        }
    }

    pub fn protocol(self) -> &'static dyn ChatProtocol {
        match self {
            Self::OpenAi => &OpenAiProtocol,
            Self::Anthropic => &AnthropicProtocol,
            Self::Gemini => &GeminiProtocol,
        }
    }
}

/// 统一的大模型 HTTP 协议契约。
pub trait ChatProtocol: Send + Sync {
    fn kind(&self) -> ProviderKind;

    fn as_str(&self) -> &'static str {
        self.kind().as_str()
    }

    fn build_url(&self, base_url: &str, model_id: &str) -> Result<String, String>;

    fn adapt_body(&self, body: Value) -> Value;

    fn extract_content(&self, response: &Value) -> Result<String, String>;

    fn apply_auth_headers(&self, api_key: &str, headers: &mut HeaderMap) -> Result<(), AppError>;
}

fn secret_header(value: &str) -> Result<HeaderValue, AppError> {
    let mut header = HeaderValue::from_str(value)
        .ok()
        .filter(|value| value.to_str().is_ok())
        .ok_or_else(|| {
            AppError::validation(ErrorCode::ValidationFailed, "API Key 包含非法请求头字符")
        })?;
    header.set_sensitive(true);
    Ok(header)
}

pub struct OpenAiProtocol;
pub struct AnthropicProtocol;
pub struct GeminiProtocol;

impl ChatProtocol for OpenAiProtocol {
    fn kind(&self) -> ProviderKind {
        ProviderKind::OpenAi
    }

    fn build_url(&self, base_url: &str, _model_id: &str) -> Result<String, String> {
        openai_chat_url(base_url)
    }

    fn adapt_body(&self, body: Value) -> Value {
        body
    }

    fn extract_content(&self, response: &Value) -> Result<String, String> {
        response
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .and_then(|item| item.get("message"))
            .and_then(|message| {
                message
                    .get("content")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .or_else(|| message.get("reasoning_content").and_then(Value::as_str))
                    .or_else(|| message.get("content").and_then(Value::as_str))
            })
            .map(str::to_string)
            .ok_or_else(|| "API 返回格式异常".to_string())
    }

    fn apply_auth_headers(&self, api_key: &str, headers: &mut HeaderMap) -> Result<(), AppError> {
        let bearer = format!("Bearer {}", api_key.trim());
        let val = secret_header(&bearer)?;
        headers.insert(HeaderName::from_static("authorization"), val);
        Ok(())
    }
}

impl ChatProtocol for AnthropicProtocol {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Anthropic
    }

    fn build_url(&self, base_url: &str, _model_id: &str) -> Result<String, String> {
        anthropic_messages_url(base_url)
    }

    fn adapt_body(&self, body: Value) -> Value {
        format_anthropic_body(body)
    }

    fn extract_content(&self, response: &Value) -> Result<String, String> {
        response
            .get("content")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .and_then(|item| item.get("text"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "Claude API 返回格式异常".to_string())
    }

    fn apply_auth_headers(&self, api_key: &str, headers: &mut HeaderMap) -> Result<(), AppError> {
        let val = secret_header(api_key.trim())?;
        headers.insert(HeaderName::from_static("x-api-key"), val);
        if !headers.contains_key("anthropic-version") {
            headers.insert(
                HeaderName::from_static("anthropic-version"),
                HeaderValue::from_static("2023-06-01"),
            );
        }
        Ok(())
    }
}

impl ChatProtocol for GeminiProtocol {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Gemini
    }

    fn build_url(&self, base_url: &str, model_id: &str) -> Result<String, String> {
        join_url(
            base_url,
            format!("/v1beta/models/{}:generateContent", default_model(model_id)).as_str(),
        )
    }

    fn adapt_body(&self, body: Value) -> Value {
        format_gemini_body(body)
    }

    fn extract_content(&self, response: &Value) -> Result<String, String> {
        response
            .get("candidates")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .and_then(|item| item.get("content"))
            .and_then(|content| content.get("parts"))
            .and_then(Value::as_array)
            .and_then(|parts| parts.first())
            .and_then(|part| part.get("text"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "Gemini API 返回格式异常".to_string())
    }

    fn apply_auth_headers(&self, api_key: &str, headers: &mut HeaderMap) -> Result<(), AppError> {
        let val = secret_header(api_key.trim())?;
        headers.insert(HeaderName::from_static("x-goog-api-key"), val);
        Ok(())
    }
}

/// 优先尊重用户显式配置的 `provider`（`"anthropic"` / `"gemini"`），
/// 对 `"custom"` / 空字符串 / OpenAI 兼容值再回退至 URL 主机名推断。
pub fn resolve_provider(configured_provider: &str, api_url: &str) -> ProviderKind {
    match configured_provider.trim().to_ascii_lowercase().as_str() {
        "anthropic" | "claude" => ProviderKind::Anthropic,
        "gemini" | "google" => ProviderKind::Gemini,
        _ => match detect_provider(api_url) {
            "anthropic" => ProviderKind::Anthropic,
            "gemini" => ProviderKind::Gemini,
            _ => ProviderKind::OpenAi,
        },
    }
}

pub fn detect_provider(base_url: &str) -> &'static str {
    let host = Url::parse(base_url.trim())
        .ok()
        .and_then(|url| {
            url.host_str()
                .map(|h| h.trim_end_matches('.').to_ascii_lowercase())
        })
        .unwrap_or_default();
    if host == "anthropic.com" || host.ends_with(".anthropic.com") {
        "anthropic"
    } else if host == "generativelanguage.googleapis.com" {
        "gemini"
    } else {
        "openai"
    }
}

pub fn protocol_for_name(provider: &str) -> &'static dyn ChatProtocol {
    match provider.trim().to_ascii_lowercase().as_str() {
        "anthropic" | "claude" => &AnthropicProtocol,
        "gemini" | "google" => &GeminiProtocol,
        _ => &OpenAiProtocol,
    }
}

pub(crate) fn build_provider_request_with_provider(
    config: &AiConfig,
    configured_provider: &str,
    body: Value,
    expect_json: bool,
) -> Result<AiRequest, String> {
    if config.api_key.trim().is_empty() {
        return Err("请先配置 API Key".to_string());
    }

    let kind = resolve_provider(configured_provider, config.api_url.as_str());
    let protocol = kind.protocol();
    let url = protocol.build_url(config.api_url.as_str(), config.model_id.as_str())?;
    let final_body = protocol.adapt_body(body);
    let mut auth = HeaderMap::new();
    protocol
        .apply_auth_headers(&config.api_key, &mut auth)
        .map_err(|err| err.message)?;

    // 维持公开请求对象既有的键名，真正的鉴权规则只由协议实现提供。
    let mut headers = BTreeMap::new();
    headers.insert("Content-Type".to_string(), "application/json".to_string());
    for (name, value) in &auth {
        let key = if name == AUTHORIZATION {
            "Authorization"
        } else {
            name.as_str()
        };
        let text = value.to_str().map_err(|_| "无效的鉴权请求头")?;
        headers.insert(key.to_owned(), text.to_owned());
    }

    Ok(AiRequest {
        url,
        headers,
        body: final_body,
        provider: kind.as_str().to_string(),
        expect_json,
    })
}

pub fn build_reqwest_headers(headers: &BTreeMap<String, String>) -> Result<HeaderMap, String> {
    let mut map = HeaderMap::new();
    map.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

    for (key, value) in headers {
        let name = HeaderName::from_bytes(key.trim().as_bytes())
            .map_err(|error| format!("无效的请求头名称 {key}: {error}"))?;
        let mut val = HeaderValue::from_str(value.trim())
            .map_err(|error| format!("无效的请求头值 ({key}): {error}"))?;
        if matches!(
            name.as_str(),
            "authorization" | "x-goog-api-key" | "x-api-key"
        ) {
            val.set_sensitive(true);
        }
        map.insert(name, val);
    }

    Ok(map)
}

pub(crate) fn parse_data_url(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("data:")?;
    let (meta, b64) = rest.split_once(";base64,")?;
    let mime = meta.trim();
    let data = b64.trim();
    if mime.is_empty() || data.is_empty() {
        return None;
    }
    Some((mime.to_string(), data.to_string()))
}

pub(crate) fn normalize_image_payload(
    mime_type: &str,
    raw_data: &str,
) -> Result<(String, String), String> {
    let trimmed = raw_data.trim();
    if let Some((parsed_mime, b64)) = parse_data_url(trimmed) {
        return Ok((parsed_mime, b64));
    }
    if trimmed.is_empty() {
        return Err("图片数据为空".to_string());
    }
    let clean_mime = mime_type.trim();
    let final_mime = if clean_mime.starts_with("image/") {
        clean_mime.to_string()
    } else {
        "image/png".to_string()
    };
    Ok((final_mime, trimmed.to_string()))
}

pub(crate) fn enrich_vision_error(raw: &str) -> String {
    let lower = raw.to_lowercase();
    if lower.contains("image")
        || lower.contains("vision")
        || lower.contains("multimodal")
        || lower.contains("unsupported")
    {
        format!(
            "{raw}\n提示：请确认当前配置的模型支持图片视觉识别（如 GPT-4o、Claude 3.5/4、Gemini 2.0/2.5 或 Qwen-VL / GLM-4V）。"
        )
    } else {
        raw.to_string()
    }
}

fn ends_with_api_version_segment(trimmed: &str) -> bool {
    let Some(last) = trimmed.rsplit('/').next() else {
        return false;
    };
    let mut chars = last.chars();
    matches!(chars.next(), Some('v' | 'V'))
        && chars.clone().next().is_some()
        && chars.all(|ch| ch.is_ascii_digit())
}

fn openai_chat_url(base_url: &str) -> Result<String, String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/chat/completions") {
        validate_url(trimmed)
    } else if ends_with_api_version_segment(trimmed) {
        join_url(trimmed, "/chat/completions")
    } else {
        join_url(trimmed, "/v1/chat/completions")
    }
}

fn anthropic_messages_url(base_url: &str) -> Result<String, String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/messages") {
        validate_url(trimmed)
    } else if ends_with_api_version_segment(trimmed) {
        join_url(trimmed, "/messages")
    } else {
        join_url(trimmed, "/v1/messages")
    }
}

fn join_url(base_url: &str, path: &str) -> Result<String, String> {
    let full = format!("{}{}", base_url.trim().trim_end_matches('/'), path);
    validate_url(full.as_str())
}

fn validate_url(value: &str) -> Result<String, String> {
    let parsed = Url::parse(value).map_err(|_| format!("无效的 API URL: {value}"))?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err(format!("无效的 API URL（仅支持 HTTP/HTTPS）: {value}"));
    }
    Ok(value.to_string())
}

fn format_anthropic_body(body: Value) -> Value {
    let messages = body
        .get("messages")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let system = messages
        .iter()
        .find(|message| message.get("role").and_then(Value::as_str) == Some("system"))
        .and_then(|message| message.get("content").and_then(Value::as_str))
        .unwrap_or_default()
        .to_string();
    let filtered = messages
        .into_iter()
        .filter(|message| message.get("role").and_then(Value::as_str) != Some("system"))
        .map(|message| {
            let role = if message.get("role").and_then(Value::as_str) == Some("assistant") {
                "assistant"
            } else {
                "user"
            };
            let content = convert_content_for_anthropic(message.get("content"));
            json!({
                "role": role,
                "content": content,
            })
        })
        .collect::<Vec<_>>();

    json!({
        "model": body.get("model").cloned().unwrap_or_else(|| json!(default_model(""))),
        "max_tokens": body.get("max_tokens").cloned().unwrap_or_else(|| json!(MAX_OUTPUT_TOKENS)),
        "messages": filtered,
        "system": system,
    })
}

fn format_gemini_body(body: Value) -> Value {
    let messages = body
        .get("messages")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let system = messages
        .iter()
        .find(|message| message.get("role").and_then(Value::as_str) == Some("system"))
        .and_then(|message| message.get("content").and_then(Value::as_str))
        .map(str::to_string);
    let contents = messages
        .into_iter()
        .filter(|message| message.get("role").and_then(Value::as_str) != Some("system"))
        .map(|message| {
            let role = if message.get("role").and_then(Value::as_str) == Some("assistant") {
                "model"
            } else {
                "user"
            };
            let parts = convert_content_for_gemini(message.get("content"));
            json!({
                "role": role,
                "parts": parts,
            })
        })
        .collect::<Vec<_>>();
    let mut result = json!({
        "contents": contents,
        "generationConfig": {
            "maxOutputTokens": body.get("max_tokens").cloned().unwrap_or_else(|| json!(MAX_OUTPUT_TOKENS)),
            "temperature": body.get("temperature").cloned().unwrap_or_else(|| json!(0.7)),
        }
    });

    if let Some(system) = system {
        result["systemInstruction"] = json!({
            "parts": [{ "text": system }]
        });
    }

    result
}

fn convert_content_for_anthropic(content: Option<&Value>) -> Value {
    if let Some(parts) = content.and_then(Value::as_array) {
        let mapped: Vec<Value> = parts
            .iter()
            .filter_map(|part| {
                let kind = part.get("type").and_then(Value::as_str).unwrap_or_default();
                if kind == "text" {
                    let text = part.get("text").and_then(Value::as_str).unwrap_or_default();
                    return Some(json!({ "type": "text", "text": text }));
                }
                if kind == "image_url" {
                    let url = part
                        .get("image_url")
                        .and_then(|v| v.get("url"))
                        .and_then(Value::as_str)?;
                    let (mime, b64) = parse_data_url(url)?;
                    return Some(json!({
                        "type": "image",
                        "source": {
                            "type": "base64",
                            "media_type": mime,
                            "data": b64,
                        }
                    }));
                }
                None
            })
            .collect();
        return Value::Array(mapped);
    }
    json!(content.and_then(Value::as_str).unwrap_or_default())
}

fn convert_content_for_gemini(content: Option<&Value>) -> Vec<Value> {
    if let Some(parts) = content.and_then(Value::as_array) {
        return parts
            .iter()
            .filter_map(|part| {
                let kind = part.get("type").and_then(Value::as_str).unwrap_or_default();
                if kind == "text" {
                    let text = part.get("text").and_then(Value::as_str).unwrap_or_default();
                    return Some(json!({ "text": text }));
                }
                if kind == "image_url" {
                    let url = part
                        .get("image_url")
                        .and_then(|v| v.get("url"))
                        .and_then(Value::as_str)?;
                    let (mime, b64) = parse_data_url(url)?;
                    return Some(json!({
                        "inline_data": {
                            "mime_type": mime,
                            "data": b64,
                        }
                    }));
                }
                None
            })
            .collect();
    }
    vec![json!({
        "text": content.and_then(Value::as_str).unwrap_or_default()
    })]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_provider_respects_explicit_config_before_url_heuristics() {
        assert_eq!(
            resolve_provider("anthropic", "https://proxy.example.com/custom"),
            ProviderKind::Anthropic
        );
        assert_eq!(
            resolve_provider("gemini", "https://gateway.internal.dev"),
            ProviderKind::Gemini
        );
        assert_eq!(
            resolve_provider("custom", "https://api.anthropic.com"),
            ProviderKind::Anthropic
        );
        assert_eq!(
            resolve_provider("", "https://generativelanguage.googleapis.com"),
            ProviderKind::Gemini
        );
        assert_eq!(
            resolve_provider("openai", "https://api.openai.com"),
            ProviderKind::OpenAi
        );
    }
}
