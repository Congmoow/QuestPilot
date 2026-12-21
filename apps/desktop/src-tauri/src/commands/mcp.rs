use qp_domain::AppError;
use qp_mcp::McpServerStatus;
use tauri::State;

use crate::state::AppState;

pub(crate) async fn get_status_with_state(state: &AppState) -> McpServerStatus {
    state.mcp_status().await
}

pub(crate) async fn start_with_state(
    state: &AppState,
    port: Option<u16>,
) -> Result<McpServerStatus, AppError> {
    state.mcp_start(port).await
}

pub(crate) async fn stop_with_state(state: &AppState) -> McpServerStatus {
    state.mcp_stop().await
}

pub(crate) async fn rotate_token_with_state(state: &AppState) -> McpServerStatus {
    state.mcp_rotate_token().await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn mcp_get_status(state: State<'_, AppState>) -> Result<McpServerStatus, AppError> {
    Ok(get_status_with_state(state.inner()).await)
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn mcp_start(
    state: State<'_, AppState>,
    port: Option<u16>,
) -> Result<McpServerStatus, AppError> {
    start_with_state(state.inner(), port).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn mcp_stop(state: State<'_, AppState>) -> Result<McpServerStatus, AppError> {
    Ok(stop_with_state(state.inner()).await)
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn mcp_rotate_token(state: State<'_, AppState>) -> Result<McpServerStatus, AppError> {
    Ok(rotate_token_with_state(state.inner()).await)
}
