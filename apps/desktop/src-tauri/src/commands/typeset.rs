use std::collections::HashSet;
use std::fs;

use qp_domain::AppError;
use qp_typeset::{
    PdfEngineKind, TypesetAnswerMode, TypesetExportFormat, TypesetPreview, TypesetRequest,
    TypesetTemplate, build_preview, render_pdf_bytes_best, render_print_html, render_typst_source,
};
use serde::Deserialize;
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::state::AppState;

use super::FileSaveResult;

#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TypesetExportOptions {
    pub bank_id: i64,
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub template: TypesetTemplate,
    pub answer_mode: TypesetAnswerMode,
    pub show_sealing_line: bool,
    pub format: Option<TypesetExportFormat>,
    pub question_ids: Option<Vec<i64>>,
}

async fn build_typeset_request(
    state: &AppState,
    options: &TypesetExportOptions,
) -> Result<(String, TypesetRequest), AppError> {
    let (bank_name, mut questions) = state
        .services()
        .await
        .prepare_export(options.bank_id)
        .await?;
    if let Some(ids) = options.question_ids.as_ref().filter(|v| !v.is_empty()) {
        let allowed: HashSet<i64> = ids.iter().copied().collect();
        questions.retain(|q| allowed.contains(&q.id));
    }
    if questions.is_empty() {
        return Err(AppError::config("没有可排版的题目"));
    }

    let title = options
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| bank_name.clone());

    let req = TypesetRequest {
        title: title.clone(),
        subtitle: options.subtitle.clone(),
        template: options.template,
        answer_mode: options.answer_mode,
        show_sealing_line: options.show_sealing_line,
        questions,
        media_dir: Some(state.media_dir()),
    };
    Ok((title, req))
}

pub async fn preview_bank_with_state(
    state: &AppState,
    options: TypesetExportOptions,
) -> Result<TypesetPreview, AppError> {
    let (_title, req) = build_typeset_request(state, &options).await?;
    tokio::task::spawn_blocking(move || build_preview(&req))
        .await
        .map_err(|e| AppError::config(format!("生成排版预览失败: {e}")))
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn typeset_preview_bank(
    state: State<'_, AppState>,
    options: TypesetExportOptions,
) -> Result<TypesetPreview, AppError> {
    preview_bank_with_state(state.inner(), options).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, window), err)]
pub async fn typeset_export_bank(
    state: State<'_, AppState>,
    window: WebviewWindow,
    options: TypesetExportOptions,
) -> Result<FileSaveResult, AppError> {
    let (title, req) = build_typeset_request(&state, &options).await?;
    let format = options.format.unwrap_or(TypesetExportFormat::Pdf);
    let question_count = req.questions.len();

    tokio::task::spawn_blocking(move || {
        let (filter_name, ext) = match format {
            TypesetExportFormat::Pdf => ("PDF 试卷文档", "pdf"),
            TypesetExportFormat::Typst => ("Typst 排版源码", "typ"),
            TypesetExportFormat::Html => ("可打印 HTML 试卷", "html"),
        };

        let Some(file_path) = window
            .dialog()
            .file()
            .add_filter(filter_name, &[ext])
            .set_file_name(format!("{title}.{ext}"))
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
        match format {
            TypesetExportFormat::Pdf => {
                let output = render_pdf_bytes_best(&req);
                if let Some(reason) = output.fallback_reason.as_deref() {
                    tracing::warn!(
                        engine = ?output.engine,
                        reason,
                        "Typst 嵌入式排版回退至内置 PDF 引擎"
                    );
                } else {
                    tracing::info!(
                        engine = ?output.engine,
                        pages = ?output.page_count,
                        bytes = output.bytes.len(),
                        used_typst = matches!(output.engine, PdfEngineKind::Typst),
                        "离线 PDF 试卷导出完成"
                    );
                }
                fs::write(&path_str, output.bytes)
                    .map_err(|e| AppError::config(format!("写入 PDF 试卷失败: {e}")))?;
            }
            TypesetExportFormat::Typst => {
                let source = render_typst_source(&req);
                fs::write(&path_str, source.as_bytes())
                    .map_err(|e| AppError::config(format!("写入 Typst 源码失败: {e}")))?;
            }
            TypesetExportFormat::Html => {
                let html = render_print_html(&req);
                fs::write(&path_str, html.as_bytes())
                    .map_err(|e| AppError::config(format!("写入 HTML 试卷失败: {e}")))?;
            }
        }

        Ok(FileSaveResult {
            success: true,
            cancelled: None,
            file_path: Some(path_str),
            count: Some(question_count),
        })
    })
    .await
    .map_err(|e| AppError::config(format!("导出排版试卷任务失败: {e}")))?
}
