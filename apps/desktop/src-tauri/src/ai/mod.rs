//! AI 客户端与协议适配层（拆分自原 `ai.rs` 单文件）。

pub mod chat;
pub mod chunking;
pub mod grade;
pub mod parse;
pub mod prompts;
pub mod protocol;
mod response;
mod transport;

use std::collections::BTreeMap;

use qp_domain::CreateQuestionInput;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use chat::{
    build_chat_request, build_chat_request_with_context, chat_with_ai, chat_with_ai_provider,
    compose_chat_system_prompt, test_connection, test_connection_with_provider,
};
pub use chunking::split_markdown_into_chunks;
pub use grade::{
    build_grade_answer_request, grade_answer_with_ai, grade_answer_with_ai_provider,
    normalize_grade_answer_result,
};
pub use parse::{
    build_ocr_parse_request, build_parse_request, normalize_ai_parse_result, parse_api_response,
    parse_json_from_ai_content, parse_questions_from_images, parse_questions_from_images_provider,
    parse_questions_with_ai, parse_questions_with_ai_provider, parse_result_from_value,
};
pub use prompts::default_model;
pub use protocol::{
    AnthropicProtocol, ChatProtocol, GeminiProtocol, OpenAiProtocol, ProviderKind,
    build_reqwest_headers, detect_provider, protocol_for_name, resolve_provider,
};

#[derive(Clone)]
pub struct AiConfig {
    pub api_key: String,
    pub api_url: String,
    pub model_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiFileAttachment {
    pub name: String,
    pub content: String,
    #[serde(default)]
    #[specta(optional)]
    pub size: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiMessage {
    pub role: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub images: Option<Vec<AiImageInput>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub files: Option<Vec<AiFileAttachment>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiImageInput {
    pub mime_type: String,
    pub data: String,
    #[serde(default)]
    #[specta(optional)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiGradeAnswerInput {
    /// 题型："fill" | "short"
    pub question_type: String,
    pub question_content: String,
    pub reference_answer: String,
    pub user_answer: String,
    #[serde(default)]
    #[specta(optional)]
    pub user_blanks: Option<Vec<String>>,
    #[serde(default)]
    #[specta(optional)]
    pub reference_blanks: Option<Vec<String>>,
    #[serde(default)]
    #[specta(optional)]
    pub analysis: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiGradeAnswerResult {
    pub is_correct: bool,
    pub score: u8,
    pub feedback: String,
    #[serde(default)]
    pub blank_results: Vec<bool>,
    #[serde(default)]
    pub matched_points: Vec<String>,
    #[serde(default)]
    pub missing_points: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiParseChunkError {
    pub chunk_index: u32,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiParseChunkStats {
    pub total: u32,
    pub success: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiParseResult {
    pub questions: Vec<CreateQuestionInput>,
    pub chunk_errors: Vec<AiParseChunkError>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub chunks: Option<AiParseChunkStats>,
}

#[derive(Clone)]
pub struct AiRequest {
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub body: Value,
    pub provider: String,
    pub expect_json: bool,
}

// 调试信息不得包含密钥、完整 URL、请求头或用户提交的题目和对话。
impl std::fmt::Debug for AiConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiConfig").finish_non_exhaustive()
    }
}

impl std::fmt::Debug for AiRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AiRequest")
            .field("provider", &self.provider)
            .field("expect_json", &self.expect_json)
            .finish_non_exhaustive()
    }
}
