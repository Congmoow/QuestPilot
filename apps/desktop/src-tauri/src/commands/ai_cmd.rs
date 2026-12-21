use qp_app::{AiChatContextOptions, AiImportResult, AiStudyContextSummary, AppServices};
use qp_domain::AppError;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::ai;
use crate::state::AppState;

use super::ai_config_from_domain;

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiChatResult {
    pub success: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub message: Option<String>,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub context_summary: Option<AiStudyContextSummary>,
}

pub async fn parse_questions_with_state(
    state: &AppState,
    content: String,
) -> Result<ai::AiParseResult, AppError> {
    let config = state.services().await.get_api_config_internal().await?;
    let provider = config.provider.clone();
    let raw = ai::parse_questions_with_ai_provider(
        &ai_config_from_domain(config),
        provider.as_str(),
        content.as_str(),
    )
    .await
    .map_err(AppError::ai)?;
    Ok(ai::parse_result_from_value(raw))
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, content), err)]
pub async fn ai_parse_questions(
    state: State<'_, AppState>,
    content: String,
) -> Result<ai::AiParseResult, AppError> {
    parse_questions_with_state(state.inner(), content).await
}

pub async fn parse_questions_from_images_with_state(
    state: &AppState,
    images: Vec<ai::AiImageInput>,
    extra_text: Option<String>,
) -> Result<ai::AiParseResult, AppError> {
    let config = state.services().await.get_api_config_internal().await?;
    let provider = config.provider.clone();
    let raw = ai::parse_questions_from_images_provider(
        &ai_config_from_domain(config),
        provider.as_str(),
        &images,
        extra_text.as_deref(),
    )
    .await
    .map_err(AppError::ai)?;
    Ok(ai::parse_result_from_value(raw))
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, images, extra_text), err)]
pub async fn ai_parse_questions_from_images(
    state: State<'_, AppState>,
    images: Vec<ai::AiImageInput>,
    extra_text: Option<String>,
) -> Result<ai::AiParseResult, AppError> {
    parse_questions_from_images_with_state(state.inner(), images, extra_text).await
}

pub async fn grade_answer_with_state(
    state: &AppState,
    input: ai::AiGradeAnswerInput,
) -> Result<ai::AiGradeAnswerResult, AppError> {
    let config = state.services().await.get_api_config_internal().await?;
    let provider = config.provider.clone();
    ai::grade_answer_with_ai_provider(&ai_config_from_domain(config), provider.as_str(), &input)
        .await
        .map_err(AppError::ai)
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, input), err)]
pub async fn ai_grade_answer(
    state: State<'_, AppState>,
    input: ai::AiGradeAnswerInput,
) -> Result<ai::AiGradeAnswerResult, AppError> {
    grade_answer_with_state(state.inner(), input).await
}

pub async fn chat_with_state(
    state: &AppState,
    messages: Vec<ai::AiMessage>,
    prompt_id: Option<i64>,
    context_options: Option<AiChatContextOptions>,
) -> Result<AiChatResult, AppError> {
    let services = state.services().await;
    let config = services.get_api_config_internal().await?;
    let provider = config.provider.clone();
    let prepared =
        ai::chat::prepare_chat_study_context(&services, &messages, prompt_id, context_options)
            .await?;
    let study_prompt = (!prepared.built_context.prompt_block.trim().is_empty())
        .then_some(prepared.built_context.prompt_block.as_str());

    let response = ai::chat_with_ai_provider(
        &ai_config_from_domain(config),
        provider.as_str(),
        messages,
        prepared.custom_prompt,
        study_prompt,
    )
    .await
    .map_err(AppError::ai)?;

    let mut result = serde_json::from_value::<AiChatResult>(response)
        .map_err(|err| AppError::ai(format!("解析对话响应失败: {err}")))?;
    result.context_summary = Some(prepared.built_context.summary);

    Ok(result)
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, messages), err)]
pub async fn ai_chat(
    state: State<'_, AppState>,
    messages: Vec<ai::AiMessage>,
    prompt_id: Option<i64>,
    context_options: Option<AiChatContextOptions>,
) -> Result<AiChatResult, AppError> {
    chat_with_state(state.inner(), messages, prompt_id, context_options).await
}

pub async fn import_questions_direct_with_state(
    state: &AppState,
    content: String,
    bank_id: i64,
) -> Result<AiImportResult, AppError> {
    let services = state.services().await;
    let config = services.get_api_config_internal().await?;
    let provider = config.provider.clone();
    let ai_config = ai_config_from_domain(config);
    let ai_result = ai::parse_questions_with_ai_provider(&ai_config, provider.as_str(), &content)
        .await
        .map_err(AppError::ai)?;
    let (questions, chunk_errors, parsed_count) = AppServices::extract_ai_response(ai_result);
    services
        .import_from_ai_result(bank_id, questions, chunk_errors, parsed_count)
        .await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, content), err)]
pub async fn ai_import_questions_direct(
    state: State<'_, AppState>,
    content: String,
    bank_id: i64,
) -> Result<AiImportResult, AppError> {
    import_questions_direct_with_state(state.inner(), content, bank_id).await
}
