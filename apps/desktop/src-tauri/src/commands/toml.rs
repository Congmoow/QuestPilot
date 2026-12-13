use std::fs;

use base64::Engine;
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
        let content = fs::read_to_string(authorized_path)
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
        fs::read_to_string(authorized_path)
            .map_err(|e| AppError::config(format!("读取文件失败: {e}")))
    })
    .await
    .map_err(|e| AppError::config(format!("读取文件任务失败: {e}")))?
}

const MAX_IMAGE_FILE_BYTES: u64 = 15 * 1024 * 1024;

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn read_image_data_url(
    state: State<'_, AppState>,
    file_path: String,
) -> Result<String, AppError> {
    let authorized_path = state.verify_readable_file(&file_path)?;
    let mime = match authorized_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("bmp") => "image/bmp",
        _ => {
            return Err(AppError::config(
                "仅支持 PNG / JPG / WebP / GIF / BMP 格式图片",
            ));
        }
    };

    tokio::task::spawn_blocking(move || {
        let meta = fs::metadata(&authorized_path)
            .map_err(|e| AppError::config(format!("读取图片信息失败: {e}")))?;
        if meta.len() > MAX_IMAGE_FILE_BYTES {
            return Err(AppError::config("单张图片大小不能超过 15 MB"));
        }
        let bytes = fs::read(&authorized_path)
            .map_err(|e| AppError::config(format!("读取图片失败: {e}")))?;
        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        Ok(format!("data:{mime};base64,{encoded}"))
    })
    .await
    .map_err(|e| AppError::config(format!("读取图片任务失败: {e}")))?
}
