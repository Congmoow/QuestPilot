use qp_domain::{
    AppError, DueReviewItem, FsrsForecastDay, FsrsOptimizationResult, FsrsRating, FsrsReviewOutcome,
};
use tauri::State;

use crate::state::AppState;

pub(crate) async fn get_due_queue_with_state(
    state: &AppState,
    bank_id: Option<i64>,
    limit: Option<u32>,
) -> Result<Vec<DueReviewItem>, AppError> {
    state
        .services()
        .await
        .get_due_review_queue(bank_id, limit)
        .await
}

pub(crate) async fn submit_rating_with_state(
    state: &AppState,
    question_id: i64,
    rating: FsrsRating,
) -> Result<FsrsReviewOutcome, AppError> {
    state
        .services()
        .await
        .submit_review_rating(question_id, rating)
        .await
}

pub(crate) async fn get_forecast_with_state(
    state: &AppState,
    bank_id: Option<i64>,
    days: Option<u32>,
) -> Result<Vec<FsrsForecastDay>, AppError> {
    state
        .services()
        .await
        .get_review_forecast(bank_id, days)
        .await
}

pub(crate) async fn optimize_parameters_with_state(
    state: &AppState,
) -> Result<FsrsOptimizationResult, AppError> {
    state.services().await.optimize_fsrs_parameters().await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn review_get_due_queue(
    state: State<'_, AppState>,
    bank_id: Option<i64>,
    limit: Option<u32>,
) -> Result<Vec<DueReviewItem>, AppError> {
    get_due_queue_with_state(state.inner(), bank_id, limit).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn review_submit_rating(
    state: State<'_, AppState>,
    question_id: i64,
    rating: FsrsRating,
) -> Result<FsrsReviewOutcome, AppError> {
    submit_rating_with_state(state.inner(), question_id, rating).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn review_get_forecast(
    state: State<'_, AppState>,
    bank_id: Option<i64>,
    days: Option<u32>,
) -> Result<Vec<FsrsForecastDay>, AppError> {
    get_forecast_with_state(state.inner(), bank_id, days).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn review_optimize_parameters(
    state: State<'_, AppState>,
) -> Result<FsrsOptimizationResult, AppError> {
    optimize_parameters_with_state(state.inner()).await
}
