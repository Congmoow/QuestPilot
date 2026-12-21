use qp_domain::{
    AppError, PracticeFinishInput, PracticeRecord, PracticeRecordInput, PracticeStats,
};
use tauri::State;

use crate::state::AppState;

use super::SuccessResult;

pub(crate) async fn save_record_with_state(
    state: &AppState,
    record: PracticeRecordInput,
) -> Result<SuccessResult, AppError> {
    state.services().await.save_practice_record(record).await?;
    Ok(SuccessResult::ok())
}

pub(crate) async fn finish_session_with_state(
    state: &AppState,
    input: PracticeFinishInput,
) -> Result<SuccessResult, AppError> {
    state
        .services()
        .await
        .finish_practice_session(input)
        .await?;
    Ok(SuccessResult::ok())
}

pub(crate) async fn get_records_with_state(
    state: &AppState,
    bank_id: i64,
    limit: Option<u32>,
) -> Result<Vec<PracticeRecord>, AppError> {
    state
        .services()
        .await
        .get_practice_records(bank_id, limit)
        .await
}

pub(crate) async fn get_all_stats_with_state(
    state: &AppState,
) -> Result<Vec<PracticeStats>, AppError> {
    state.services().await.get_all_practice_stats().await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn practice_save_record(
    state: State<'_, AppState>,
    record: PracticeRecordInput,
) -> Result<SuccessResult, AppError> {
    save_record_with_state(state.inner(), record).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, input), err)]
pub async fn practice_finish_session(
    state: State<'_, AppState>,
    input: PracticeFinishInput,
) -> Result<SuccessResult, AppError> {
    finish_session_with_state(state.inner(), input).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn practice_get_records(
    state: State<'_, AppState>,
    bank_id: i64,
    limit: Option<u32>,
) -> Result<Vec<PracticeRecord>, AppError> {
    get_records_with_state(state.inner(), bank_id, limit).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn practice_get_all_stats(
    state: State<'_, AppState>,
) -> Result<Vec<PracticeStats>, AppError> {
    get_all_stats_with_state(state.inner()).await
}
