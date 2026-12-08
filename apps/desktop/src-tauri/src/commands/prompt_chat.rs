use qp_domain::{AppError, ChatHistory, ChatHistoryInput, CreatePromptInput, Prompt};
use tauri::State;

use crate::state::AppState;

use super::SuccessResult;

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn prompt_get_all(state: State<'_, AppState>) -> Result<Vec<Prompt>, AppError> {
    state.services().await.list_prompts().await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn prompt_get_by_id(
    state: State<'_, AppState>,
    id: i64,
) -> Result<Option<Prompt>, AppError> {
    state.services().await.get_prompt(id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, data), err)]
pub async fn prompt_create(
    state: State<'_, AppState>,
    data: CreatePromptInput,
) -> Result<Prompt, AppError> {
    state.services().await.create_prompt(data).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, data), err)]
pub async fn prompt_update(
    state: State<'_, AppState>,
    id: i64,
    data: CreatePromptInput,
) -> Result<Option<Prompt>, AppError> {
    state.services().await.update_prompt(id, data).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn prompt_delete(state: State<'_, AppState>, id: i64) -> Result<SuccessResult, AppError> {
    state.services().await.delete_prompt(id).await?;
    Ok(SuccessResult::ok())
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, data), err)]
pub async fn chat_history_save(
    state: State<'_, AppState>,
    data: ChatHistoryInput,
) -> Result<ChatHistory, AppError> {
    state.services().await.save_chat_history(data).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, messages), err)]
pub async fn chat_history_update(
    state: State<'_, AppState>,
    id: i64,
    messages: serde_json::Value,
) -> Result<Option<ChatHistory>, AppError> {
    state
        .services()
        .await
        .update_chat_history(id, messages)
        .await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn chat_history_get_all(
    state: State<'_, AppState>,
    limit: Option<u32>,
) -> Result<Vec<ChatHistory>, AppError> {
    state.services().await.list_chat_history(limit).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn chat_history_get_by_id(
    state: State<'_, AppState>,
    id: i64,
) -> Result<Option<ChatHistory>, AppError> {
    state.services().await.get_chat_history(id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn chat_history_delete(
    state: State<'_, AppState>,
    id: i64,
) -> Result<SuccessResult, AppError> {
    state.services().await.delete_chat_history(id).await?;
    Ok(SuccessResult::ok())
}
