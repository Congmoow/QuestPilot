use base64::Engine;
use qp_domain::{AppError, ErrorCode};
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::security::{read_file_bytes_limited, read_text_file_limited};
use crate::state::AppState;
use crate::toml_tools::{self, TomlParseResult};

const MAX_TOML_FILE_BYTES: u64 = 10 * 1024 * 1024;
const MAX_TEXT_FILE_BYTES: u64 = 20 * 1024 * 1024;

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
    .map_err(|e| AppError::internal(format!("选择 TOML 文件任务失败: {e}")))??;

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
        let content = read_text_file_limited(&authorized_path, MAX_TOML_FILE_BYTES, "TOML 文件")?;
        toml_tools::parse_toml_content(content.as_str()).map_err(|_| {
            AppError::validation(
                ErrorCode::ValidationFailed,
                "TOML 内容格式无效，请检查字段和语法",
            )
        })
    })
    .await
    .map_err(|e| AppError::internal(format!("解析 TOML 任务失败: {e}")))?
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
        read_text_file_limited(&authorized_path, MAX_TEXT_FILE_BYTES, "文本文件")
    })
    .await
    .map_err(|e| AppError::internal(format!("读取文件任务失败: {e}")))?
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
            return Err(AppError::validation(
                ErrorCode::ValidationFailed,
                "仅支持 PNG / JPG / WebP / GIF / BMP 格式图片",
            ));
        }
    };

    tokio::task::spawn_blocking(move || {
        let bytes = read_file_bytes_limited(&authorized_path, MAX_IMAGE_FILE_BYTES, "单张图片")?;
        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        Ok(format!("data:{mime};base64,{encoded}"))
    })
    .await
    .map_err(|e| AppError::internal(format!("读取图片任务失败: {e}")))?
}
