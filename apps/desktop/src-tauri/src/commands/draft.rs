use qp_domain::AppError;
use tauri::State;

use crate::state::AppState;

use super::SuccessResult;

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, data), err)]
pub async fn draft_save(
    state: State<'_, AppState>,
    data: serde_json::Value,
) -> Result<SuccessResult, AppError> {
    state.services().await.save_draft(data).await?;
    Ok(SuccessResult::ok())
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn draft_load(state: State<'_, AppState>) -> Result<Option<serde_json::Value>, AppError> {
    state.services().await.load_draft().await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn draft_clear(state: State<'_, AppState>) -> Result<SuccessResult, AppError> {
    state.services().await.clear_draft().await?;
    Ok(SuccessResult::ok())
}
