use qp_domain::{
    AppError, DailyActivityPoint, DueReviewItem, FsrsForecastDay, FsrsOptimizationResult,
    FsrsRating, FsrsReviewOutcome, KnowledgeMastery, KnowledgePoint, SemanticDedupResult,
    SimilarQuestion,
};
use tauri::State;

use crate::state::AppState;

use super::SuccessResult;

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn review_get_due_queue(
    state: State<'_, AppState>,
    bank_id: Option<i64>,
    limit: Option<u32>,
) -> Result<Vec<DueReviewItem>, AppError> {
    state
        .services()
        .await
        .get_due_review_queue(bank_id, limit)
        .await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn review_submit_rating(
    state: State<'_, AppState>,
    question_id: i64,
    rating: FsrsRating,
) -> Result<FsrsReviewOutcome, AppError> {
    state
        .services()
        .await
        .submit_review_rating(question_id, rating)
        .await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn review_get_forecast(
    state: State<'_, AppState>,
    bank_id: Option<i64>,
    days: Option<u32>,
) -> Result<Vec<FsrsForecastDay>, AppError> {
    state
        .services()
        .await
        .get_review_forecast(bank_id, days)
        .await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn review_optimize_parameters(
    state: State<'_, AppState>,
) -> Result<FsrsOptimizationResult, AppError> {
    state.services().await.optimize_fsrs_parameters().await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn stats_get_activity_heatmap(
    state: State<'_, AppState>,
    days: Option<u32>,
) -> Result<Vec<DailyActivityPoint>, AppError> {
    state.services().await.get_activity_heatmap(days).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn knowledge_point_list(
    state: State<'_, AppState>,
    bank_id: i64,
) -> Result<Vec<KnowledgePoint>, AppError> {
    state.services().await.list_knowledge_points(bank_id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn knowledge_point_create(
    state: State<'_, AppState>,
    bank_id: i64,
    name: String,
    parent_id: Option<i64>,
) -> Result<KnowledgePoint, AppError> {
    state
        .services()
        .await
        .create_knowledge_point(bank_id, name, parent_id)
        .await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn knowledge_point_delete(
    state: State<'_, AppState>,
    id: i64,
) -> Result<SuccessResult, AppError> {
    state.services().await.delete_knowledge_point(id).await?;
    Ok(SuccessResult::ok())
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn knowledge_point_link_question(
    state: State<'_, AppState>,
    question_id: i64,
    kp_ids: Vec<i64>,
) -> Result<SuccessResult, AppError> {
    state
        .services()
        .await
        .link_question_knowledge_points(question_id, kp_ids)
        .await?;
    Ok(SuccessResult::ok())
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn knowledge_point_get_mastery(
    state: State<'_, AppState>,
    bank_id: Option<i64>,
) -> Result<Vec<KnowledgeMastery>, AppError> {
    state.services().await.get_knowledge_mastery(bank_id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_find_semantic_duplicates(
    state: State<'_, AppState>,
    bank_id: i64,
    threshold: Option<f64>,
) -> Result<SemanticDedupResult, AppError> {
    state
        .services()
        .await
        .find_semantic_duplicates(bank_id, threshold)
        .await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_find_similar(
    state: State<'_, AppState>,
    question_id: i64,
    limit: Option<u32>,
) -> Result<Vec<SimilarQuestion>, AppError> {
    state
        .services()
        .await
        .find_similar_questions(question_id, limit)
        .await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_search_semantic(
    state: State<'_, AppState>,
    bank_id: Option<i64>,
    query: String,
    limit: Option<u32>,
) -> Result<Vec<SimilarQuestion>, AppError> {
    state
        .services()
        .await
        .search_questions_semantic(bank_id, query, limit)
        .await
}
