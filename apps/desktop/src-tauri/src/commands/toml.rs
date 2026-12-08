use std::fs;

use qp_domain::AppError;
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::state::AppState;
use crate::toml_tools::{self, TomlParseResult};

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, window), err)]
pub async fn toml_select_file(
    state: State<'_, AppState>,
    window: WebviewWindow,
) -> Result<Option<String>, AppError> {
    let selected = tokio::task::spawn_blocking(move || {
        let file_path = window
            .dialog()
            .file()
            .add_filter("TOML 文件", &["toml"])
            .blocking_pick_file();
        Ok::<Option<String>, AppError>(file_path.map(|path| path.to_string()))
    })
    .await
    .map_err(|e| AppError::config(format!("选择 TOML 文件任务失败: {e}")))??;

    if let Some(ref path) = selected {
        state.authorize_readable_path(path);
    }
    Ok(selected)
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn toml_parse_file(
    state: State<'_, AppState>,
    file_path: String,
) -> Result<TomlParseResult, AppError> {
    let authorized_path = state.verify_readable_file(&file_path)?;
    tokio::task::spawn_blocking(move || {
        let content = fs::read_to_string(&authorized_path)
            .map_err(|e| AppError::config(format!("读取 TOML 文件失败: {e}")))?;
        toml_tools::parse_toml_content(content.as_str()).map_err(AppError::config)
    })
    .await
    .map_err(|e| AppError::config(format!("解析 TOML 任务失败: {e}")))?
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn read_text_file(
    state: State<'_, AppState>,
    file_path: String,
) -> Result<String, AppError> {
    let authorized_path = state.verify_readable_file(&file_path)?;
    tokio::task::spawn_blocking(move || {
        fs::read_to_string(&authorized_path)
            .map_err(|e| AppError::config(format!("读取文件失败: {e}")))
    })
    .await
    .map_err(|e| AppError::config(format!("读取文件任务失败: {e}")))?
}
