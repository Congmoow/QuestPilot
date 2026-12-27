use qp_domain::{
    AppError, CreateQuestionInput, DedupResult, ImportResult, Question, QuestionRevision,
    SemanticDedupResult, SimilarQuestion,
};
use tauri::State;

use crate::state::AppState;

#[derive(Debug, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PaginatedQuestions {
    pub data: Vec<Question>,
    pub total: i64,
    pub page: u32,
    pub page_size: u32,
    pub total_pages: u32,
}

pub fn total_pages(total: i64, page_size: u32) -> u32 {
    if page_size == 0 {
        0
    } else {
        ((total + i64::from(page_size) - 1) / i64::from(page_size)) as u32
    }
}

fn paginated_questions(
    data: Vec<Question>,
    total: i64,
    page: u32,
    page_size: u32,
) -> PaginatedQuestions {
    PaginatedQuestions {
        data,
        total,
        page,
        page_size,
        total_pages: total_pages(total, page_size),
    }
}

pub(crate) async fn create_with_state(
    state: &AppState,
    data: CreateQuestionInput,
    bank_id: i64,
) -> Result<Question, AppError> {
    state.services().await.create_question(bank_id, data).await
}

pub(crate) async fn create_batch_with_state(
    state: &AppState,
    bank_id: i64,
    questions: Vec<CreateQuestionInput>,
) -> Result<ImportResult, AppError> {
    state
        .services()
        .await
        .import_questions(bank_id, questions)
        .await
}

pub(crate) async fn get_by_bank_id_with_state(
    state: &AppState,
    bank_id: i64,
    page: Option<u32>,
    page_size: Option<u32>,
    question_type: Option<String>,
) -> Result<PaginatedQuestions, AppError> {
    let page = page.unwrap_or(1).max(1);
    let page_size = page_size.unwrap_or(20).clamp(1, 1000);
    let offset = (page - 1).saturating_mul(page_size);
    let (data, total) = state
        .services()
        .await
        .get_questions_paginated(bank_id, offset, page_size, question_type)
        .await?;
    Ok(paginated_questions(data, total, page, page_size))
}

pub(crate) async fn get_random_with_state(
    state: &AppState,
    bank_id: i64,
    limit: Option<u32>,
    question_type: Option<String>,
) -> Result<Vec<Question>, AppError> {
    state
        .services()
        .await
        .get_random_questions(bank_id, limit, question_type)
        .await
}

pub(crate) async fn get_by_id_with_state(
    state: &AppState,
    id: i64,
) -> Result<Option<Question>, AppError> {
    state.services().await.get_question_by_id(id).await
}

pub(crate) async fn update_with_state(
    state: &AppState,
    id: i64,
    data: CreateQuestionInput,
) -> Result<Option<Question>, AppError> {
    state.services().await.update_question(id, data).await
}

pub(crate) async fn delete_with_state(state: &AppState, ids: Vec<i64>) -> Result<(), AppError> {
    state.services().await.delete_questions(&ids).await
}

pub(crate) async fn restore_with_state(state: &AppState, ids: Vec<i64>) -> Result<u64, AppError> {
    state.services().await.restore_questions(&ids).await
}

pub(crate) async fn list_trash_with_state(
    state: &AppState,
    bank_id: Option<i64>,
) -> Result<Vec<Question>, AppError> {
    state.services().await.list_trash_questions(bank_id).await
}

pub(crate) async fn list_revisions_with_state(
    state: &AppState,
    question_id: i64,
) -> Result<Vec<QuestionRevision>, AppError> {
    state
        .services()
        .await
        .list_question_revisions(question_id)
        .await
}

pub(crate) async fn search_with_state(
    state: &AppState,
    bank_id: i64,
    keyword: String,
    page: Option<u32>,
    page_size: Option<u32>,
    question_type: Option<String>,
) -> Result<PaginatedQuestions, AppError> {
    let page = page.unwrap_or(1).max(1);
    let page_size = page_size.unwrap_or(20).clamp(1, 1000);
    let offset = (page - 1).saturating_mul(page_size);
    let (data, total) = state
        .services()
        .await
        .search_questions_paginated(bank_id, keyword, offset, page_size, question_type)
        .await?;
    Ok(paginated_questions(data, total, page, page_size))
}

pub(crate) async fn find_duplicates_with_state(
    state: &AppState,
    bank_id: i64,
) -> Result<DedupResult, AppError> {
    state.services().await.find_duplicates(bank_id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_create(
    state: State<'_, AppState>,
    data: CreateQuestionInput,
    bank_id: i64,
) -> Result<Question, AppError> {
    create_with_state(state.inner(), data, bank_id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, questions), err)]
pub async fn question_create_batch(
    state: State<'_, AppState>,
    bank_id: i64,
    questions: Vec<CreateQuestionInput>,
) -> Result<ImportResult, AppError> {
    create_batch_with_state(state.inner(), bank_id, questions).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_get_by_bank_id(
    state: State<'_, AppState>,
    bank_id: i64,
    page: Option<u32>,
    page_size: Option<u32>,
    question_type: Option<String>,
) -> Result<PaginatedQuestions, AppError> {
    get_by_bank_id_with_state(state.inner(), bank_id, page, page_size, question_type).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_get_random(
    state: State<'_, AppState>,
    bank_id: i64,
    limit: Option<u32>,
    question_type: Option<String>,
) -> Result<Vec<Question>, AppError> {
    get_random_with_state(state.inner(), bank_id, limit, question_type).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_get_by_id(
    state: State<'_, AppState>,
    id: i64,
) -> Result<Option<Question>, AppError> {
    get_by_id_with_state(state.inner(), id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_update(
    state: State<'_, AppState>,
    id: i64,
    data: CreateQuestionInput,
) -> Result<Option<Question>, AppError> {
    update_with_state(state.inner(), id, data).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_delete(state: State<'_, AppState>, ids: Vec<i64>) -> Result<(), AppError> {
    delete_with_state(state.inner(), ids).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_restore(state: State<'_, AppState>, ids: Vec<i64>) -> Result<u64, AppError> {
    restore_with_state(state.inner(), ids).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_list_trash(
    state: State<'_, AppState>,
    bank_id: Option<i64>,
) -> Result<Vec<Question>, AppError> {
    list_trash_with_state(state.inner(), bank_id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_list_revisions(
    state: State<'_, AppState>,
    question_id: i64,
) -> Result<Vec<QuestionRevision>, AppError> {
    list_revisions_with_state(state.inner(), question_id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_search(
    state: State<'_, AppState>,
    bank_id: i64,
    keyword: String,
    page: Option<u32>,
    page_size: Option<u32>,
    question_type: Option<String>,
) -> Result<PaginatedQuestions, AppError> {
    search_with_state(
        state.inner(),
        bank_id,
        keyword,
        page,
        page_size,
        question_type,
    )
    .await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn question_find_duplicates(
    state: State<'_, AppState>,
    bank_id: i64,
) -> Result<DedupResult, AppError> {
    find_duplicates_with_state(state.inner(), bank_id).await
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
