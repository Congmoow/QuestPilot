//! AI 问答只读本地题库与学情查询工具命令（供前端 Vercel AI SDK `streamText` Tool Calling 调用）。
//!
//! 安全与性能边界（按现代模型 >= 256K 上下文窗口基线设计）：
//! - 100% 只读，不提供任何写/删/改题库权限；
//! - 完整原题工具单次最多 100 题（检索/错题诊断最多 50 题），高密度大纲工具单页最多 300 题（精简题干 <= 160 字），兼顾大题库一步全览与响应延迟；
//! - 所有结构由 `tauri-specta` 自动导出为强类型 TypeScript 契约。

use std::collections::HashMap;

use qp_domain::{AppError, ErrorCode, Question};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;

use crate::state::AppState;

const MAX_TOOL_IDS: usize = 100;
const MAX_TOOL_PAGE_SIZE: u32 = 100;
const MAX_TOOL_SEARCH_LIMIT: u32 = 50;
const MAX_OUTLINE_PAGE_SIZE: u32 = 300;
const MAX_OUTLINE_STEM_CHARS: usize = 160;
const MAX_TOOL_STEM_CHARS: usize = 2000;
const MAX_TOOL_ANALYSIS_CHARS: usize = 1500;
const MAX_TOOL_OPTION_CHARS: usize = 400;
const MAX_TOOL_ANSWER_CHARS: usize = 800;

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiToolQuestionItem {
    pub id: i64,
    pub bank_id: i64,
    pub bank_name: String,
    #[serde(rename = "type")]
    pub question_type: String,
    pub content: String,
    pub options: Vec<String>,
    pub answer: String,
    pub analysis: Option<String>,
    pub has_analysis: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub similarity: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiToolSearchResult {
    pub query: String,
    pub engine: String,
    pub total_returned: u32,
    pub items: Vec<AiToolQuestionItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiToolQuestionPage {
    pub page: u32,
    pub page_size: u32,
    pub total: i64,
    pub has_more: bool,
    pub items: Vec<AiToolQuestionItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiToolQuestionOutlineItem {
    pub id: i64,
    #[serde(rename = "type")]
    pub question_type: String,
    pub stem: String,
    pub has_analysis: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiToolBankOutlinePage {
    pub bank_id: i64,
    pub bank_name: String,
    pub page: u32,
    pub page_size: u32,
    pub total: i64,
    pub total_pages: u32,
    pub has_more: bool,
    pub items: Vec<AiToolQuestionOutlineItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiToolWrongItem {
    pub question: AiToolQuestionItem,
    pub wrong_count: i64,
    pub correct_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiToolWeakKnowledgePoint {
    pub bank_id: i64,
    pub bank_name: String,
    pub name: String,
    pub mastery_percent: i64,
    pub evidence_count: i64,
    pub question_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiToolStudyDiagnosis {
    pub total_wrong_count: i64,
    pub due_review_count: u32,
    pub wrong_items: Vec<AiToolWrongItem>,
    pub weak_knowledge_points: Vec<AiToolWeakKnowledgePoint>,
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    let cleaned = qp_domain::strip_media_tokens(input);
    let trimmed = cleaned.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let prefix: String = trimmed.chars().take(max_chars).collect();
    format!("{prefix}…")
}

fn compact_chars(input: &str, max_chars: usize) -> String {
    let cleaned = qp_domain::strip_media_tokens(input);
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate_chars(&collapsed, max_chars)
}

fn format_options(options: Option<&Value>) -> Vec<String> {
    let Some(arr) = options.and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .take(8)
        .filter_map(|item| {
            let id = item.get("id").and_then(Value::as_str).unwrap_or_default();
            let text = item.get("text").and_then(Value::as_str).unwrap_or_default();
            if id.is_empty() && text.is_empty() {
                return None;
            }
            Some(format!(
                "{id}. {}",
                truncate_chars(text, MAX_TOOL_OPTION_CHARS)
            ))
        })
        .collect()
}

fn to_tool_item(
    question: Question,
    bank_map: &HashMap<i64, String>,
    similarity: Option<f64>,
) -> AiToolQuestionItem {
    let bank_name = bank_map
        .get(&question.bank_id)
        .cloned()
        .unwrap_or_else(|| format!("题库#{}", question.bank_id));
    let analysis = question
        .analysis
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| truncate_chars(s, MAX_TOOL_ANALYSIS_CHARS));
    let has_analysis = analysis.is_some();
    AiToolQuestionItem {
        id: question.id,
        bank_id: question.bank_id,
        bank_name,
        question_type: question.r#type,
        content: truncate_chars(&question.content, MAX_TOOL_STEM_CHARS),
        options: format_options(question.options.as_ref()),
        answer: truncate_chars(&question.answer, MAX_TOOL_ANSWER_CHARS),
        analysis,
        has_analysis,
        similarity,
    }
}

pub async fn get_questions_by_ids_with_state(
    state: &AppState,
    ids: Vec<i64>,
) -> Result<Vec<AiToolQuestionItem>, AppError> {
    let services = state.services().await;
    let capped: Vec<i64> = ids
        .into_iter()
        .filter(|id| *id > 0)
        .take(MAX_TOOL_IDS)
        .collect();
    if capped.is_empty() {
        return Ok(Vec::new());
    }
    let banks = services.list_banks().await?;
    let bank_map: HashMap<i64, String> = banks.into_iter().map(|b| (b.id, b.name)).collect();
    let questions = services.get_questions_by_ids(&capped).await?;
    Ok(questions
        .into_iter()
        .map(|q| to_tool_item(q, &bank_map, None))
        .collect())
}

/// 按题目 ID 列表精确读取本地题库原题（最多 100 题）。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn ai_tool_get_questions_by_ids(
    state: State<'_, AppState>,
    ids: Vec<i64>,
) -> Result<Vec<AiToolQuestionItem>, AppError> {
    get_questions_by_ids_with_state(state.inner(), ids).await
}

pub async fn search_questions_with_state(
    state: &AppState,
    query: String,
    bank_id: Option<i64>,
    limit: Option<u32>,
) -> Result<AiToolSearchResult, AppError> {
    let services = state.services().await;
    let safe_limit = limit.unwrap_or(20).clamp(1, MAX_TOOL_SEARCH_LIMIT);
    let clean_bank_id = bank_id.filter(|v| *v > 0);
    let banks = services.list_banks().await?;
    let bank_map: HashMap<i64, String> = banks.into_iter().map(|b| (b.id, b.name)).collect();
    let hits = services
        .search_questions_hybrid(clean_bank_id, query.clone(), Some(safe_limit))
        .await?;
    let items: Vec<AiToolQuestionItem> = hits
        .into_iter()
        .map(|hit| to_tool_item(hit.question, &bank_map, Some(hit.similarity)))
        .collect();
    Ok(AiToolSearchResult {
        query,
        engine: services.active_embedder_id(),
        total_returned: items.len() as u32,
        items,
    })
}

/// 混合检索题库原题（显式题号 + 题干/选项/答案/解析关键词 + 本地语义向量）。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn ai_tool_search_questions(
    state: State<'_, AppState>,
    query: String,
    bank_id: Option<i64>,
    limit: Option<u32>,
) -> Result<AiToolSearchResult, AppError> {
    search_questions_with_state(state.inner(), query, bank_id, limit).await
}

pub async fn list_bank_questions_with_state(
    state: &AppState,
    bank_id: Option<i64>,
    only_without_analysis: Option<bool>,
    question_type: Option<String>,
    page: Option<u32>,
    page_size: Option<u32>,
) -> Result<AiToolQuestionPage, AppError> {
    let services = state.services().await;
    let safe_page = page.unwrap_or(1).max(1);
    let safe_size = page_size.unwrap_or(50).clamp(1, MAX_TOOL_PAGE_SIZE);
    let offset = (safe_page - 1).saturating_mul(safe_size);
    let clean_bank_id = bank_id.filter(|v| *v > 0);

    let banks = services.list_banks().await?;
    let bank_map: HashMap<i64, String> = banks.into_iter().map(|b| (b.id, b.name)).collect();
    let (questions, total) = services
        .list_questions_filtered(
            clean_bank_id,
            only_without_analysis.unwrap_or(false),
            question_type,
            offset,
            safe_size,
        )
        .await?;
    let items: Vec<AiToolQuestionItem> = questions
        .into_iter()
        .map(|q| to_tool_item(q, &bank_map, None))
        .collect();
    let has_more = i64::from(offset) + (items.len() as i64) < total;

    Ok(AiToolQuestionPage {
        page: safe_page,
        page_size: safe_size,
        total,
        has_more,
        items,
    })
}

/// 按题库、解析缺失状态与题型分页浏览真实原题（支持全量审查小规模题库或筛查无解析题）。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn ai_tool_list_bank_questions(
    state: State<'_, AppState>,
    bank_id: Option<i64>,
    only_without_analysis: Option<bool>,
    question_type: Option<String>,
    page: Option<u32>,
    page_size: Option<u32>,
) -> Result<AiToolQuestionPage, AppError> {
    list_bank_questions_with_state(
        state.inner(),
        bank_id,
        only_without_analysis,
        question_type,
        page,
        page_size,
    )
    .await
}

pub async fn get_bank_outline_with_state(
    state: &AppState,
    bank_id: i64,
    only_without_analysis: Option<bool>,
    question_type: Option<String>,
    page: Option<u32>,
    page_size: Option<u32>,
) -> Result<AiToolBankOutlinePage, AppError> {
    if bank_id <= 0 {
        return Err(AppError::new(
            ErrorCode::ValidationFailed,
            "Validation",
            "bankId 必须为正整数",
        ));
    }

    let services = state.services().await;
    let safe_page = page.unwrap_or(1).max(1);
    let safe_size = page_size
        .unwrap_or(MAX_OUTLINE_PAGE_SIZE)
        .clamp(1, MAX_OUTLINE_PAGE_SIZE);
    let offset = (safe_page - 1).saturating_mul(safe_size);

    let banks = services.list_banks().await?;
    let bank_name = banks
        .into_iter()
        .find(|b| b.id == bank_id)
        .map(|b| b.name)
        .unwrap_or_else(|| format!("题库#{bank_id}"));

    let (questions, total) = services
        .list_questions_filtered(
            Some(bank_id),
            only_without_analysis.unwrap_or(false),
            question_type,
            offset,
            safe_size,
        )
        .await?;

    let items: Vec<AiToolQuestionOutlineItem> = questions
        .into_iter()
        .map(|q| {
            let has_analysis = q
                .analysis
                .as_deref()
                .map(str::trim)
                .is_some_and(|s| !s.is_empty());
            AiToolQuestionOutlineItem {
                id: q.id,
                question_type: q.r#type,
                stem: compact_chars(&q.content, MAX_OUTLINE_STEM_CHARS),
                has_analysis,
            }
        })
        .collect();

    let total_pages = if total <= 0 {
        0
    } else {
        (total as u64)
            .div_ceil(u64::from(safe_size))
            .min(u64::from(u32::MAX)) as u32
    };
    let has_more = i64::from(offset) + (items.len() as i64) < total;

    Ok(AiToolBankOutlinePage {
        bank_id,
        bank_name,
        page: safe_page,
        page_size: safe_size,
        total,
        total_pages,
        has_more,
        items,
    })
}

/// 按题库高密度分页总览精简题干大纲（每页最多 300 题，不含选项与解析全文）。
/// 专为大题库（数十至上千题）的知识点划分、章节聚类、高频考点盘点与整体统计设计，
/// 300 题以内单次即可全量拉取，避免反复翻页浪费步数。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn ai_tool_get_bank_outline(
    state: State<'_, AppState>,
    bank_id: i64,
    only_without_analysis: Option<bool>,
    question_type: Option<String>,
    page: Option<u32>,
    page_size: Option<u32>,
) -> Result<AiToolBankOutlinePage, AppError> {
    get_bank_outline_with_state(
        state.inner(),
        bank_id,
        only_without_analysis,
        question_type,
        page,
        page_size,
    )
    .await
}

pub async fn get_wrong_book_and_weakness_with_state(
    state: &AppState,
    bank_id: Option<i64>,
    limit: Option<u32>,
) -> Result<AiToolStudyDiagnosis, AppError> {
    let services = state.services().await;
    let safe_limit = limit.unwrap_or(20).clamp(1, MAX_TOOL_SEARCH_LIMIT);
    let clean_bank_id = bank_id.filter(|v| *v > 0);

    let banks = services.list_banks().await?;
    let bank_map: HashMap<i64, String> = banks.into_iter().map(|b| (b.id, b.name)).collect();

    let (wrong_rows, total_wrong_count) = services
        .get_wrong_book_items(clean_bank_id, 0, safe_limit)
        .await
        .unwrap_or_default();
    let due_reviews = services
        .get_due_review_queue(clean_bank_id, Some(safe_limit))
        .await
        .unwrap_or_default();
    let mut mastery_items = services
        .get_knowledge_mastery(clean_bank_id)
        .await
        .unwrap_or_default();
    mastery_items.sort_by(|a, b| a.p_mastered.total_cmp(&b.p_mastered));

    let wrong_items = wrong_rows
        .into_iter()
        .map(|item| AiToolWrongItem {
            question: to_tool_item(item.question, &bank_map, None),
            wrong_count: item.wrong_count,
            correct_count: item.correct_count,
        })
        .collect();

    let weak_knowledge_points = mastery_items
        .into_iter()
        .take(safe_limit as usize)
        .map(|kp| AiToolWeakKnowledgePoint {
            bank_id: kp.bank_id,
            bank_name: bank_map
                .get(&kp.bank_id)
                .cloned()
                .unwrap_or_else(|| format!("题库#{}", kp.bank_id)),
            name: kp.name,
            mastery_percent: (kp.p_mastered * 100.0).round() as i64,
            evidence_count: kp.evidence_count,
            question_count: kp.question_count,
        })
        .collect();

    Ok(AiToolStudyDiagnosis {
        total_wrong_count,
        due_review_count: due_reviews.len() as u32,
        wrong_items,
        weak_knowledge_points,
    })
}

/// 查询错题本、FSRS 到期待复习数量与 BKT 薄弱知识点。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn ai_tool_get_wrong_book_and_weakness(
    state: State<'_, AppState>,
    bank_id: Option<i64>,
    limit: Option<u32>,
) -> Result<AiToolStudyDiagnosis, AppError> {
    get_wrong_book_and_weakness_with_state(state.inner(), bank_id, limit).await
}
