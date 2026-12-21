use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct QuestionBank {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub question_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CreateQuestionBankInput {
    pub name: String,
    #[serde(default)]
    #[specta(optional)]
    pub description: Option<String>,
}

/// 兼容 v1.9 前端的题目 DTO（M2 过渡层由 `QuestionRecord` 投影生成，M3/M4 逐步切换到强类型 `QuestionRecord`）。
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub id: i64,
    pub bank_id: i64,
    pub r#type: String,
    pub content: String,
    pub options: Option<Value>,
    pub answer: String,
    pub analysis: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CreateQuestionInput {
    pub r#type: String,
    pub content: String,
    #[serde(default)]
    #[specta(optional)]
    pub options: Option<Value>,
    pub answer: String,
    #[serde(default)]
    #[specta(optional)]
    pub analysis: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ImportError {
    pub index: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub success: usize,
    pub failed: usize,
    pub errors: Vec<ImportError>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PracticeRecordInput {
    pub bank_id: i64,
    pub total: i64,
    pub correct: i64,
    pub wrong: i64,
    pub accuracy: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PracticeFinishInput {
    #[serde(default)]
    #[specta(optional)]
    pub bank_id: Option<i64>,
    pub mode: String,
    pub results: Vec<WrongBookPracticeResult>,
    #[serde(default)]
    #[specta(optional)]
    pub threshold: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PracticeRecord {
    pub id: i64,
    pub bank_id: i64,
    pub total: i64,
    pub correct: i64,
    pub wrong: i64,
    pub accuracy: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PracticeStats {
    pub bank_id: i64,
    pub bank_name: String,
    pub practice_count: i64,
    pub avg_accuracy: i64,
    pub last_practice: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TypeDistribution {
    pub r#type: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DashboardStats {
    pub total_questions: i64,
    pub today_questions: i64,
    pub week_questions: i64,
    pub type_distribution: Vec<TypeDistribution>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct OperationLog {
    pub id: i64,
    pub action: String,
    pub detail: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WrongBookCount {
    pub bank_id: i64,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WrongBookItem {
    pub question_id: i64,
    pub bank_id: i64,
    pub wrong_count: i64,
    pub correct_count: i64,
    pub added_at: String,
    pub last_wrong_at: String,
    pub question: Question,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct WrongBookPracticeResult {
    pub question_id: i64,
    pub bank_id: i64,
    pub is_correct: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ApiConfig {
    pub api_key: String,
    pub api_url: String,
    pub model_id: String,
    pub provider: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CreatePromptInput {
    pub name: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Prompt {
    pub id: i64,
    pub name: String,
    pub content: String,
    pub is_default: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ChatHistoryInput {
    #[serde(default)]
    #[specta(optional)]
    pub title: Option<String>,
    pub messages: Value,
    #[serde(default)]
    #[specta(optional)]
    pub prompt_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ChatHistory {
    pub id: i64,
    pub title: String,
    pub messages: Option<Value>,
    pub prompt_id: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    pub keep_id: i64,
    pub duplicate_ids: Vec<i64>,
    pub sample_content: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DedupResult {
    pub groups: Vec<DuplicateGroup>,
    pub total_duplicate_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ChangeEvent {
    pub seq: i64,
    pub table_name: String,
    pub pk: i64,
    pub op: String,
    pub created_at: String,
}

/// 每次事务提交后广播给前端的实时变更批次。
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DbChangedBatch {
    pub latest_seq: i64,
    pub events: Vec<ChangeEvent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub full_refresh: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DbHealthStatus {
    pub ok: bool,
    pub integrity_messages: Vec<String>,
    pub migrated_from_v1: bool,
    pub backup_path: Option<String>,
}

/// FSRS 到期待复习条目（题目 + 当前复习状态）。
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DueReviewItem {
    pub question: Question,
    pub review_state: crate::review::ReviewState,
    pub retrievability: f64,
}

/// FSRS 未来复习压力预测单日条目。
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FsrsForecastDay {
    pub date: String,
    pub due_count: i64,
}

/// 知识点树节点。
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgePoint {
    pub id: i64,
    pub bank_id: i64,
    pub parent_id: Option<i64>,
    pub name: String,
    /// 来源标记：`auto_local` | `auto_ai` | `manual`
    pub source: String,
    pub created_at: String,
}

/// 知识点掌握度视图（供雷达图与薄弱点专练使用）。
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct KnowledgeMastery {
    pub kp_id: i64,
    pub bank_id: i64,
    pub name: String,
    /// 来源标记：`auto_local` | `auto_ai` | `manual`
    pub source: String,
    pub p_mastered: f64,
    pub evidence_count: i64,
    pub question_count: i64,
    pub updated_at: String,
}

/// 题目与知识点的归属关联视图。
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct QuestionKnowledgeLink {
    pub question_id: i64,
    pub kp_id: i64,
    pub kp_name: String,
    pub source: String,
}

/// AI 受控知识点归类的单组映射结果。
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AutoKnowledgeAssignment {
    pub kp_name: String,
    pub question_ids: Vec<i64>,
}

/// 自动知识点归纳执行结果摘要。
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AutoKnowledgeResult {
    pub bank_id: i64,
    pub mode: String,
    pub created_points: i64,
    pub linked_questions: i64,
    pub skipped_manual_questions: i64,
    pub replayed_points: i64,
}

/// 题库知识点覆盖概览（供后台静默归纳协调器判断触发策略）。
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct BankKnowledgeOverview {
    pub bank_id: i64,
    pub total_questions: i64,
    pub linked_questions: i64,
    pub unlinked_questions: i64,
    pub manual_point_count: i64,
    pub auto_ai_point_count: i64,
    pub auto_local_point_count: i64,
}

/// 语义相似重复题分组。
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SemanticDuplicateGroup {
    pub keep_id: i64,
    pub duplicate_ids: Vec<i64>,
    pub sample_content: String,
    pub avg_similarity: f64,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SemanticDedupResult {
    pub groups: Vec<SemanticDuplicateGroup>,
    pub total_duplicate_count: i64,
    pub threshold: f64,
}

/// 相似题目检索结果（RAG / 举一反三）。
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SimilarQuestion {
    pub question: Question,
    pub similarity: f64,
}

/// 看板学习日历热力图单日活动计数。
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DailyActivityPoint {
    pub date: String,
    pub attempt_count: i64,
    pub correct_count: i64,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LegacyDatabaseCandidate {
    pub path: String,
    pub exists: bool,
    pub has_user_data: bool,
    pub inspect_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LegacyDatabaseStatus {
    pub target_path: String,
    pub target_exists: bool,
    pub target_has_user_data: bool,
    pub candidates: Vec<LegacyDatabaseCandidate>,
    pub recommended_action: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LegacyDatabaseReplaceResult {
    pub success: bool,
    pub backup_path: Option<PathBuf>,
    pub source_path: PathBuf,
    pub target_path: PathBuf,
}
