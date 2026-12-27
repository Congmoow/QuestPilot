use std::sync::Arc;

use qp_domain::{
    AUTO_KNOWLEDGE_AI_ENABLED_KEY, AppError, AutoKnowledgeAssignment, AutoKnowledgeResult,
    BankKnowledgeOverview, ChangeEvent, ChatHistory, ChatHistoryInput, CreatePromptInput,
    CreateQuestionBankInput, CreateQuestionInput, DailyActivityPoint, DashboardStats,
    DbHealthStatus, DedupResult, DomainError, DueReviewItem, ErrorCode, FsrsForecastDay,
    FsrsOptimizationResult, FsrsParameters, FsrsRating, FsrsReviewOutcome, ImportError,
    ImportResult, KnowledgeMastery, KnowledgePoint, OperationLog, PracticeFinishInput,
    PracticeRecord, PracticeRecordInput, PracticeStats, Prompt, Question, QuestionBank,
    QuestionKnowledgeLink, QuestionRevision, SemanticDedupResult, SimilarQuestion,
    TypeDistribution, WRONG_BOOK_THRESHOLD_KEY, WrongBookCount, WrongBookItem, WrongBookPolicy,
    WrongBookPracticeResult, normalize_description, optimize_fsrs_parameters, validate_bank_name,
    validate_messages, validate_non_blank, validate_practice_counts, validate_theme,
};
use serde::Serialize;
use serde_json::Value;

use crate::ports::{AppPorts, Clock, SecretStore, SystemClock};

/// 当前语义向量后端的持久化设置键。
pub const SEMANTIC_EMBED_BACKEND_KEY: &str = "semantic_embed_backend";

mod api_profiles;
pub use api_profiles::{PublicApiConfig, PublicApiProfile, SaveApiProfileInput, mask_api_key};

#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiImportResult {
    pub import: ImportResult,
    pub chunk_errors: Vec<Value>,
    pub parsed_count: usize,
}

/// 应用层统一用例门面（线程安全，直接注入 `tauri::State`）。
#[derive(Clone)]
pub struct AppServices {
    ports: AppPorts,
    secrets: Arc<dyn SecretStore>,
    clock: Arc<dyn Clock>,
    profile_lock: Arc<tokio::sync::Mutex<()>>,
}

impl AppServices {
    pub fn from_ports(ports: AppPorts, secrets: Arc<dyn SecretStore>) -> Self {
        Self {
            ports,
            secrets,
            clock: Arc::new(SystemClock),
            profile_lock: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    /// 在底层存储重载后继续复用应用级配置方案锁。
    ///
    /// 配置方案更新同时涉及 SQLite 与系统密钥库。将锁的生命周期放在
    /// 单个 `AppServices` 实例之外，可以防止宿主切换连接池时并发交错。
    pub fn with_profile_lock(mut self, profile_lock: Arc<tokio::sync::Mutex<()>>) -> Self {
        self.profile_lock = profile_lock;
        self
    }

    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    /// 读取当前语义向量后端设置，不获取配置方案锁。
    pub async fn get_semantic_embed_backend(&self) -> Result<Option<String>, AppError> {
        Ok(self
            .ports
            .settings
            .get_setting(SEMANTIC_EMBED_BACKEND_KEY)
            .await?)
    }

    /// 持久化当前语义向量后端设置，不获取配置方案锁。
    pub async fn set_semantic_embed_backend(&self, backend: &str) -> Result<(), AppError> {
        Ok(self
            .ports
            .settings
            .set_setting(SEMANTIC_EMBED_BACKEND_KEY, backend)
            .await?)
    }

    // ==================== 题库 ====================

    pub async fn create_bank(
        &self,
        data: CreateQuestionBankInput,
    ) -> Result<QuestionBank, AppError> {
        let name = validate_bank_name(&data.name)?;
        let description = normalize_description(data.description);
        Ok(self
            .ports
            .banks
            .create(&name, description.as_deref())
            .await?)
    }

    pub async fn list_banks(&self) -> Result<Vec<QuestionBank>, AppError> {
        Ok(self.ports.banks.list_all().await?)
    }

    pub async fn get_bank(&self, id: i64) -> Result<Option<QuestionBank>, AppError> {
        Ok(self.ports.banks.find_by_id(id).await?)
    }

    pub async fn update_bank(
        &self,
        id: i64,
        data: CreateQuestionBankInput,
    ) -> Result<Option<QuestionBank>, AppError> {
        let name = validate_bank_name(&data.name)?;
        let description = normalize_description(data.description);
        Ok(self
            .ports
            .banks
            .update(id, &name, description.as_deref())
            .await?)
    }

    pub async fn delete_bank(&self, id: i64) -> Result<(), AppError> {
        Ok(self.ports.banks.delete(id).await?)
    }

    // ==================== 题目 ====================

    pub async fn create_question(
        &self,
        bank_id: i64,
        data: CreateQuestionInput,
    ) -> Result<Question, AppError> {
        Ok(self.ports.questions.create(bank_id, data).await?)
    }

    pub async fn import_questions(
        &self,
        bank_id: i64,
        questions: Vec<CreateQuestionInput>,
    ) -> Result<ImportResult, AppError> {
        Ok(self
            .ports
            .questions
            .create_batch(bank_id, questions)
            .await?)
    }

    pub fn extract_ai_response(ai_result: Value) -> (Vec<CreateQuestionInput>, Vec<Value>, usize) {
        let questions_json = ai_result
            .get("questions")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let parsed_count = questions_json.len();
        let chunk_errors = ai_result
            .get("chunkErrors")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let questions: Vec<CreateQuestionInput> = questions_json
            .into_iter()
            .filter_map(|q| serde_json::from_value(q).ok())
            .collect();
        (questions, chunk_errors, parsed_count)
    }

    pub async fn import_from_ai_result(
        &self,
        bank_id: i64,
        questions: Vec<CreateQuestionInput>,
        chunk_errors: Vec<Value>,
        parsed_count: usize,
    ) -> Result<AiImportResult, AppError> {
        if questions.is_empty() {
            return Ok(AiImportResult {
                import: ImportResult {
                    success: 0,
                    failed: 0,
                    errors: Vec::<ImportError>::new(),
                },
                chunk_errors,
                parsed_count,
            });
        }
        let import = self.import_questions(bank_id, questions).await?;
        Ok(AiImportResult {
            import,
            chunk_errors,
            parsed_count,
        })
    }

    pub async fn get_questions_paginated(
        &self,
        bank_id: i64,
        offset: u32,
        limit: u32,
        question_type: Option<String>,
    ) -> Result<(Vec<Question>, i64), AppError> {
        Ok(self
            .ports
            .questions
            .get_by_bank_paginated(bank_id, offset, limit, question_type.as_deref())
            .await?)
    }

    pub async fn search_questions_paginated(
        &self,
        bank_id: i64,
        keyword: String,
        offset: u32,
        limit: u32,
        question_type: Option<String>,
    ) -> Result<(Vec<Question>, i64), AppError> {
        Ok(self
            .ports
            .questions
            .search_paginated(bank_id, &keyword, offset, limit, question_type.as_deref())
            .await?)
    }

    pub async fn get_random_questions(
        &self,
        bank_id: i64,
        limit: Option<u32>,
        question_type: Option<String>,
    ) -> Result<Vec<Question>, AppError> {
        Ok(self
            .ports
            .questions
            .get_random(bank_id, limit, question_type.as_deref())
            .await?)
    }

    pub async fn get_question_by_id(&self, id: i64) -> Result<Option<Question>, AppError> {
        Ok(self.ports.questions.find_by_id(id).await?)
    }

    pub async fn get_questions_by_ids(&self, ids: &[i64]) -> Result<Vec<Question>, AppError> {
        Ok(self.ports.questions.find_by_ids(ids).await?)
    }

    pub async fn list_questions_filtered(
        &self,
        bank_id: Option<i64>,
        only_without_analysis: bool,
        question_type: Option<String>,
        offset: u32,
        limit: u32,
    ) -> Result<(Vec<Question>, i64), AppError> {
        Ok(self
            .ports
            .questions
            .list_filtered_paginated(
                bank_id,
                only_without_analysis,
                question_type.as_deref(),
                offset,
                limit,
            )
            .await?)
    }

    pub async fn get_bank_analysis_counts(&self) -> Result<Vec<(i64, i64)>, AppError> {
        Ok(self.ports.questions.get_analysis_counts_by_bank().await?)
    }

    pub async fn update_question(
        &self,
        id: i64,
        data: CreateQuestionInput,
    ) -> Result<Option<Question>, AppError> {
        Ok(self.ports.questions.update(id, data).await?)
    }

    pub async fn delete_questions(&self, ids: &[i64]) -> Result<(), AppError> {
        Ok(self.ports.questions.soft_delete(ids).await?)
    }

    pub async fn restore_questions(&self, ids: &[i64]) -> Result<u64, AppError> {
        Ok(self.ports.questions.restore(ids).await?)
    }

    pub async fn list_trash_questions(
        &self,
        bank_id: Option<i64>,
    ) -> Result<Vec<Question>, AppError> {
        Ok(self.ports.questions.list_trash(bank_id).await?)
    }

    pub async fn list_question_revisions(
        &self,
        question_id: i64,
    ) -> Result<Vec<QuestionRevision>, AppError> {
        Ok(self.ports.questions.list_revisions(question_id).await?)
    }

    pub async fn find_duplicates(&self, bank_id: i64) -> Result<DedupResult, AppError> {
        Ok(self.ports.questions.find_duplicates(bank_id).await?)
    }

    pub async fn prepare_export(&self, bank_id: i64) -> Result<(String, Vec<Question>), AppError> {
        Ok(self.ports.questions.prepare_export(bank_id).await?)
    }

    // ==================== 练习与错题本 ====================

    pub async fn save_practice_record(&self, record: PracticeRecordInput) -> Result<(), AppError> {
        validate_practice_counts(&record)?;
        Ok(self.ports.practice.save_record(record).await?)
    }

    pub async fn get_practice_records(
        &self,
        bank_id: i64,
        limit: Option<u32>,
    ) -> Result<Vec<PracticeRecord>, AppError> {
        Ok(self.ports.practice.get_records(bank_id, limit).await?)
    }

    pub async fn get_all_practice_stats(&self) -> Result<Vec<PracticeStats>, AppError> {
        Ok(self.ports.practice.get_all_stats().await?)
    }

    /// 原子结算一次练习或错题重练会话：在单一数据库事务内写入 `practice_sessions`、
    /// 关联 `session_id` 的 `attempts`、FSRS `review_states` 与 BKT 知识点掌握度。
    pub async fn finish_practice_session(
        &self,
        input: PracticeFinishInput,
    ) -> Result<(), AppError> {
        let effective_threshold = match input.threshold {
            Some(v) if v > 0 => v,
            _ => self.get_wrong_book_threshold().await?,
        };
        Ok(self
            .ports
            .practice
            .finish_session(&input, effective_threshold)
            .await?)
    }

    pub async fn get_wrong_book_counts(&self) -> Result<Vec<WrongBookCount>, AppError> {
        Ok(self.ports.wrong_book.get_counts_by_bank().await?)
    }

    pub async fn get_wrong_book_items(
        &self,
        bank_id: Option<i64>,
        offset: u32,
        limit: u32,
    ) -> Result<(Vec<WrongBookItem>, i64), AppError> {
        Ok(self
            .ports
            .wrong_book
            .get_items_paginated(bank_id, offset, limit)
            .await?)
    }

    pub async fn get_wrong_book_random(
        &self,
        bank_id: Option<i64>,
        limit: Option<u32>,
    ) -> Result<Vec<Question>, AppError> {
        Ok(self
            .ports
            .wrong_book
            .get_random_questions(bank_id, limit)
            .await?)
    }

    pub async fn update_wrong_book_from_practice(
        &self,
        results: &[WrongBookPracticeResult],
        threshold: Option<i64>,
    ) -> Result<(), AppError> {
        let effective = match threshold {
            Some(v) if v > 0 => v,
            _ => self.get_wrong_book_threshold().await?,
        };
        Ok(self
            .ports
            .wrong_book
            .update_from_practice(results, effective)
            .await?)
    }

    pub async fn remove_wrong_book_item(&self, question_id: i64) -> Result<(), AppError> {
        Ok(self.ports.wrong_book.remove_item(question_id).await?)
    }

    pub async fn clear_wrong_book(&self, bank_id: Option<i64>) -> Result<(), AppError> {
        Ok(self.ports.wrong_book.clear(bank_id).await?)
    }

    // ==================== 统计 ====================

    pub async fn get_dashboard(&self) -> Result<DashboardStats, AppError> {
        Ok(self.ports.stats.get_dashboard().await?)
    }

    pub async fn get_operation_logs(
        &self,
        limit: Option<u32>,
    ) -> Result<Vec<OperationLog>, AppError> {
        Ok(self.ports.stats.get_operation_logs(limit).await?)
    }

    pub async fn get_type_distribution(
        &self,
        bank_id: Option<i64>,
    ) -> Result<Vec<TypeDistribution>, AppError> {
        Ok(self.ports.stats.get_type_distribution(bank_id).await?)
    }

    // ==================== 设置与密钥（纯读无副作用 + 显式迁移 + 原子批写） ====================

    pub async fn get_theme(&self) -> Result<String, AppError> {
        let raw = self.ports.settings.get_setting("theme").await?;
        if matches!(raw.as_deref(), Some("light" | "dark" | "system")) {
            Ok(raw.unwrap())
        } else {
            Ok("system".to_string())
        }
    }

    pub async fn set_theme(&self, theme: String) -> Result<(), AppError> {
        validate_theme(&theme)?;
        Ok(self.ports.settings.set_setting("theme", &theme).await?)
    }

    pub async fn get_locale(&self) -> Result<String, AppError> {
        let raw = self.ports.settings.get_setting("locale").await?;
        if matches!(raw.as_deref(), Some("zh-CN" | "en")) {
            Ok(raw.unwrap())
        } else {
            Ok("zh-CN".to_string())
        }
    }

    pub async fn set_locale(&self, locale: String) -> Result<(), AppError> {
        if !matches!(locale.as_str(), "zh-CN" | "en") {
            return Err(
                DomainError::validation(ErrorCode::ValidationFailed, "不支持的语言设置").into(),
            );
        }
        Ok(self.ports.settings.set_setting("locale", &locale).await?)
    }

    pub async fn get_wrong_book_threshold(&self) -> Result<i64, AppError> {
        let raw = self
            .ports
            .settings
            .get_setting(WRONG_BOOK_THRESHOLD_KEY)
            .await?;
        Ok(raw
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(i64::from(WrongBookPolicy::DEFAULT_THRESHOLD)))
    }

    pub async fn set_wrong_book_threshold(&self, threshold: i64) -> Result<(), AppError> {
        let safe = if threshold > 0 {
            threshold
        } else {
            i64::from(WrongBookPolicy::DEFAULT_THRESHOLD)
        };
        self.ports
            .settings
            .set_setting(WRONG_BOOK_THRESHOLD_KEY, &safe.to_string())
            .await?;
        self.ports
            .settings
            .add_operation_log("更改设置", &format!("错题移除阈值设置为 {safe}"))
            .await?;
        Ok(())
    }

    // ==================== 草稿 / Prompt / 聊天记录 / 维护 ====================

    pub async fn save_draft(&self, data: Value) -> Result<(), AppError> {
        if !data.is_object() {
            return Err(DomainError::validation(ErrorCode::InvalidDraft, "草稿数据无效").into());
        }
        Ok(self.ports.draft.save(data).await?)
    }

    pub async fn load_draft(&self) -> Result<Option<Value>, AppError> {
        Ok(self.ports.draft.load().await?)
    }

    pub async fn clear_draft(&self) -> Result<(), AppError> {
        Ok(self.ports.draft.clear().await?)
    }

    pub async fn list_prompts(&self) -> Result<Vec<Prompt>, AppError> {
        Ok(self.ports.prompts.list_all().await?)
    }

    pub async fn get_prompt(&self, id: i64) -> Result<Option<Prompt>, AppError> {
        Ok(self.ports.prompts.find_by_id(id).await?)
    }

    pub async fn create_prompt(&self, data: CreatePromptInput) -> Result<Prompt, AppError> {
        let name = validate_non_blank(&data.name, ErrorCode::ValidationFailed, "名称不能为空")?;
        let content =
            validate_non_blank(&data.content, ErrorCode::ValidationFailed, "内容不能为空")?;
        Ok(self.ports.prompts.create(&name, &content).await?)
    }

    pub async fn update_prompt(
        &self,
        id: i64,
        data: CreatePromptInput,
    ) -> Result<Option<Prompt>, AppError> {
        let name = validate_non_blank(&data.name, ErrorCode::ValidationFailed, "名称不能为空")?;
        let content =
            validate_non_blank(&data.content, ErrorCode::ValidationFailed, "内容不能为空")?;
        Ok(self.ports.prompts.update(id, &name, &content).await?)
    }

    pub async fn delete_prompt(&self, id: i64) -> Result<(), AppError> {
        Ok(self.ports.prompts.delete(id).await?)
    }

    pub async fn save_chat_history(&self, data: ChatHistoryInput) -> Result<ChatHistory, AppError> {
        validate_messages(&data.messages)?;
        let title = data
            .title
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("新对话");
        Ok(self
            .ports
            .chat_history
            .save(title, data.messages, data.prompt_id)
            .await?)
    }

    pub async fn update_chat_history(
        &self,
        id: i64,
        messages: Value,
    ) -> Result<Option<ChatHistory>, AppError> {
        validate_messages(&messages)?;
        Ok(self.ports.chat_history.update(id, messages).await?)
    }

    pub async fn list_chat_history(
        &self,
        limit: Option<u32>,
    ) -> Result<Vec<ChatHistory>, AppError> {
        Ok(self.ports.chat_history.list_all(limit).await?)
    }

    pub async fn get_chat_history(&self, id: i64) -> Result<Option<ChatHistory>, AppError> {
        Ok(self.ports.chat_history.find_by_id(id).await?)
    }

    pub async fn delete_chat_history(&self, id: i64) -> Result<(), AppError> {
        Ok(self.ports.chat_history.delete(id).await?)
    }

    pub async fn db_health(&self) -> Result<DbHealthStatus, AppError> {
        Ok(self.ports.maintenance.health_status().await?)
    }

    pub async fn change_log_watermark(&self) -> Result<(i64, i64), AppError> {
        Ok(self.ports.maintenance.change_log_watermark().await?)
    }

    pub async fn list_changes_since(
        &self,
        since_seq: i64,
        limit: u32,
    ) -> Result<Vec<ChangeEvent>, AppError> {
        Ok(self
            .ports
            .maintenance
            .list_changes_since(since_seq, limit)
            .await?)
    }

    pub async fn create_snapshot(&self, target_path: &str) -> Result<(), AppError> {
        Ok(self.ports.maintenance.create_snapshot(target_path).await?)
    }

    // ==================== M6: FSRS-5 复习队列、知识点掌握度、热力图与语义检索 ====================

    pub async fn get_activity_heatmap(
        &self,
        days: Option<u32>,
    ) -> Result<Vec<DailyActivityPoint>, AppError> {
        Ok(self
            .ports
            .stats
            .get_activity_heatmap(days.unwrap_or(90))
            .await?)
    }

    pub async fn get_fsrs_parameters(&self) -> Result<FsrsParameters, AppError> {
        let raw = self.ports.settings.get_setting("fsrs_parameters").await?;
        let parsed = raw
            .as_deref()
            .and_then(|s| serde_json::from_str::<FsrsParameters>(s).ok())
            .unwrap_or_default();
        Ok(parsed)
    }

    pub async fn get_due_review_queue(
        &self,
        bank_id: Option<i64>,
        limit: Option<u32>,
    ) -> Result<Vec<DueReviewItem>, AppError> {
        Ok(self
            .ports
            .review
            .get_due_queue(bank_id, limit.unwrap_or(30))
            .await?)
    }

    pub async fn submit_review_rating(
        &self,
        question_id: i64,
        rating: FsrsRating,
    ) -> Result<FsrsReviewOutcome, AppError> {
        let params = self.get_fsrs_parameters().await?;
        let raw_threshold = self.get_wrong_book_threshold().await?;
        let threshold = WrongBookPolicy::normalize_threshold(raw_threshold.max(0) as u32);
        Ok(self
            .ports
            .review
            .submit_review_rating(question_id, rating, &params, threshold)
            .await?)
    }

    pub async fn get_review_forecast(
        &self,
        bank_id: Option<i64>,
        days: Option<u32>,
    ) -> Result<Vec<FsrsForecastDay>, AppError> {
        Ok(self
            .ports
            .review
            .get_forecast(bank_id, days.unwrap_or(14))
            .await?)
    }

    pub async fn optimize_fsrs_parameters(&self) -> Result<FsrsOptimizationResult, AppError> {
        let current = self.get_fsrs_parameters().await?;
        let samples = self.ports.review.list_optimization_samples(2000).await?;
        let result = optimize_fsrs_parameters(&samples, &current);
        if samples.len() >= 4 && result.sample_count > 0 {
            let next_params = FsrsParameters {
                weights: result.weights.clone(),
                desired_retention: current.desired_retention,
                maximum_interval: current.maximum_interval,
            };
            let json_str = serde_json::to_string(&next_params)
                .map_err(|e| DomainError::Config(format!("序列化 FSRS 参数失败: {e}")))?;
            self.ports
                .settings
                .set_setting("fsrs_parameters", &json_str)
                .await?;
            let _ = self
                .ports
                .settings
                .add_operation_log(
                    "优化 FSRS 参数",
                    &format!(
                        "样本数 {}，Loss {:.4} -> {:.4}",
                        result.sample_count, result.initial_loss, result.optimized_loss
                    ),
                )
                .await;
        }
        Ok(result)
    }

    pub async fn list_knowledge_points(
        &self,
        bank_id: i64,
    ) -> Result<Vec<KnowledgePoint>, AppError> {
        Ok(self.ports.knowledge.list_knowledge_points(bank_id).await?)
    }

    pub async fn create_knowledge_point(
        &self,
        bank_id: i64,
        name: String,
        parent_id: Option<i64>,
    ) -> Result<KnowledgePoint, AppError> {
        let clean = validate_non_blank(&name, ErrorCode::ValidationFailed, "知识点名称不能为空")?;
        Ok(self
            .ports
            .knowledge
            .create_knowledge_point(bank_id, &clean, parent_id)
            .await?)
    }

    pub async fn delete_knowledge_point(&self, id: i64) -> Result<(), AppError> {
        Ok(self.ports.knowledge.delete_knowledge_point(id).await?)
    }

    pub async fn link_question_knowledge_points(
        &self,
        question_id: i64,
        kp_ids: Vec<i64>,
    ) -> Result<(), AppError> {
        Ok(self
            .ports
            .knowledge
            .link_question_knowledge_points(question_id, &kp_ids)
            .await?)
    }

    pub async fn get_knowledge_mastery(
        &self,
        bank_id: Option<i64>,
    ) -> Result<Vec<KnowledgeMastery>, AppError> {
        Ok(self.ports.knowledge.get_knowledge_mastery(bank_id).await?)
    }

    pub async fn rename_knowledge_point(
        &self,
        id: i64,
        name: String,
    ) -> Result<KnowledgePoint, AppError> {
        let clean = validate_non_blank(&name, ErrorCode::ValidationFailed, "知识点名称不能为空")?;
        Ok(self
            .ports
            .knowledge
            .rename_knowledge_point(id, &clean)
            .await?)
    }

    pub async fn merge_knowledge_points(
        &self,
        source_id: i64,
        target_id: i64,
    ) -> Result<KnowledgePoint, AppError> {
        Ok(self
            .ports
            .knowledge
            .merge_knowledge_points(source_id, target_id)
            .await?)
    }

    pub async fn list_bank_question_knowledge_links(
        &self,
        bank_id: i64,
    ) -> Result<Vec<QuestionKnowledgeLink>, AppError> {
        Ok(self
            .ports
            .knowledge
            .list_bank_question_knowledge_links(bank_id)
            .await?)
    }

    pub async fn get_bank_knowledge_overview(
        &self,
        bank_id: i64,
    ) -> Result<BankKnowledgeOverview, AppError> {
        Ok(self
            .ports
            .knowledge
            .get_bank_knowledge_overview(bank_id)
            .await?)
    }

    pub async fn auto_classify_bank_local(
        &self,
        bank_id: i64,
        force_rebuild: bool,
    ) -> Result<AutoKnowledgeResult, AppError> {
        Ok(self
            .ports
            .knowledge
            .auto_classify_bank_local(bank_id, force_rebuild)
            .await?)
    }

    pub async fn apply_ai_knowledge_taxonomy(
        &self,
        bank_id: i64,
        assignments: Vec<AutoKnowledgeAssignment>,
        replace_auto: bool,
    ) -> Result<AutoKnowledgeResult, AppError> {
        Ok(self
            .ports
            .knowledge
            .apply_ai_knowledge_taxonomy(bank_id, &assignments, replace_auto)
            .await?)
    }

    pub async fn get_auto_knowledge_ai_enabled(&self) -> Result<bool, AppError> {
        let raw = self
            .ports
            .settings
            .get_setting(AUTO_KNOWLEDGE_AI_ENABLED_KEY)
            .await?;
        Ok(raw
            .as_deref()
            .map(|v| {
                !matches!(
                    v.trim().to_ascii_lowercase().as_str(),
                    "false" | "0" | "off"
                )
            })
            .unwrap_or(true))
    }

    pub async fn set_auto_knowledge_ai_enabled(&self, enabled: bool) -> Result<bool, AppError> {
        let val = if enabled { "true" } else { "false" };
        self.ports
            .settings
            .set_setting(AUTO_KNOWLEDGE_AI_ENABLED_KEY, val)
            .await?;
        Ok(enabled)
    }

    pub async fn find_semantic_duplicates(
        &self,
        bank_id: i64,
        threshold: Option<f64>,
    ) -> Result<SemanticDedupResult, AppError> {
        Ok(self
            .ports
            .semantic
            .find_semantic_duplicates(bank_id, threshold.unwrap_or(0.78))
            .await?)
    }

    pub async fn find_similar_questions(
        &self,
        question_id: i64,
        limit: Option<u32>,
    ) -> Result<Vec<SimilarQuestion>, AppError> {
        Ok(self
            .ports
            .semantic
            .find_similar_questions(question_id, limit.unwrap_or(5))
            .await?)
    }

    pub async fn search_questions_semantic(
        &self,
        bank_id: Option<i64>,
        query: String,
        limit: Option<u32>,
    ) -> Result<Vec<SimilarQuestion>, AppError> {
        let clean = query.trim();
        if clean.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self
            .ports
            .semantic
            .search_questions_semantic(bank_id, clean, limit.unwrap_or(10))
            .await?)
    }

    pub async fn search_questions_hybrid(
        &self,
        bank_id: Option<i64>,
        query: String,
        limit: Option<u32>,
    ) -> Result<Vec<SimilarQuestion>, AppError> {
        let clean = query.trim();
        if clean.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self
            .ports
            .semantic
            .search_questions_hybrid(bank_id, clean, limit.unwrap_or(10))
            .await?)
    }

    pub fn active_embedder_id(&self) -> String {
        self.ports.semantic.active_embedder_id()
    }
}
