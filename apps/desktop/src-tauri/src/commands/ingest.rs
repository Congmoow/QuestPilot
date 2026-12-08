use std::fs;

use qp_domain::AppError;
use qp_ingest::{IngestParseResult, export_anki_apkg, parse_document_file};
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::state::AppState;

use super::FileSaveResult;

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
            .add_filter("Word / Excel 题库文档", &["docx", "xlsx"])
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
        parse_document_file(&authorized_path).map_err(AppError::config)
    })
    .await
    .map_err(|e| AppError::config(format!("解析文档任务失败: {e}")))?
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
