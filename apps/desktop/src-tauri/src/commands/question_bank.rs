use qp_domain::{AppError, CreateQuestionBankInput, QuestionBank};
use tauri::State;

use crate::state::AppState;

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_bank_create(
    state: State<'_, AppState>,
    data: CreateQuestionBankInput,
) -> Result<QuestionBank, AppError> {
    state.services().await.create_bank(data).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_bank_get_all(
    state: State<'_, AppState>,
) -> Result<Vec<QuestionBank>, AppError> {
    state.services().await.list_banks().await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_bank_get_by_id(
    state: State<'_, AppState>,
    id: i64,
) -> Result<Option<QuestionBank>, AppError> {
    state.services().await.get_bank(id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_bank_update(
    state: State<'_, AppState>,
    id: i64,
    data: CreateQuestionBankInput,
) -> Result<Option<QuestionBank>, AppError> {
    state.services().await.update_bank(id, data).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_bank_delete(state: State<'_, AppState>, id: i64) -> Result<(), AppError> {
    state.services().await.delete_bank(id).await
}
