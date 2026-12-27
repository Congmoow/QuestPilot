//! AI 对话请求构造、连接测试与共享学情上下文组装辅助。

use qp_app::{AiChatContextOptions, AppServices, BuiltAiStudyContext};
use qp_domain::AppError;
use serde_json::{Value, json};

use crate::ai::prompts::default_model;
use crate::ai::protocol::{
    MAX_OUTPUT_TOKENS, build_provider_request_with_provider, enrich_vision_error,
    normalize_image_payload,
};
use crate::ai::transport::{
    DEFAULT_TIMEOUT_SECS, VISION_TIMEOUT_SECS, send_request, send_request_with_options,
    send_request_with_timeout,
};
use crate::ai::{AiConfig, AiMessage, AiRequest};

const MAX_CHAT_FILE_CHARS: usize = 120_000;

pub(crate) struct PreparedStudyChatContext {
    pub custom_prompt: Option<String>,
    pub built_context: BuiltAiStudyContext,
}

/// 统一组装自定义 Prompt 与基于最新用户提问的本地学情/RAG 上下文
/// （消除 `commands/ai_cmd.rs` 与 `commands/ai_proxy.rs` 之间的重复实现）。
pub(crate) async fn prepare_chat_study_context(
    services: &AppServices,
    messages: &[AiMessage],
    prompt_id: Option<i64>,
    context_options: Option<AiChatContextOptions>,
) -> Result<PreparedStudyChatContext, AppError> {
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

    Ok(PreparedStudyChatContext {
        custom_prompt,
        built_context,
    })
}

pub fn build_chat_request(
    config: &AiConfig,
    messages: Vec<AiMessage>,
    custom_prompt: Option<String>,
) -> Result<AiRequest, String> {
    build_chat_request_with_context(config, messages, custom_prompt, None)
}

pub fn compose_chat_system_prompt(
    model_id: &str,
    custom_prompt: Option<String>,
    study_context: Option<&str>,
) -> String {
    let model_name = default_model(model_id);
    let base_prompt = custom_prompt
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| {
            format!(
                "你是 {model_name} 大语言模型，是 QuestPilot 内置的智能学习助手，专门帮助用户结合本地题库与做题情况解答学习问题。\n\n请用简洁清晰的语言回答，必要时结合示例与错题规律给出具体建议。"
            )
        });
    match study_context.map(str::trim).filter(|s| !s.is_empty()) {
        Some(ctx) => format!("{base_prompt}\n\n{ctx}"),
        None => base_prompt,
    }
}

pub fn build_chat_request_with_context(
    config: &AiConfig,
    messages: Vec<AiMessage>,
    custom_prompt: Option<String>,
    study_context: Option<&str>,
) -> Result<AiRequest, String> {
    build_chat_request_with_provider(config, "", messages, custom_prompt, study_context)
}

pub(crate) fn build_chat_request_with_provider(
    config: &AiConfig,
    configured_provider: &str,
    messages: Vec<AiMessage>,
    custom_prompt: Option<String>,
    study_context: Option<&str>,
) -> Result<AiRequest, String> {
    let model_name = default_model(config.model_id.as_str());
    let system_prompt =
        compose_chat_system_prompt(config.model_id.as_str(), custom_prompt, study_context);

    let mut final_messages = vec![json!({
        "role": "system",
        "content": system_prompt,
    })];
    for message in messages {
        let content_value = compose_chat_message_content(&message)?;
        final_messages.push(json!({
            "role": message.role,
            "content": content_value,
        }));
    }

    let body = json!({
        "model": model_name,
        "messages": final_messages,
        "temperature": 0.7,
        "max_tokens": MAX_OUTPUT_TOKENS,
    });

    build_provider_request_with_provider(config, configured_provider, body, false)
}

pub(crate) fn compose_chat_message_content(message: &AiMessage) -> Result<Value, String> {
    let mut text_parts = Vec::new();
    let trimmed = message.content.trim();
    if !trimmed.is_empty() {
        text_parts.push(trimmed.to_string());
    }

    if let Some(files) = &message.files {
        for file in files {
            let file_name = if file.name.trim().is_empty() {
                "未命名文件"
            } else {
                file.name.trim()
            };
            let raw = file.content.trim();
            let char_count = raw.chars().count();
            let snippet = if char_count > MAX_CHAT_FILE_CHARS {
                let prefix: String = raw.chars().take(MAX_CHAT_FILE_CHARS).collect();
                format!("{prefix}\n…（文件内容较长，已截断至前 {MAX_CHAT_FILE_CHARS} 字符）")
            } else {
                raw.to_string()
            };
            text_parts.push(format!("【附件文件：{file_name}】\n{snippet}"));
        }
    }

    let images = message.images.as_deref().unwrap_or(&[]);
    let mut combined_text = text_parts.join("\n\n");
    if combined_text.is_empty() {
        if !images.is_empty() {
            combined_text = "请结合我上传的图片内容进行分析与解答。".to_string();
        } else if message.files.as_ref().is_some_and(|f| !f.is_empty()) {
            combined_text = "请阅读我上传的文件内容并进行分析与解答。".to_string();
        }
    }

    if images.is_empty() {
        return Ok(Value::String(combined_text));
    }

    let mut content_parts = vec![json!({
        "type": "text",
        "text": combined_text,
    })];
    for image in images {
        let (mime, b64) = normalize_image_payload(&image.mime_type, &image.data)?;
        content_parts.push(json!({
            "type": "image_url",
            "image_url": {
                "url": format!("data:{mime};base64,{b64}")
            }
        }));
    }
    Ok(Value::Array(content_parts))
}

pub async fn chat_with_ai(
    config: &AiConfig,
    messages: Vec<AiMessage>,
    custom_prompt: Option<String>,
    study_context: Option<&str>,
) -> Result<Value, String> {
    chat_with_ai_provider(config, "", messages, custom_prompt, study_context).await
}

pub async fn chat_with_ai_provider(
    config: &AiConfig,
    configured_provider: &str,
    messages: Vec<AiMessage>,
    custom_prompt: Option<String>,
    study_context: Option<&str>,
) -> Result<Value, String> {
    if messages.is_empty() {
        return Err("请输入问题".to_string());
    }
    let has_images = messages
        .iter()
        .any(|m| m.images.as_ref().is_some_and(|imgs| !imgs.is_empty()));
    let request = build_chat_request_with_provider(
        config,
        configured_provider,
        messages,
        custom_prompt,
        study_context,
    )?;
    if has_images {
        send_request_with_timeout(&request, VISION_TIMEOUT_SECS)
            .await
            .map_err(|err| enrich_vision_error(&err))
    } else {
        send_request(&request).await
    }
}

pub async fn test_connection(config: &AiConfig) -> Result<Value, String> {
    test_connection_with_provider(config, "").await
}

pub async fn test_connection_with_provider(
    config: &AiConfig,
    configured_provider: &str,
) -> Result<Value, String> {
    let body = json!({
        "model": default_model(config.model_id.as_str()),
        "messages": [
            { "role": "user", "content": "你好" }
        ],
        "max_tokens": 32,
    });
    let request = build_provider_request_with_provider(config, configured_provider, body, false)?;
    send_request_with_options(&request, DEFAULT_TIMEOUT_SECS, true).await
}
