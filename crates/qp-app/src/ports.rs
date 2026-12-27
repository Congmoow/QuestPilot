use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use qp_domain::{
    AutoKnowledgeAssignment, AutoKnowledgeResult, BankKnowledgeOverview, ChangeEvent, ChatHistory,
    CreateQuestionInput, DailyActivityPoint, DashboardStats, DbHealthStatus, DedupResult,
    DomainError, DueReviewItem, FsrsForecastDay, FsrsOptimizationSample, FsrsParameters,
    FsrsRating, FsrsReviewOutcome, ImportResult, KnowledgeMastery, KnowledgePoint, OperationLog,
    PracticeFinishInput, PracticeRecord, PracticeRecordInput, PracticeStats, Prompt, Question,
    QuestionBank, QuestionKnowledgeLink, QuestionRevision, SemanticDedupResult, SimilarQuestion,
    TypeDistribution, WrongBookCount, WrongBookItem, WrongBookPracticeResult,
};
use serde_json::Value;

/// 应用层时钟抽象，便于领域服务与单元测试解耦系统时间。
pub trait Clock: Send + Sync {
    fn now_utc_sqlite(&self) -> String;
    fn now_unix_millis(&self) -> i64;
}

/// 生产环境默认系统时钟。
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_utc_sqlite(&self) -> String {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let days = secs.div_euclid(86_400);
        let secs_of_day = secs.rem_euclid(86_400);
        let hour = secs_of_day / 3600;
        let minute = (secs_of_day % 3600) / 60;
        let second = secs_of_day % 60;

        let z = days + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = (z - era * 146_097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
        let y = (yoe as i64) + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = y + if m <= 2 { 1 } else { 0 };
        format!("{year:04}-{m:02}-{d:02} {hour:02}:{minute:02}:{second:02}")
    }

    fn now_unix_millis(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }
}

/// 系统密钥库抽象，支持生产环境（Windows 凭据管理器 / macOS Keychain）与测试环境内存实现解耦。
pub trait SecretStore: Send + Sync {
    fn read_api_key(&self) -> Option<String>;
    /// 严格读取主密钥，区分“没有条目”和系统密钥库读取失败。
    fn try_read_api_key(&self) -> Result<Option<String>, DomainError> {
        Ok(self.read_api_key())
    }
    fn write_api_key(&self, key: &str) -> Result<(), DomainError>;
    fn delete_api_key(&self) -> Result<(), DomainError>;

    fn read_named_secret(&self, account: &str) -> Option<String> {
        if account == "ai_api_key" {
            self.read_api_key()
        } else {
            None
        }
    }

    /// 严格读取命名密钥，区分“没有条目”和系统密钥库读取失败。
    fn try_read_named_secret(&self, account: &str) -> Result<Option<String>, DomainError> {
        Ok(self.read_named_secret(account))
    }

    fn write_named_secret(&self, account: &str, key: &str) -> Result<(), DomainError> {
        if account == "ai_api_key" {
            self.write_api_key(key)
        } else {
            Err(DomainError::SecretStore(format!(
                "当前密钥库不支持命名槽位: {account}"
            )))
        }
    }

    fn delete_named_secret(&self, account: &str) -> Result<(), DomainError> {
        if account == "ai_api_key" {
            self.delete_api_key()
        } else {
            Ok(())
        }
    }
}

#[async_trait]
pub trait BankPort: Send + Sync {
    async fn create(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<QuestionBank, DomainError>;
    async fn list_all(&self) -> Result<Vec<QuestionBank>, DomainError>;
    async fn find_by_id(&self, id: i64) -> Result<Option<QuestionBank>, DomainError>;
    async fn update(
        &self,
        id: i64,
        name: &str,
        description: Option<&str>,
    ) -> Result<Option<QuestionBank>, DomainError>;
    async fn delete(&self, id: i64) -> Result<(), DomainError>;
}

#[async_trait]
pub trait QuestionPort: Send + Sync {
    async fn create(
        &self,
        bank_id: i64,
        data: CreateQuestionInput,
    ) -> Result<Question, DomainError>;
    async fn create_batch(
        &self,
        bank_id: i64,
        questions: Vec<CreateQuestionInput>,
    ) -> Result<ImportResult, DomainError>;
    async fn get_by_bank_paginated(
        &self,
        bank_id: i64,
        offset: u32,
        limit: u32,
        question_type: Option<&str>,
    ) -> Result<(Vec<Question>, i64), DomainError>;
    async fn search_paginated(
        &self,
        bank_id: i64,
        keyword: &str,
        offset: u32,
        limit: u32,
        question_type: Option<&str>,
    ) -> Result<(Vec<Question>, i64), DomainError>;
    async fn get_random(
        &self,
        bank_id: i64,
        limit: Option<u32>,
        question_type: Option<&str>,
    ) -> Result<Vec<Question>, DomainError>;
    async fn find_by_id(&self, id: i64) -> Result<Option<Question>, DomainError>;
    /// 按 ID 列表批量查询未删除题目（保持输入顺序，自动去重）。
    async fn find_by_ids(&self, ids: &[i64]) -> Result<Vec<Question>, DomainError>;
    /// 支持按题库、是否缺解析、题型分页筛选题目（供 AI 工具与学情审计使用）。
    async fn list_filtered_paginated(
        &self,
        bank_id: Option<i64>,
        only_without_analysis: bool,
        question_type: Option<&str>,
        offset: u32,
        limit: u32,
    ) -> Result<(Vec<Question>, i64), DomainError>;
    /// 统计每个题库内带有非空解析的题目数量（返回 `(bank_id, with_analysis_count)`）。
    async fn get_analysis_counts_by_bank(&self) -> Result<Vec<(i64, i64)>, DomainError>;
    async fn update(
        &self,
        id: i64,
        data: CreateQuestionInput,
    ) -> Result<Option<Question>, DomainError>;
    /// 软删除（移入回收站）。
    async fn soft_delete(&self, ids: &[i64]) -> Result<(), DomainError>;
    /// 从回收站恢复题目。
    async fn restore(&self, ids: &[i64]) -> Result<u64, DomainError>;
    /// 查看回收站内题目。
    async fn list_trash(&self, bank_id: Option<i64>) -> Result<Vec<Question>, DomainError>;
    /// 查询题目编辑版本历史。
    async fn list_revisions(&self, question_id: i64) -> Result<Vec<QuestionRevision>, DomainError>;
    async fn find_duplicates(&self, bank_id: i64) -> Result<DedupResult, DomainError>;
    async fn prepare_export(&self, bank_id: i64) -> Result<(String, Vec<Question>), DomainError>;
}

#[async_trait]
pub trait PracticePort: Send + Sync {
    async fn save_record(&self, record: PracticeRecordInput) -> Result<(), DomainError>;
    async fn finish_session(
        &self,
        input: &PracticeFinishInput,
        threshold: i64,
    ) -> Result<(), DomainError>;
    async fn get_records(
        &self,
        bank_id: i64,
        limit: Option<u32>,
    ) -> Result<Vec<PracticeRecord>, DomainError>;
    async fn get_all_stats(&self) -> Result<Vec<PracticeStats>, DomainError>;
}

#[async_trait]
pub trait WrongBookPort: Send + Sync {
    async fn get_counts_by_bank(&self) -> Result<Vec<WrongBookCount>, DomainError>;
    async fn get_items_paginated(
        &self,
        bank_id: Option<i64>,
        offset: u32,
        limit: u32,
    ) -> Result<(Vec<WrongBookItem>, i64), DomainError>;
    async fn get_random_questions(
        &self,
        bank_id: Option<i64>,
        limit: Option<u32>,
    ) -> Result<Vec<Question>, DomainError>;
    async fn update_from_practice(
        &self,
        results: &[WrongBookPracticeResult],
        threshold: i64,
    ) -> Result<(), DomainError>;
    async fn remove_item(&self, question_id: i64) -> Result<(), DomainError>;
    async fn clear(&self, bank_id: Option<i64>) -> Result<(), DomainError>;
}

#[async_trait]
pub trait StatsPort: Send + Sync {
    async fn get_dashboard(&self) -> Result<DashboardStats, DomainError>;
    async fn get_operation_logs(
        &self,
        limit: Option<u32>,
    ) -> Result<Vec<OperationLog>, DomainError>;
    async fn get_type_distribution(
        &self,
        bank_id: Option<i64>,
    ) -> Result<Vec<TypeDistribution>, DomainError>;
    async fn get_activity_heatmap(&self, days: u32)
    -> Result<Vec<DailyActivityPoint>, DomainError>;
}

#[async_trait]
pub trait SettingsPort: Send + Sync {
    async fn get_setting(&self, key: &str) -> Result<Option<String>, DomainError>;
    async fn set_setting(&self, key: &str, value: &str) -> Result<(), DomainError>;
    async fn delete_setting(&self, key: &str) -> Result<(), DomainError>;
    async fn apply_settings_batch(
        &self,
        upserts: &[(&str, &str)],
        deletes: &[&str],
    ) -> Result<(), DomainError>;
    async fn add_operation_log(&self, action: &str, detail: &str) -> Result<(), DomainError>;
}

#[async_trait]
pub trait DraftPort: Send + Sync {
    async fn save(&self, data: Value) -> Result<(), DomainError>;
    async fn load(&self) -> Result<Option<Value>, DomainError>;
    async fn clear(&self) -> Result<(), DomainError>;
}

#[async_trait]
pub trait PromptPort: Send + Sync {
    async fn list_all(&self) -> Result<Vec<Prompt>, DomainError>;
    async fn find_by_id(&self, id: i64) -> Result<Option<Prompt>, DomainError>;
    async fn create(&self, name: &str, content: &str) -> Result<Prompt, DomainError>;
    async fn update(
        &self,
        id: i64,
        name: &str,
        content: &str,
    ) -> Result<Option<Prompt>, DomainError>;
    async fn delete(&self, id: i64) -> Result<(), DomainError>;
}

#[async_trait]
pub trait ChatHistoryPort: Send + Sync {
    async fn save(
        &self,
        title: &str,
        messages: Value,
        prompt_id: Option<i64>,
    ) -> Result<ChatHistory, DomainError>;
    async fn update(&self, id: i64, messages: Value) -> Result<Option<ChatHistory>, DomainError>;
    async fn list_all(&self, limit: Option<u32>) -> Result<Vec<ChatHistory>, DomainError>;
    async fn find_by_id(&self, id: i64) -> Result<Option<ChatHistory>, DomainError>;
    async fn delete(&self, id: i64) -> Result<(), DomainError>;
}

#[async_trait]
pub trait MaintenancePort: Send + Sync {
    async fn health_status(&self) -> Result<DbHealthStatus, DomainError>;
    async fn change_log_watermark(&self) -> Result<(i64, i64), DomainError>;
    async fn list_changes_since(
        &self,
        since_seq: i64,
        limit: u32,
    ) -> Result<Vec<ChangeEvent>, DomainError>;
    async fn create_snapshot(&self, target_path: &str) -> Result<(), DomainError>;
}

#[async_trait]
pub trait ReviewPort: Send + Sync {
    async fn get_due_queue(
        &self,
        bank_id: Option<i64>,
        limit: u32,
    ) -> Result<Vec<DueReviewItem>, DomainError>;
    async fn submit_review_rating(
        &self,
        question_id: i64,
        rating: FsrsRating,
        params: &FsrsParameters,
        wrong_book_threshold: u32,
    ) -> Result<FsrsReviewOutcome, DomainError>;
    async fn get_forecast(
        &self,
        bank_id: Option<i64>,
        days: u32,
    ) -> Result<Vec<FsrsForecastDay>, DomainError>;
    async fn list_optimization_samples(
        &self,
        limit: u32,
    ) -> Result<Vec<FsrsOptimizationSample>, DomainError>;
}

#[async_trait]
pub trait KnowledgePort: Send + Sync {
    async fn list_knowledge_points(&self, bank_id: i64)
    -> Result<Vec<KnowledgePoint>, DomainError>;
    async fn create_knowledge_point(
        &self,
        bank_id: i64,
        name: &str,
        parent_id: Option<i64>,
    ) -> Result<KnowledgePoint, DomainError>;
    async fn delete_knowledge_point(&self, id: i64) -> Result<(), DomainError>;
    async fn link_question_knowledge_points(
        &self,
        question_id: i64,
        kp_ids: &[i64],
    ) -> Result<(), DomainError>;
    async fn get_knowledge_mastery(
        &self,
        bank_id: Option<i64>,
    ) -> Result<Vec<KnowledgeMastery>, DomainError>;
    async fn rename_knowledge_point(
        &self,
        id: i64,
        name: &str,
    ) -> Result<KnowledgePoint, DomainError>;
    async fn merge_knowledge_points(
        &self,
        source_id: i64,
        target_id: i64,
    ) -> Result<KnowledgePoint, DomainError>;
    async fn list_bank_question_knowledge_links(
        &self,
        bank_id: i64,
    ) -> Result<Vec<QuestionKnowledgeLink>, DomainError>;
    async fn get_bank_knowledge_overview(
        &self,
        bank_id: i64,
    ) -> Result<BankKnowledgeOverview, DomainError>;
    async fn auto_classify_bank_local(
        &self,
        bank_id: i64,
        force_rebuild: bool,
    ) -> Result<AutoKnowledgeResult, DomainError>;
    async fn apply_ai_knowledge_taxonomy(
        &self,
        bank_id: i64,
        assignments: &[AutoKnowledgeAssignment],
        replace_auto: bool,
    ) -> Result<AutoKnowledgeResult, DomainError>;
}

#[async_trait]
pub trait SemanticPort: Send + Sync {
    async fn find_semantic_duplicates(
        &self,
        bank_id: i64,
        threshold: f64,
    ) -> Result<SemanticDedupResult, DomainError>;
    async fn find_similar_questions(
        &self,
        question_id: i64,
        limit: u32,
    ) -> Result<Vec<SimilarQuestion>, DomainError>;
    async fn search_questions_semantic(
        &self,
        bank_id: Option<i64>,
        query: &str,
        limit: u32,
    ) -> Result<Vec<SimilarQuestion>, DomainError>;
    /// 混合检索：显式题号直查 + 题干/选项/答案/解析关键词精确匹配 + 自适应阈值向量语义检索。
    async fn search_questions_hybrid(
        &self,
        bank_id: Option<i64>,
        query: &str,
        limit: u32,
    ) -> Result<Vec<SimilarQuestion>, DomainError>;
    /// 返回当前生效的语义向量引擎标识（例如 `qp-local-ngram-v2` 或 `local-bert:BAAI/bge-small-zh-v1.5`）。
    fn active_embedder_id(&self) -> String;
}

/// 聚合 13 个窄仓储端口句柄，由 `qp-store::SqliteStore::ports()` 构造并注入 `AppServices`。
#[derive(Clone)]
pub struct AppPorts {
    pub banks: Arc<dyn BankPort>,
    pub questions: Arc<dyn QuestionPort>,
    pub practice: Arc<dyn PracticePort>,
    pub wrong_book: Arc<dyn WrongBookPort>,
    pub stats: Arc<dyn StatsPort>,
    pub settings: Arc<dyn SettingsPort>,
    pub draft: Arc<dyn DraftPort>,
    pub prompts: Arc<dyn PromptPort>,
    pub chat_history: Arc<dyn ChatHistoryPort>,
    pub maintenance: Arc<dyn MaintenancePort>,
    pub review: Arc<dyn ReviewPort>,
    pub knowledge: Arc<dyn KnowledgePort>,
    pub semantic: Arc<dyn SemanticPort>,
}
