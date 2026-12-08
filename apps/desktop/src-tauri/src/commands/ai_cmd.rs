use qp_app::{AiImportResult, AppServices};
use qp_domain::AppError;
use tauri::State;

use crate::ai;
use crate::state::AppState;

use super::ai_config_from_domain;

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, content), err)]
pub async fn ai_parse_questions(
    state: State<'_, AppState>,
    content: String,
) -> Result<serde_json::Value, AppError> {
    let config = state.services().await.get_api_config_internal().await?;
    ai::parse_questions_with_ai(&ai_config_from_domain(config), content.as_str())
        .await
        .map_err(AppError::ai)
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, messages), err)]
pub async fn ai_chat(
    state: State<'_, AppState>,
    messages: Vec<ai::AiMessage>,
    prompt_id: Option<i64>,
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
    ai::chat_with_ai(&ai_config_from_domain(config), messages, custom_prompt)
        .await
        .map_err(AppError::ai)
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, content), err)]
pub async fn ai_import_questions_direct(
    state: State<'_, AppState>,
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
