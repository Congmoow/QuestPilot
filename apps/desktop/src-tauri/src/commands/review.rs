use qp_domain::{
    AppError, AutoKnowledgeAssignment, AutoKnowledgeResult, BankKnowledgeOverview,
    DailyActivityPoint, DueReviewItem, FsrsForecastDay, FsrsOptimizationResult, FsrsRating,
    FsrsReviewOutcome, KnowledgeMastery, KnowledgePoint, QuestionKnowledgeLink,
    SemanticDedupResult, SimilarQuestion,
};
use tauri::State;

use crate::state::AppState;

use super::SuccessResult;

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

pub(crate) async fn get_activity_heatmap_with_state(
    state: &AppState,
    days: Option<u32>,
) -> Result<Vec<DailyActivityPoint>, AppError> {
    state.services().await.get_activity_heatmap(days).await
}

pub(crate) async fn kp_list_with_state(
    state: &AppState,
    bank_id: i64,
) -> Result<Vec<KnowledgePoint>, AppError> {
    state.services().await.list_knowledge_points(bank_id).await
}

pub(crate) async fn kp_create_with_state(
    state: &AppState,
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

pub(crate) async fn kp_delete_with_state(
    state: &AppState,
    id: i64,
) -> Result<SuccessResult, AppError> {
    state.services().await.delete_knowledge_point(id).await?;
    Ok(SuccessResult::ok())
}

pub(crate) async fn kp_link_question_with_state(
    state: &AppState,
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

pub(crate) async fn kp_get_mastery_with_state(
    state: &AppState,
    bank_id: Option<i64>,
) -> Result<Vec<KnowledgeMastery>, AppError> {
    state.services().await.get_knowledge_mastery(bank_id).await
}

pub(crate) async fn kp_rename_with_state(
    state: &AppState,
    id: i64,
    name: String,
) -> Result<KnowledgePoint, AppError> {
    state
        .services()
        .await
        .rename_knowledge_point(id, name)
        .await
}

pub(crate) async fn kp_merge_with_state(
    state: &AppState,
    source_id: i64,
    target_id: i64,
) -> Result<KnowledgePoint, AppError> {
    state
        .services()
        .await
        .merge_knowledge_points(source_id, target_id)
        .await
}

pub(crate) async fn kp_list_question_links_with_state(
    state: &AppState,
    bank_id: i64,
) -> Result<Vec<QuestionKnowledgeLink>, AppError> {
    state
        .services()
        .await
        .list_bank_question_knowledge_links(bank_id)
        .await
}

pub(crate) async fn kp_get_bank_overview_with_state(
    state: &AppState,
    bank_id: i64,
) -> Result<BankKnowledgeOverview, AppError> {
    state
        .services()
        .await
        .get_bank_knowledge_overview(bank_id)
        .await
}

pub(crate) async fn kp_auto_classify_local_with_state(
    state: &AppState,
    bank_id: i64,
    force_rebuild: Option<bool>,
) -> Result<AutoKnowledgeResult, AppError> {
    state
        .services()
        .await
        .auto_classify_bank_local(bank_id, force_rebuild.unwrap_or(false))
        .await
}

pub(crate) async fn kp_apply_ai_taxonomy_with_state(
    state: &AppState,
    bank_id: i64,
    assignments: Vec<AutoKnowledgeAssignment>,
    replace_auto: Option<bool>,
) -> Result<AutoKnowledgeResult, AppError> {
    state
        .services()
        .await
        .apply_ai_knowledge_taxonomy(bank_id, assignments, replace_auto.unwrap_or(true))
        .await
}

pub(crate) async fn get_auto_knowledge_ai_enabled_with_state(
    state: &AppState,
) -> Result<bool, AppError> {
    state.services().await.get_auto_knowledge_ai_enabled().await
}

pub(crate) async fn set_auto_knowledge_ai_enabled_with_state(
    state: &AppState,
    enabled: bool,
) -> Result<bool, AppError> {
    state
        .services()
        .await
        .set_auto_knowledge_ai_enabled(enabled)
        .await
}

pub(crate) async fn find_semantic_duplicates_with_state(
    state: &AppState,
    bank_id: i64,
    threshold: Option<f64>,
) -> Result<SemanticDedupResult, AppError> {
    state
        .services()
        .await
        .find_semantic_duplicates(bank_id, threshold)
        .await
}

pub(crate) async fn find_similar_with_state(
    state: &AppState,
    question_id: i64,
    limit: Option<u32>,
) -> Result<Vec<SimilarQuestion>, AppError> {
    state
        .services()
        .await
        .find_similar_questions(question_id, limit)
        .await
}

pub(crate) async fn search_semantic_with_state(
    state: &AppState,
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

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn stats_get_activity_heatmap(
    state: State<'_, AppState>,
    days: Option<u32>,
) -> Result<Vec<DailyActivityPoint>, AppError> {
    get_activity_heatmap_with_state(state.inner(), days).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn knowledge_point_list(
    state: State<'_, AppState>,
    bank_id: i64,
) -> Result<Vec<KnowledgePoint>, AppError> {
    kp_list_with_state(state.inner(), bank_id).await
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
    kp_create_with_state(state.inner(), bank_id, name, parent_id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn knowledge_point_delete(
    state: State<'_, AppState>,
    id: i64,
) -> Result<SuccessResult, AppError> {
    kp_delete_with_state(state.inner(), id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn knowledge_point_link_question(
    state: State<'_, AppState>,
    question_id: i64,
    kp_ids: Vec<i64>,
) -> Result<SuccessResult, AppError> {
    kp_link_question_with_state(state.inner(), question_id, kp_ids).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn knowledge_point_get_mastery(
    state: State<'_, AppState>,
    bank_id: Option<i64>,
) -> Result<Vec<KnowledgeMastery>, AppError> {
    kp_get_mastery_with_state(state.inner(), bank_id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn knowledge_point_rename(
    state: State<'_, AppState>,
    id: i64,
    name: String,
) -> Result<KnowledgePoint, AppError> {
    kp_rename_with_state(state.inner(), id, name).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn knowledge_point_merge(
    state: State<'_, AppState>,
    source_id: i64,
    target_id: i64,
) -> Result<KnowledgePoint, AppError> {
    kp_merge_with_state(state.inner(), source_id, target_id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn knowledge_point_list_question_links(
    state: State<'_, AppState>,
    bank_id: i64,
) -> Result<Vec<QuestionKnowledgeLink>, AppError> {
    kp_list_question_links_with_state(state.inner(), bank_id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn knowledge_point_get_bank_overview(
    state: State<'_, AppState>,
    bank_id: i64,
) -> Result<BankKnowledgeOverview, AppError> {
    kp_get_bank_overview_with_state(state.inner(), bank_id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn knowledge_point_auto_classify_local(
    state: State<'_, AppState>,
    bank_id: i64,
    force_rebuild: Option<bool>,
) -> Result<AutoKnowledgeResult, AppError> {
    kp_auto_classify_local_with_state(state.inner(), bank_id, force_rebuild).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, assignments), err)]
pub async fn knowledge_point_apply_ai_taxonomy(
    state: State<'_, AppState>,
    bank_id: i64,
    assignments: Vec<AutoKnowledgeAssignment>,
    replace_auto: Option<bool>,
) -> Result<AutoKnowledgeResult, AppError> {
    kp_apply_ai_taxonomy_with_state(state.inner(), bank_id, assignments, replace_auto).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn settings_get_auto_knowledge_ai_enabled(
    state: State<'_, AppState>,
) -> Result<bool, AppError> {
    get_auto_knowledge_ai_enabled_with_state(state.inner()).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn settings_set_auto_knowledge_ai_enabled(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<bool, AppError> {
    set_auto_knowledge_ai_enabled_with_state(state.inner(), enabled).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_find_semantic_duplicates(
    state: State<'_, AppState>,
    bank_id: i64,
    threshold: Option<f64>,
) -> Result<SemanticDedupResult, AppError> {
    find_semantic_duplicates_with_state(state.inner(), bank_id, threshold).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_find_similar(
    state: State<'_, AppState>,
    question_id: i64,
    limit: Option<u32>,
) -> Result<Vec<SimilarQuestion>, AppError> {
    find_similar_with_state(state.inner(), question_id, limit).await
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
    search_semantic_with_state(state.inner(), bank_id, query, limit).await
}
