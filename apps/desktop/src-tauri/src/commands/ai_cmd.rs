use qp_app::{AiChatContextOptions, AiImportResult, AppServices};
use qp_domain::AppError;
use tauri::State;

use crate::ai;
use crate::state::AppState;

use super::ai_config_from_domain;

pub async fn parse_questions_with_state(
    state: &AppState,
    content: String,
) -> Result<serde_json::Value, AppError> {
    let config = state.services().await.get_api_config_internal().await?;
    ai::parse_questions_with_ai(&ai_config_from_domain(config), content.as_str())
        .await
        .map_err(AppError::ai)
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, content), err)]
pub async fn ai_parse_questions(
    state: State<'_, AppState>,
    content: String,
) -> Result<serde_json::Value, AppError> {
    parse_questions_with_state(state.inner(), content).await
}

pub async fn parse_questions_from_images_with_state(
    state: &AppState,
    images: Vec<ai::AiImageInput>,
    extra_text: Option<String>,
) -> Result<serde_json::Value, AppError> {
    let config = state.services().await.get_api_config_internal().await?;
    ai::parse_questions_from_images(
        &ai_config_from_domain(config),
        &images,
        extra_text.as_deref(),
    )
    .await
    .map_err(AppError::ai)
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, images, extra_text), err)]
pub async fn ai_parse_questions_from_images(
    state: State<'_, AppState>,
    images: Vec<ai::AiImageInput>,
    extra_text: Option<String>,
) -> Result<serde_json::Value, AppError> {
    parse_questions_from_images_with_state(state.inner(), images, extra_text).await
}

pub async fn grade_answer_with_state(
    state: &AppState,
    input: ai::AiGradeAnswerInput,
) -> Result<ai::AiGradeAnswerResult, AppError> {
    let config = state.services().await.get_api_config_internal().await?;
    ai::grade_answer_with_ai(&ai_config_from_domain(config), &input)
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
) -> Result<serde_json::Value, AppError> {
    let services = state.services().await;
    let config = services.get_api_config_internal().await?;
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
    let latest_user_query_owned = messages.iter().rev().find(|m| m.role == "user").map(|m| {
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
        .build_ai_study_context(latest_user_query_owned.as_deref(), &effective_options)
        .await?;
    let study_prompt = (!built_context.prompt_block.trim().is_empty())
        .then_some(built_context.prompt_block.as_str());

    let mut response = ai::chat_with_ai(
        &ai_config_from_domain(config),
        messages,
        custom_prompt,
        study_prompt,
    )
    .await
    .map_err(AppError::ai)?;

    if let Some(obj) = response.as_object_mut()
        && let Ok(summary_val) = serde_json::to_value(&built_context.summary)
    {
        obj.insert("contextSummary".to_string(), summary_val);
    }

    Ok(response)
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, messages), err)]
pub async fn ai_chat(
    state: State<'_, AppState>,
    messages: Vec<ai::AiMessage>,
    prompt_id: Option<i64>,
    context_options: Option<AiChatContextOptions>,
) -> Result<serde_json::Value, AppError> {
    chat_with_state(state.inner(), messages, prompt_id, context_options).await
}

pub async fn import_questions_direct_with_state(
    state: &AppState,
    content: String,
    bank_id: i64,
) -> Result<AiImportResult, AppError> {
    let services = state.services().await;
    let ai_config = ai_config_from_domain(services.get_api_config_internal().await?);
    let ai_result = ai::parse_questions_with_ai(&ai_config, &content)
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
