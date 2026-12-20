use qp_domain::{
    AppError, PracticeFinishInput, PracticeRecord, PracticeRecordInput, PracticeStats,
};
use tauri::State;

use crate::state::AppState;

use super::SuccessResult;

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn practice_save_record(
    state: State<'_, AppState>,
    record: PracticeRecordInput,
) -> Result<SuccessResult, AppError> {
    state.services().await.save_practice_record(record).await?;
    Ok(SuccessResult::ok())
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, input), err)]
pub async fn practice_finish_session(
    state: State<'_, AppState>,
    input: PracticeFinishInput,
) -> Result<SuccessResult, AppError> {
    state
        .services()
        .await
        .finish_practice_session(input)
        .await?;
    Ok(SuccessResult::ok())
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn practice_get_records(
    state: State<'_, AppState>,
    bank_id: i64,
    limit: Option<u32>,
) -> Result<Vec<PracticeRecord>, AppError> {
    state
        .services()
        .await
        .get_practice_records(bank_id, limit)
        .await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn practice_get_all_stats(
    state: State<'_, AppState>,
) -> Result<Vec<PracticeStats>, AppError> {
    state.services().await.get_all_practice_stats().await
}
