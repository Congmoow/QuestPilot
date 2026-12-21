use qp_domain::AppError;
use tauri::State;

use crate::state::AppState;

use super::SuccessResult;

pub(crate) async fn save_with_state(
    state: &AppState,
    data: serde_json::Value,
) -> Result<SuccessResult, AppError> {
    state.services().await.save_draft(data).await?;
    Ok(SuccessResult::ok())
}

pub(crate) async fn load_with_state(
    state: &AppState,
) -> Result<Option<serde_json::Value>, AppError> {
    state.services().await.load_draft().await
}

pub(crate) async fn clear_with_state(state: &AppState) -> Result<SuccessResult, AppError> {
    state.services().await.clear_draft().await?;
    Ok(SuccessResult::ok())
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, data), err)]
pub async fn draft_save(
    state: State<'_, AppState>,
    data: serde_json::Value,
) -> Result<SuccessResult, AppError> {
    save_with_state(state.inner(), data).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn draft_load(state: State<'_, AppState>) -> Result<Option<serde_json::Value>, AppError> {
    load_with_state(state.inner()).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn draft_clear(state: State<'_, AppState>) -> Result<SuccessResult, AppError> {
    clear_with_state(state.inner()).await
}
