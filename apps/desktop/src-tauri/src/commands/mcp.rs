use qp_domain::AppError;
use qp_mcp::McpServerStatus;
use tauri::State;

use crate::state::AppState;

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn mcp_get_status(state: State<'_, AppState>) -> Result<McpServerStatus, AppError> {
    Ok(state.mcp_status().await)
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn mcp_start(
    state: State<'_, AppState>,
    port: Option<u16>,
) -> Result<McpServerStatus, AppError> {
    state.mcp_start(port).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn mcp_stop(state: State<'_, AppState>) -> Result<McpServerStatus, AppError> {
    Ok(state.mcp_stop().await)
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn mcp_rotate_token(state: State<'_, AppState>) -> Result<McpServerStatus, AppError> {
    Ok(state.mcp_rotate_token().await)
}
