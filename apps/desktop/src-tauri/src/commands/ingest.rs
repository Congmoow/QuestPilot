use std::fs;

use base64::Engine;
use qp_domain::AppError;
use qp_ingest::{
    DocumentExtractResult, IngestParseResult, extract_document_bytes, parse_document_bytes,
};
use qp_store::export_anki_apkg;
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::security::read_file_bytes_limited;
use crate::state::AppState;

use super::FileSaveResult;

const MAX_DOCUMENT_FILE_BYTES: u64 = 50 * 1024 * 1024;
const MAX_DOCUMENT_UPLOAD_BYTES: usize = 30 * 1024 * 1024;
const MAX_DOCUMENT_BASE64_BYTES: usize = 42 * 1024 * 1024;

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, window), err)]
pub async fn ingest_select_file(
    state: State<'_, AppState>,
    window: WebviewWindow,
) -> Result<Option<String>, AppError> {
    let selected = tokio::task::spawn_blocking(move || {
        let file_path = window
            .dialog()
            .file()
            .add_filter(
                "Word / PDF / Excel 题库文档",
                &["docx", "doc", "pdf", "xlsx", "xlsm", "xls", "xlsb", "ods"],
            )
            .blocking_pick_file();
        Ok::<Option<String>, AppError>(file_path.map(|path| path.to_string()))
    })
    .await
    .map_err(|e| AppError::config(format!("选择文档文件任务失败: {e}")))??;

    if let Some(ref path) = selected {
        state.authorize_readable_path(path);
    }
    Ok(selected)
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn ingest_parse_file(
    state: State<'_, AppState>,
    file_path: String,
) -> Result<IngestParseResult, AppError> {
    let authorized_path = state.verify_readable_file(&file_path)?;
    tokio::task::spawn_blocking(move || {
        let bytes = read_file_bytes_limited(&authorized_path, MAX_DOCUMENT_FILE_BYTES, "单个文档")?;
        let file_name = authorized_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("document");
        parse_document_bytes(file_name, &bytes).map_err(AppError::config)
    })
    .await
    .map_err(|e| AppError::config(format!("解析文档任务失败: {e}")))?
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn document_extract_file(
    state: State<'_, AppState>,
    file_path: String,
) -> Result<DocumentExtractResult, AppError> {
    let authorized_path = state.verify_readable_file(&file_path)?;
    tokio::task::spawn_blocking(move || {
        let bytes = read_file_bytes_limited(&authorized_path, MAX_DOCUMENT_FILE_BYTES, "单个文档")?;
        let file_name = authorized_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("document");
        extract_document_bytes(file_name, &bytes).map_err(AppError::config)
    })
    .await
    .map_err(|e| AppError::config(format!("提取文档内容任务失败: {e}")))?
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(data_base64), err)]
pub async fn document_extract_bytes(
    file_name: String,
    data_base64: String,
) -> Result<DocumentExtractResult, AppError> {
    let trimmed = data_base64.trim();
    let payload = trimmed
        .strip_prefix("data:")
        .and_then(|rest| rest.split_once(',').map(|(_, b64)| b64))
        .unwrap_or(trimmed);

    if payload.len() > MAX_DOCUMENT_BASE64_BYTES {
        return Err(AppError::config("单个上传文档大小不能超过 30 MB"));
    }

    let payload_owned = payload.to_string();
    tokio::task::spawn_blocking(move || {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(payload_owned.as_bytes())
            .map_err(|e| AppError::config(format!("解码上传文件内容失败: {e}")))?;
        if bytes.len() > MAX_DOCUMENT_UPLOAD_BYTES {
            return Err(AppError::config("单个上传文档大小不能超过 30 MB"));
        }
        extract_document_bytes(&file_name, &bytes).map_err(AppError::config)
    })
    .await
    .map_err(|e| AppError::config(format!("提取上传文档内容任务失败: {e}")))?
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, window), err)]
pub async fn anki_export_apkg(
    state: State<'_, AppState>,
    window: WebviewWindow,
    bank_id: i64,
) -> Result<FileSaveResult, AppError> {
    let (bank_name, questions) = state.services().await.prepare_export(bank_id).await?;
    let count = questions.len();
    let apkg_bytes = export_anki_apkg(&bank_name, &questions).await?;

    tokio::task::spawn_blocking(move || {
        let Some(file_path) = window
            .dialog()
            .file()
            .add_filter("Anki 牌组包", &["apkg"])
            .set_file_name(format!("{bank_name}.apkg"))
            .blocking_save_file()
        else {
            return Ok(FileSaveResult {
                success: false,
                cancelled: Some(true),
                file_path: None,
                count: None,
            });
        };

        let path_str = file_path.to_string();
        fs::write(&path_str, apkg_bytes)
            .map_err(|e| AppError::config(format!("保存 Anki .apkg 文件失败: {e}")))?;

        Ok(FileSaveResult {
            success: true,
            cancelled: None,
            file_path: Some(path_str),
            count: Some(count),
        })
    })
    .await
    .map_err(|e| AppError::config(format!("导出 Anki 牌组任务失败: {e}")))?
}
