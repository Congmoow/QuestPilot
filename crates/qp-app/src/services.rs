use std::sync::Arc;

use qp_domain::{
    ApiConfig, AppError, ChangeEvent, ChatHistory, ChatHistoryInput, CreatePromptInput,
    CreateQuestionBankInput, CreateQuestionInput, DailyActivityPoint, DashboardStats,
    DbHealthStatus, DedupResult, DomainError, DueReviewItem, ErrorCode, FsrsForecastDay,
    FsrsOptimizationResult, FsrsParameters, FsrsRating, FsrsReviewOutcome, ImportError,
    ImportResult, KnowledgeMastery, KnowledgePoint, OperationLog, PracticeRecord,
    PracticeRecordInput, PracticeStats, Prompt, Question, QuestionBank, QuestionRevision,
    SemanticDedupResult, SimilarQuestion, TypeDistribution, WrongBookCount, WrongBookItem,
    WrongBookPracticeResult, default_if_blank, normalize_description, optimize_fsrs_parameters,
    validate_bank_name, validate_messages, validate_non_blank, validate_practice_counts,
    validate_theme,
};
use serde::Serialize;
use serde_json::Value;

use crate::ports::{
    BankPort, ChatHistoryPort, DraftPort, KnowledgePort, MaintenancePort, PracticePort, PromptPort,
    QuestionPort, ReviewPort, SecretStore, SemanticPort, SettingsPort, StatsPort, StoreBackend,
    WrongBookPort,
};

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PublicApiConfig {
    pub api_key: String,
    pub api_key_preview: String,
    pub has_api_key: bool,
    pub api_url: String,
    pub model_id: String,
    pub provider: String,
}

#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiImportResult {
    pub import: ImportResult,
    pub chunk_errors: Vec<Value>,
    pub parsed_count: usize,
}

pub fn mask_api_key(api_key: &str) -> String {
    let value = api_key.trim();
    if value.is_empty() {
        return String::new();
    }
    if value.chars().count() <= 8 {
        return "••••".to_string();
    }
    let prefix: String = value.chars().take(4).collect();
    let suffix: String = value
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{prefix}••••{suffix}")
}

/// 应用层统一用例门面（线程安全，直接注入 `tauri::State`）。
#[derive(Clone)]
pub struct AppServices {
    store: Arc<dyn StoreBackend>,
    secrets: Arc<dyn SecretStore>,
}

impl AppServices {
    pub fn new(store: Arc<dyn StoreBackend>, secrets: Arc<dyn SecretStore>) -> Self {
        Self { store, secrets }
    }

    // ==================== 题库 ====================

    pub async fn create_bank(
        &self,
        data: CreateQuestionBankInput,
    ) -> Result<QuestionBank, AppError> {
        let name = validate_bank_name(&data.name)?;
        let description = normalize_description(data.description);
        Ok(BankPort::create(self.store.as_ref(), &name, description.as_deref()).await?)
    }

    pub async fn list_banks(&self) -> Result<Vec<QuestionBank>, AppError> {
        Ok(BankPort::list_all(self.store.as_ref()).await?)
    }

    pub async fn get_bank(&self, id: i64) -> Result<Option<QuestionBank>, AppError> {
        Ok(BankPort::find_by_id(self.store.as_ref(), id).await?)
    }

    pub async fn update_bank(
        &self,
        id: i64,
        data: CreateQuestionBankInput,
    ) -> Result<Option<QuestionBank>, AppError> {
        let name = validate_bank_name(&data.name)?;
        let description = normalize_description(data.description);
        Ok(BankPort::update(self.store.as_ref(), id, &name, description.as_deref()).await?)
    }

    pub async fn delete_bank(&self, id: i64) -> Result<(), AppError> {
        Ok(BankPort::delete(self.store.as_ref(), id).await?)
    }

    // ==================== 题目 ====================

    pub async fn create_question(
        &self,
        bank_id: i64,
        data: CreateQuestionInput,
    ) -> Result<Question, AppError> {
        Ok(QuestionPort::create(self.store.as_ref(), bank_id, data).await?)
    }

    pub async fn import_questions(
        &self,
        bank_id: i64,
        questions: Vec<CreateQuestionInput>,
    ) -> Result<ImportResult, AppError> {
        Ok(QuestionPort::create_batch(self.store.as_ref(), bank_id, questions).await?)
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
        Ok(QuestionPort::get_by_bank_paginated(
            self.store.as_ref(),
            bank_id,
            offset,
            limit,
            question_type.as_deref(),
        )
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
        Ok(QuestionPort::search_paginated(
            self.store.as_ref(),
            bank_id,
            &keyword,
            offset,
            limit,
            question_type.as_deref(),
        )
        .await?)
    }

    pub async fn get_random_questions(
        &self,
        bank_id: i64,
        limit: Option<u32>,
        question_type: Option<String>,
    ) -> Result<Vec<Question>, AppError> {
        Ok(QuestionPort::get_random(
            self.store.as_ref(),
            bank_id,
            limit,
            question_type.as_deref(),
        )
        .await?)
    }

    pub async fn get_question_by_id(&self, id: i64) -> Result<Option<Question>, AppError> {
        Ok(QuestionPort::find_by_id(self.store.as_ref(), id).await?)
    }

    pub async fn update_question(
        &self,
        id: i64,
        data: CreateQuestionInput,
    ) -> Result<Option<Question>, AppError> {
        Ok(QuestionPort::update(self.store.as_ref(), id, data).await?)
    }

    pub async fn delete_questions(&self, ids: &[i64]) -> Result<(), AppError> {
        Ok(QuestionPort::soft_delete(self.store.as_ref(), ids).await?)
    }

    pub async fn restore_questions(&self, ids: &[i64]) -> Result<u64, AppError> {
        Ok(QuestionPort::restore(self.store.as_ref(), ids).await?)
    }

    pub async fn list_trash_questions(
        &self,
        bank_id: Option<i64>,
    ) -> Result<Vec<Question>, AppError> {
        Ok(QuestionPort::list_trash(self.store.as_ref(), bank_id).await?)
    }

    pub async fn list_question_revisions(
        &self,
        question_id: i64,
    ) -> Result<Vec<QuestionRevision>, AppError> {
        Ok(QuestionPort::list_revisions(self.store.as_ref(), question_id).await?)
    }

    pub async fn find_duplicates(&self, bank_id: i64) -> Result<DedupResult, AppError> {
        Ok(QuestionPort::find_duplicates(self.store.as_ref(), bank_id).await?)
    }

    pub async fn prepare_export(&self, bank_id: i64) -> Result<(String, Vec<Question>), AppError> {
        Ok(QuestionPort::prepare_export(self.store.as_ref(), bank_id).await?)
    }

    // ==================== 练习与错题本 ====================

    pub async fn save_practice_record(&self, record: PracticeRecordInput) -> Result<(), AppError> {
        validate_practice_counts(&record)?;
        Ok(PracticePort::save_record(self.store.as_ref(), record).await?)
    }

    pub async fn get_practice_records(
        &self,
        bank_id: i64,
        limit: Option<u32>,
    ) -> Result<Vec<PracticeRecord>, AppError> {
        Ok(PracticePort::get_records(self.store.as_ref(), bank_id, limit).await?)
    }

    pub async fn get_all_practice_stats(&self) -> Result<Vec<PracticeStats>, AppError> {
        Ok(PracticePort::get_all_stats(self.store.as_ref()).await?)
    }

    pub async fn get_wrong_book_counts(&self) -> Result<Vec<WrongBookCount>, AppError> {
        Ok(WrongBookPort::get_counts_by_bank(self.store.as_ref()).await?)
    }

    pub async fn get_wrong_book_items(
        &self,
        bank_id: Option<i64>,
        offset: u32,
        limit: u32,
    ) -> Result<(Vec<WrongBookItem>, i64), AppError> {
        Ok(WrongBookPort::get_items_paginated(self.store.as_ref(), bank_id, offset, limit).await?)
    }

    pub async fn get_wrong_book_random(
        &self,
        bank_id: Option<i64>,
        limit: Option<u32>,
    ) -> Result<Vec<Question>, AppError> {
        Ok(WrongBookPort::get_random_questions(self.store.as_ref(), bank_id, limit).await?)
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
        Ok(WrongBookPort::update_from_practice(self.store.as_ref(), results, effective).await?)
    }

    pub async fn remove_wrong_book_item(&self, question_id: i64) -> Result<(), AppError> {
        Ok(WrongBookPort::remove_item(self.store.as_ref(), question_id).await?)
    }

    pub async fn clear_wrong_book(&self, bank_id: Option<i64>) -> Result<(), AppError> {
        Ok(WrongBookPort::clear(self.store.as_ref(), bank_id).await?)
    }

    // ==================== 统计 ====================

    pub async fn get_dashboard(&self) -> Result<DashboardStats, AppError> {
        Ok(StatsPort::get_dashboard(self.store.as_ref()).await?)
    }

    pub async fn get_operation_logs(
        &self,
        limit: Option<u32>,
    ) -> Result<Vec<OperationLog>, AppError> {
        Ok(StatsPort::get_operation_logs(self.store.as_ref(), limit).await?)
    }

    pub async fn get_type_distribution(
        &self,
        bank_id: Option<i64>,
    ) -> Result<Vec<TypeDistribution>, AppError> {
        Ok(StatsPort::get_type_distribution(self.store.as_ref(), bank_id).await?)
    }

    // ==================== 设置与密钥（根治明文落盘） ====================

    pub async fn get_theme(&self) -> Result<String, AppError> {
        let raw = SettingsPort::get_setting(self.store.as_ref(), "theme").await?;
        if matches!(raw.as_deref(), Some("light" | "dark" | "system")) {
            Ok(raw.unwrap())
        } else {
            Ok("system".to_string())
        }
    }

    pub async fn set_theme(&self, theme: String) -> Result<(), AppError> {
        validate_theme(&theme)?;
        Ok(SettingsPort::set_setting(self.store.as_ref(), "theme", &theme).await?)
    }

    pub async fn get_locale(&self) -> Result<String, AppError> {
        let raw = SettingsPort::get_setting(self.store.as_ref(), "locale").await?;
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
        Ok(SettingsPort::set_setting(self.store.as_ref(), "locale", &locale).await?)
    }

    pub async fn get_wrong_book_threshold(&self) -> Result<i64, AppError> {
        let raw = SettingsPort::get_setting(self.store.as_ref(), "wrong_book_threshold").await?;
        Ok(raw
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(3))
    }

    pub async fn set_wrong_book_threshold(&self, threshold: i64) -> Result<(), AppError> {
        let safe = if threshold > 0 { threshold } else { 3 };
        SettingsPort::set_setting(
            self.store.as_ref(),
            "wrong_book_threshold",
            &safe.to_string(),
        )
        .await?;
        SettingsPort::add_operation_log(
            self.store.as_ref(),
            "更改设置",
            &format!("错题移除阈值设置为 {safe}"),
        )
        .await?;
        Ok(())
    }

    /// 读取完整 API 配置：优先系统钥匙串，发现历史 SQLite 明文密钥时迁移并彻底清除明文行。
    pub async fn get_api_config_internal(&self) -> Result<ApiConfig, AppError> {
        let api_key = match self.secrets.read_api_key() {
            Some(key) => {
                if SettingsPort::get_setting(self.store.as_ref(), "ai_api_key")
                    .await?
                    .is_some_and(|v| !v.trim().is_empty())
                {
                    let _ = SettingsPort::delete_setting(self.store.as_ref(), "ai_api_key").await;
                }
                key
            }
            None => {
                let legacy = SettingsPort::get_setting(self.store.as_ref(), "ai_api_key")
                    .await?
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if !legacy.is_empty() {
                    match self.secrets.write_api_key(&legacy) {
                        Ok(()) => {
                            tracing::info!("已将历史 SQLite 明文 API Key 迁入系统密钥库并清除明文");
                            let _ = SettingsPort::delete_setting(self.store.as_ref(), "ai_api_key")
                                .await;
                        }
                        Err(err) => {
                            tracing::warn!("迁移历史 API Key 至系统密钥库失败: {err}");
                        }
                    }
                }
                legacy
            }
        };

        Ok(ApiConfig {
            api_key,
            api_url: SettingsPort::get_setting(self.store.as_ref(), "ai_api_url")
                .await?
                .unwrap_or_else(|| "https://api.openai.com".to_string()),
            model_id: SettingsPort::get_setting(self.store.as_ref(), "ai_model_id")
                .await?
                .unwrap_or_else(|| "gpt-3.5-turbo".to_string()),
            provider: SettingsPort::get_setting(self.store.as_ref(), "ai_provider")
                .await?
                .unwrap_or_else(|| "custom".to_string()),
        })
    }

    pub async fn get_public_api_config(&self) -> Result<PublicApiConfig, AppError> {
        let cfg = self.get_api_config_internal().await?;
        let trimmed = cfg.api_key.trim().to_string();
        Ok(PublicApiConfig {
            api_key: String::new(),
            api_key_preview: mask_api_key(&trimmed),
            has_api_key: !trimmed.is_empty(),
            api_url: cfg.api_url,
            model_id: cfg.model_id,
            provider: cfg.provider,
        })
    }

    /// 保存 API 配置：非空密钥**仅写入系统密钥库**并删除 SQLite 明文行，避免密钥落盘泄露。
    pub async fn set_api_config(&self, config: ApiConfig) -> Result<(), AppError> {
        let trimmed_key = config.api_key.trim();
        if !trimmed_key.is_empty() {
            self.secrets.write_api_key(trimmed_key)?;
            SettingsPort::delete_setting(self.store.as_ref(), "ai_api_key").await?;
        }
        SettingsPort::set_setting(
            self.store.as_ref(),
            "ai_api_url",
            &default_if_blank(&config.api_url, "https://api.openai.com"),
        )
        .await?;
        SettingsPort::set_setting(
            self.store.as_ref(),
            "ai_model_id",
            &default_if_blank(&config.model_id, "gpt-3.5-turbo"),
        )
        .await?;
        SettingsPort::set_setting(
            self.store.as_ref(),
            "ai_provider",
            &default_if_blank(&config.provider, "custom"),
        )
        .await?;
        SettingsPort::add_operation_log(self.store.as_ref(), "更改设置", "更新 AI API 配置")
            .await?;
        Ok(())
    }

    // ==================== 草稿 / Prompt / 聊天记录 / 维护 ====================

    pub async fn save_draft(&self, data: Value) -> Result<(), AppError> {
        if !data.is_object() {
            return Err(DomainError::validation(ErrorCode::InvalidDraft, "草稿数据无效").into());
        }
        Ok(DraftPort::save(self.store.as_ref(), data).await?)
    }

    pub async fn load_draft(&self) -> Result<Option<Value>, AppError> {
        Ok(DraftPort::load(self.store.as_ref()).await?)
    }

    pub async fn clear_draft(&self) -> Result<(), AppError> {
        Ok(DraftPort::clear(self.store.as_ref()).await?)
    }

    pub async fn list_prompts(&self) -> Result<Vec<Prompt>, AppError> {
        Ok(PromptPort::list_all(self.store.as_ref()).await?)
    }

    pub async fn get_prompt(&self, id: i64) -> Result<Option<Prompt>, AppError> {
        Ok(PromptPort::find_by_id(self.store.as_ref(), id).await?)
    }

    pub async fn create_prompt(&self, data: CreatePromptInput) -> Result<Prompt, AppError> {
        let name = validate_non_blank(&data.name, ErrorCode::ValidationFailed, "名称不能为空")?;
        let content =
            validate_non_blank(&data.content, ErrorCode::ValidationFailed, "内容不能为空")?;
        Ok(PromptPort::create(self.store.as_ref(), &name, &content).await?)
    }

    pub async fn update_prompt(
        &self,
        id: i64,
        data: CreatePromptInput,
    ) -> Result<Option<Prompt>, AppError> {
        let name = validate_non_blank(&data.name, ErrorCode::ValidationFailed, "名称不能为空")?;
        let content =
            validate_non_blank(&data.content, ErrorCode::ValidationFailed, "内容不能为空")?;
        Ok(PromptPort::update(self.store.as_ref(), id, &name, &content).await?)
    }

    pub async fn delete_prompt(&self, id: i64) -> Result<(), AppError> {
        Ok(PromptPort::delete(self.store.as_ref(), id).await?)
    }

    pub async fn save_chat_history(&self, data: ChatHistoryInput) -> Result<ChatHistory, AppError> {
        validate_messages(&data.messages)?;
        let title = data
            .title
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("新对话");
        Ok(
            ChatHistoryPort::save(self.store.as_ref(), title, data.messages, data.prompt_id)
                .await?,
        )
    }

    pub async fn update_chat_history(
        &self,
        id: i64,
        messages: Value,
    ) -> Result<Option<ChatHistory>, AppError> {
        validate_messages(&messages)?;
        Ok(ChatHistoryPort::update(self.store.as_ref(), id, messages).await?)
    }

    pub async fn list_chat_history(
        &self,
        limit: Option<u32>,
    ) -> Result<Vec<ChatHistory>, AppError> {
        Ok(ChatHistoryPort::list_all(self.store.as_ref(), limit).await?)
    }

    pub async fn get_chat_history(&self, id: i64) -> Result<Option<ChatHistory>, AppError> {
        Ok(ChatHistoryPort::find_by_id(self.store.as_ref(), id).await?)
    }

    pub async fn delete_chat_history(&self, id: i64) -> Result<(), AppError> {
        Ok(ChatHistoryPort::delete(self.store.as_ref(), id).await?)
    }

    pub async fn db_health(&self) -> Result<DbHealthStatus, AppError> {
        Ok(MaintenancePort::health_status(self.store.as_ref()).await?)
    }

    pub async fn list_changes_since(
        &self,
        since_seq: i64,
        limit: u32,
    ) -> Result<Vec<ChangeEvent>, AppError> {
        Ok(MaintenancePort::list_changes_since(self.store.as_ref(), since_seq, limit).await?)
    }

    pub async fn create_snapshot(&self, target_path: &str) -> Result<(), AppError> {
        Ok(MaintenancePort::create_snapshot(self.store.as_ref(), target_path).await?)
    }

    // ==================== M6: FSRS-5 复习队列、知识点掌握度、热力图与语义检索 ====================

    pub async fn get_activity_heatmap(
        &self,
        days: Option<u32>,
    ) -> Result<Vec<DailyActivityPoint>, AppError> {
        Ok(StatsPort::get_activity_heatmap(self.store.as_ref(), days.unwrap_or(90)).await?)
    }

    pub async fn get_fsrs_parameters(&self) -> Result<FsrsParameters, AppError> {
        let raw = SettingsPort::get_setting(self.store.as_ref(), "fsrs_parameters").await?;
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
        Ok(ReviewPort::get_due_queue(self.store.as_ref(), bank_id, limit.unwrap_or(30)).await?)
    }

    pub async fn submit_review_rating(
        &self,
        question_id: i64,
        rating: FsrsRating,
    ) -> Result<FsrsReviewOutcome, AppError> {
        let params = self.get_fsrs_parameters().await?;
        Ok(
            ReviewPort::submit_review_rating(self.store.as_ref(), question_id, rating, &params)
                .await?,
        )
    }

    pub async fn get_review_forecast(
        &self,
        bank_id: Option<i64>,
        days: Option<u32>,
    ) -> Result<Vec<FsrsForecastDay>, AppError> {
        Ok(ReviewPort::get_forecast(self.store.as_ref(), bank_id, days.unwrap_or(14)).await?)
    }

    pub async fn optimize_fsrs_parameters(&self) -> Result<FsrsOptimizationResult, AppError> {
        let current = self.get_fsrs_parameters().await?;
        let samples = ReviewPort::list_optimization_samples(self.store.as_ref(), 2000).await?;
        let result = optimize_fsrs_parameters(&samples, &current);
        let next_params = FsrsParameters {
            weights: result.weights.clone(),
            desired_retention: current.desired_retention,
            maximum_interval: current.maximum_interval,
        };
        if let Ok(json_str) = serde_json::to_string(&next_params) {
            SettingsPort::set_setting(self.store.as_ref(), "fsrs_parameters", &json_str).await?;
            let _ = SettingsPort::add_operation_log(
                self.store.as_ref(),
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
        Ok(KnowledgePort::list_knowledge_points(self.store.as_ref(), bank_id).await?)
    }

    pub async fn create_knowledge_point(
        &self,
        bank_id: i64,
        name: String,
        parent_id: Option<i64>,
    ) -> Result<KnowledgePoint, AppError> {
        let clean = validate_non_blank(&name, ErrorCode::ValidationFailed, "知识点名称不能为空")?;
        Ok(
            KnowledgePort::create_knowledge_point(self.store.as_ref(), bank_id, &clean, parent_id)
                .await?,
        )
    }

    pub async fn delete_knowledge_point(&self, id: i64) -> Result<(), AppError> {
        Ok(KnowledgePort::delete_knowledge_point(self.store.as_ref(), id).await?)
    }

    pub async fn link_question_knowledge_points(
        &self,
        question_id: i64,
        kp_ids: Vec<i64>,
    ) -> Result<(), AppError> {
        Ok(
            KnowledgePort::link_question_knowledge_points(
                self.store.as_ref(),
                question_id,
                &kp_ids,
            )
            .await?,
        )
    }

    pub async fn get_knowledge_mastery(
        &self,
        bank_id: Option<i64>,
    ) -> Result<Vec<KnowledgeMastery>, AppError> {
        Ok(KnowledgePort::get_knowledge_mastery(self.store.as_ref(), bank_id).await?)
    }

    pub async fn find_semantic_duplicates(
        &self,
        bank_id: i64,
        threshold: Option<f64>,
    ) -> Result<SemanticDedupResult, AppError> {
        Ok(SemanticPort::find_semantic_duplicates(
            self.store.as_ref(),
            bank_id,
            threshold.unwrap_or(0.78),
        )
        .await?)
    }

    pub async fn find_similar_questions(
        &self,
        question_id: i64,
        limit: Option<u32>,
    ) -> Result<Vec<SimilarQuestion>, AppError> {
        Ok(SemanticPort::find_similar_questions(
            self.store.as_ref(),
            question_id,
            limit.unwrap_or(5),
        )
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
        Ok(SemanticPort::search_questions_semantic(
            self.store.as_ref(),
            bank_id,
            clean,
            limit.unwrap_or(10),
        )
        .await?)
    }
}
