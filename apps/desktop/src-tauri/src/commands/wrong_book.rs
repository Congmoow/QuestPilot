use qp_domain::{AppError, Question, WrongBookCount, WrongBookItem, WrongBookPracticeResult};
use tauri::State;

use crate::state::AppState;

use super::{SuccessResult, question::total_pages};

#[derive(Debug, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PaginatedWrongBookItems {
    pub data: Vec<WrongBookItem>,
    pub total: i64,
    pub page: u32,
    pub page_size: u32,
    pub total_pages: u32,
}

fn paginated_wrong_book_items(
    data: Vec<WrongBookItem>,
    total: i64,
    page: u32,
    page_size: u32,
) -> PaginatedWrongBookItems {
    PaginatedWrongBookItems {
        data,
        total,
        page,
        page_size,
        total_pages: total_pages(total, page_size),
    }
}

pub(crate) async fn get_counts_by_bank_with_state(
    state: &AppState,
) -> Result<Vec<WrongBookCount>, AppError> {
    state.services().await.get_wrong_book_counts().await
}

pub(crate) async fn get_items_with_state(
    state: &AppState,
    bank_id: Option<i64>,
    page: Option<u32>,
    page_size: Option<u32>,
) -> Result<PaginatedWrongBookItems, AppError> {
    let page = page.unwrap_or(1).max(1);
    let page_size = page_size.unwrap_or(20).clamp(1, 1000);
    let offset = (page - 1).saturating_mul(page_size);
    let (data, total) = state
        .services()
        .await
        .get_wrong_book_items(bank_id, offset, page_size)
        .await?;
    Ok(paginated_wrong_book_items(data, total, page, page_size))
}

pub(crate) async fn get_random_questions_with_state(
    state: &AppState,
    bank_id: Option<i64>,
    limit: Option<u32>,
) -> Result<Vec<Question>, AppError> {
    state
        .services()
        .await
        .get_wrong_book_random(bank_id, limit)
        .await
}

pub(crate) async fn update_from_practice_with_state(
    state: &AppState,
    results: Vec<WrongBookPracticeResult>,
    threshold: Option<i64>,
) -> Result<SuccessResult, AppError> {
    state
        .services()
        .await
        .update_wrong_book_from_practice(&results, threshold)
        .await?;
    Ok(SuccessResult::ok())
}

pub(crate) async fn remove_item_with_state(
    state: &AppState,
    question_id: i64,
) -> Result<SuccessResult, AppError> {
    state
        .services()
        .await
        .remove_wrong_book_item(question_id)
        .await?;
    Ok(SuccessResult::ok())
}

pub(crate) async fn clear_with_state(
    state: &AppState,
    bank_id: Option<i64>,
) -> Result<SuccessResult, AppError> {
    state.services().await.clear_wrong_book(bank_id).await?;
    Ok(SuccessResult::ok())
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn wrong_book_get_counts_by_bank(
    state: State<'_, AppState>,
) -> Result<Vec<WrongBookCount>, AppError> {
    get_counts_by_bank_with_state(state.inner()).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn wrong_book_get_items(
    state: State<'_, AppState>,
    bank_id: Option<i64>,
    page: Option<u32>,
    page_size: Option<u32>,
) -> Result<PaginatedWrongBookItems, AppError> {
    get_items_with_state(state.inner(), bank_id, page, page_size).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn wrong_book_get_random_questions(
    state: State<'_, AppState>,
    bank_id: Option<i64>,
    limit: Option<u32>,
) -> Result<Vec<Question>, AppError> {
    get_random_questions_with_state(state.inner(), bank_id, limit).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn wrong_book_update_from_practice(
    state: State<'_, AppState>,
    results: Vec<WrongBookPracticeResult>,
    threshold: Option<i64>,
) -> Result<SuccessResult, AppError> {
    update_from_practice_with_state(state.inner(), results, threshold).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn wrong_book_remove_item(
    state: State<'_, AppState>,
    question_id: i64,
) -> Result<SuccessResult, AppError> {
    remove_item_with_state(state.inner(), question_id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn wrong_book_clear(
    state: State<'_, AppState>,
    bank_id: Option<i64>,
) -> Result<SuccessResult, AppError> {
    clear_with_state(state.inner(), bank_id).await
}
