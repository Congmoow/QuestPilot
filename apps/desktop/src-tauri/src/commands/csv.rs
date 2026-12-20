use std::fs;

use qp_domain::{AppError, CreateQuestionInput, ImportResult};
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::csv_tools::{self, CsvParseResult};
use crate::security::read_text_file_limited;
use crate::state::AppState;

use super::FileSaveResult;

const MAX_CSV_FILE_BYTES: u64 = 20 * 1024 * 1024;

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, window), err)]
pub async fn csv_select_file(
    state: State<'_, AppState>,
    window: WebviewWindow,
) -> Result<Option<String>, AppError> {
    let selected = tokio::task::spawn_blocking(move || {
        let file_path = window
            .dialog()
            .file()
            .add_filter("CSV 文件", &["csv"])
            .blocking_pick_file();
        Ok::<Option<String>, AppError>(file_path.map(|path| path.to_string()))
    })
    .await
    .map_err(|e| AppError::config(format!("选择 CSV 文件任务失败: {e}")))??;

    if let Some(ref path) = selected {
        state.authorize_readable_path(path);
    }
    Ok(selected)
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(window), err)]
pub async fn csv_download_template(window: WebviewWindow) -> Result<FileSaveResult, AppError> {
    tokio::task::spawn_blocking(move || {
        let Some(file_path) = window
            .dialog()
            .file()
            .add_filter("CSV 文件", &["csv"])
            .set_file_name("题目导入模板.csv")
            .blocking_save_file()
        else {
            return Ok(FileSaveResult {
                success: false,
                cancelled: Some(true),
                file_path: None,
                count: None,
            });
        };

        let content = csv_tools::generate_template().map_err(AppError::config)?;
        let file_path = file_path.to_string();
        fs::write(&file_path, format!("\u{feff}{content}"))
            .map_err(|e| AppError::config(format!("保存 CSV 模板失败: {e}")))?;

        Ok(FileSaveResult {
            success: true,
            cancelled: None,
            file_path: Some(file_path),
            count: None,
        })
    })
    .await
    .map_err(|e| AppError::config(format!("导出 CSV 模板任务失败: {e}")))?
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn csv_parse_file(
    state: State<'_, AppState>,
    file_path: String,
) -> Result<CsvParseResult, AppError> {
    let authorized_path = state.verify_readable_file(&file_path)?;
    tokio::task::spawn_blocking(move || {
        let content = read_text_file_limited(&authorized_path, MAX_CSV_FILE_BYTES, "CSV 文件")?;
        csv_tools::parse_csv_content(content.as_str()).map_err(AppError::config)
    })
    .await
    .map_err(|e| AppError::config(format!("解析 CSV 任务失败: {e}")))?
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, questions), err)]
pub async fn csv_import(
    state: State<'_, AppState>,
    bank_id: i64,
    questions: Vec<CreateQuestionInput>,
) -> Result<ImportResult, AppError> {
    state
        .services()
        .await
        .import_questions(bank_id, questions)
        .await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, window), err)]
pub async fn csv_export(
    state: State<'_, AppState>,
    window: WebviewWindow,
    bank_id: i64,
) -> Result<FileSaveResult, AppError> {
    let (bank_name, questions) = state.services().await.prepare_export(bank_id).await?;

    tokio::task::spawn_blocking(move || {
        let Some(file_path) = window
            .dialog()
            .file()
            .add_filter("CSV 文件", &["csv"])
            .set_file_name(format!("{bank_name}.csv"))
            .blocking_save_file()
        else {
            return Ok(FileSaveResult {
                success: false,
                cancelled: Some(true),
                file_path: None,
                count: None,
            });
        };

        let content = csv_tools::export_questions_to_csv(&questions).map_err(AppError::config)?;
        let file_path = file_path.to_string();
        fs::write(&file_path, format!("\u{feff}{content}"))
            .map_err(|e| AppError::config(format!("保存 CSV 文件失败: {e}")))?;

        Ok(FileSaveResult {
            success: true,
            cancelled: None,
            file_path: Some(file_path),
            count: Some(questions.len()),
        })
    })
    .await
    .map_err(|e| AppError::config(format!("导出 CSV 任务失败: {e}")))?
}
