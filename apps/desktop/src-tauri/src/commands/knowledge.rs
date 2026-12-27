//! 知识点管理、题目关联和掌握度查询，由桌面和开发桥共享处理器。

use qp_domain::{
    AppError, AutoKnowledgeAssignment, AutoKnowledgeResult, BankKnowledgeOverview,
    KnowledgeMastery, KnowledgePoint, QuestionKnowledgeLink,
};
use tauri::State;

use crate::state::AppState;

use super::SuccessResult;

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
