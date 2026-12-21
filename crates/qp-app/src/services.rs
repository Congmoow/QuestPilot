use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use qp_domain::{
    AUTO_KNOWLEDGE_AI_ENABLED_KEY, ApiConfig, AppError, AutoKnowledgeAssignment,
    AutoKnowledgeResult, BankKnowledgeOverview, ChangeEvent, ChatHistory, ChatHistoryInput,
    CreatePromptInput, CreateQuestionBankInput, CreateQuestionInput, DailyActivityPoint,
    DashboardStats, DbHealthStatus, DedupResult, DomainError, DueReviewItem, ErrorCode,
    FsrsForecastDay, FsrsOptimizationResult, FsrsParameters, FsrsRating, FsrsReviewOutcome,
    ImportError, ImportResult, KnowledgeMastery, KnowledgePoint, OperationLog, PracticeFinishInput,
    PracticeRecord, PracticeRecordInput, PracticeStats, Prompt, Question, QuestionBank,
    QuestionKnowledgeLink, QuestionRevision, SemanticDedupResult, SimilarQuestion,
    TypeDistribution, WRONG_BOOK_THRESHOLD_KEY, WrongBookCount, WrongBookItem, WrongBookPolicy,
    WrongBookPracticeResult, default_if_blank, normalize_description, optimize_fsrs_parameters,
    validate_bank_name, validate_messages, validate_non_blank, validate_practice_counts,
    validate_theme,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ports::{AppPorts, Clock, SecretStore, SystemClock};

const SETTINGS_API_PROFILES_KEY: &str = "ai_api_profiles";
const SETTINGS_ACTIVE_PROFILE_ID_KEY: &str = "ai_active_profile_id";
static PROFILE_ID_SEQ: AtomicU64 = AtomicU64::new(1);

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

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PublicApiProfile {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub api_url: String,
    pub model_id: String,
    pub api_key_preview: String,
    pub has_api_key: bool,
    pub is_active: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SaveApiProfileInput {
    #[serde(default)]
    #[specta(optional)]
    pub id: Option<String>,
    pub name: String,
    pub provider: String,
    pub api_url: String,
    pub model_id: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    #[specta(optional)]
    pub copy_key_from_profile_id: Option<String>,
    #[serde(default)]
    #[specta(optional)]
    pub activate: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredApiProfile {
    id: String,
    name: String,
    provider: String,
    api_url: String,
    model_id: String,
    updated_at: String,
}

fn profile_secret_account(profile_id: &str) -> String {
    format!("ai_api_key_profile_{profile_id}")
}

fn generate_profile_id(clock: &dyn Clock) -> String {
    let seq = PROFILE_ID_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("profile-{}-{seq}", clock.now_unix_millis())
}

fn provider_display_name(provider: &str) -> &str {
    match provider.trim() {
        "openai" => "OpenAI",
        "anthropic" => "Claude",
        "gemini" => "Gemini",
        "deepseek" => "DeepSeek",
        "qwen" => "通义千问",
        "zhipu" => "智谱 GLM",
        "moonshot" => "Kimi",
        _ => "自定义",
    }
}

fn resolve_profile_name(raw_name: &str, provider: &str, model_id: &str) -> String {
    let trimmed = raw_name.trim();
    if !trimmed.is_empty() {
        return trimmed.chars().take(48).collect();
    }
    let label = provider_display_name(provider);
    let model = model_id.trim();
    if model.is_empty() {
        format!("{label} 配置")
    } else {
        format!("{label} · {model}")
    }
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

    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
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

    /// 显式迁移历史 SQLite 明文 API Key 与旧版单套 API 配置到密钥库与多方案表。
    /// 仅供应用启动（`AppState::initialize`）及写入边界显式调用，不在任何纯读路径触发。
    pub async fn migrate_legacy_api_config_if_needed(&self) -> Result<(), AppError> {
        let _guard = self.profile_lock.lock().await;
        self.migrate_legacy_api_config_locked().await
    }

    async fn migrate_legacy_api_config_locked(&self) -> Result<(), AppError> {
        // 1. 迁移 SQLite 明文 ai_api_key
        let keyring_key = self.secrets.read_api_key();
        let legacy_sql_key = self
            .ports
            .settings
            .get_setting("ai_api_key")
            .await?
            .unwrap_or_default()
            .trim()
            .to_string();

        match keyring_key {
            Some(_) => {
                if !legacy_sql_key.is_empty() {
                    self.ports
                        .settings
                        .apply_settings_batch(&[], &["ai_api_key"])
                        .await?;
                }
            }
            None => {
                if !legacy_sql_key.is_empty() {
                    match self.secrets.write_api_key(&legacy_sql_key) {
                        Ok(()) => {
                            tracing::info!("已将历史 SQLite 明文 API Key 迁入系统密钥库并清除明文");
                            self.ports
                                .settings
                                .apply_settings_batch(&[], &["ai_api_key"])
                                .await?;
                        }
                        Err(err) => {
                            tracing::warn!("迁移历史 API Key 至系统密钥库失败: {err}");
                        }
                    }
                }
            }
        }

        // 2. 若未初始化多方案表或激活 ID 失效，则一次性纳管
        let profiles = self.load_raw_profiles().await?;
        let active_id = self
            .ports
            .settings
            .get_setting(SETTINGS_ACTIVE_PROFILE_ID_KEY)
            .await?
            .filter(|s| !s.trim().is_empty());

        if profiles.is_empty() {
            let existing_url = self.ports.settings.get_setting("ai_api_url").await?;
            let existing_model = self.ports.settings.get_setting("ai_model_id").await?;
            let existing_provider = self.ports.settings.get_setting("ai_provider").await?;
            let existing_key = self.read_effective_api_key().await?;
            let has_legacy_cfg = existing_url
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
                || !existing_key.trim().is_empty();

            if has_legacy_cfg {
                let id = "profile-default".to_string();
                let provider = existing_provider
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "custom".to_string());
                let api_url = existing_url
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "https://api.openai.com".to_string());
                let model_id = existing_model
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "gpt-4o-mini".to_string());
                let name = resolve_profile_name("", &provider, &model_id);
                if !existing_key.trim().is_empty() {
                    self.secrets
                        .write_named_secret(&profile_secret_account(&id), existing_key.trim())?;
                }
                let initialized = vec![StoredApiProfile {
                    id: id.clone(),
                    name,
                    provider,
                    api_url,
                    model_id,
                    updated_at: self.clock.now_unix_millis().to_string(),
                }];
                let json = serde_json::to_string(&initialized)
                    .map_err(|e| DomainError::Config(format!("序列化 API 配置方案失败: {e}")))?;
                self.ports
                    .settings
                    .apply_settings_batch(
                        &[
                            (SETTINGS_API_PROFILES_KEY, &json),
                            (SETTINGS_ACTIVE_PROFILE_ID_KEY, &id),
                        ],
                        &[],
                    )
                    .await?;
            }
        } else if active_id
            .as_deref()
            .is_none_or(|id| !profiles.iter().any(|p| p.id == id))
        {
            let first_id = profiles[0].id.clone();
            self.ports
                .settings
                .apply_settings_batch(&[(SETTINGS_ACTIVE_PROFILE_ID_KEY, &first_id)], &[])
                .await?;
        }

        Ok(())
    }

    async fn read_effective_api_key(&self) -> Result<String, AppError> {
        if let Some(key) = self.secrets.read_api_key() {
            return Ok(key);
        }
        let legacy = self
            .ports
            .settings
            .get_setting("ai_api_key")
            .await?
            .unwrap_or_default()
            .trim()
            .to_string();
        Ok(legacy)
    }

    /// 读取完整 API 配置（纯读，绝不修改 SQLite 或系统密钥库）。
    pub async fn get_api_config_internal(&self) -> Result<ApiConfig, AppError> {
        let api_key = self.read_effective_api_key().await?;
        Ok(ApiConfig {
            api_key,
            api_url: self
                .ports
                .settings
                .get_setting("ai_api_url")
                .await?
                .unwrap_or_else(|| "https://api.openai.com".to_string()),
            model_id: self
                .ports
                .settings
                .get_setting("ai_model_id")
                .await?
                .unwrap_or_else(|| "gpt-3.5-turbo".to_string()),
            provider: self
                .ports
                .settings
                .get_setting("ai_provider")
                .await?
                .unwrap_or_else(|| "custom".to_string()),
        })
    }

    /// 读取脱敏后的 API 配置（纯读，绝不修改 SQLite 或系统密钥库）。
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

    /// 保存 API 配置：非空密钥**仅写入系统密钥库**并原子提交所有 SQLite 设置项。
    pub async fn set_api_config(&self, config: ApiConfig) -> Result<(), AppError> {
        let _guard = self.profile_lock.lock().await;
        self.migrate_legacy_api_config_locked().await?;

        let trimmed_key = config.api_key.trim();
        let resolved_url = default_if_blank(&config.api_url, "https://api.openai.com");
        let resolved_model = default_if_blank(&config.model_id, "gpt-3.5-turbo");
        let resolved_provider = default_if_blank(&config.provider, "custom");

        let active_id = self
            .ports
            .settings
            .get_setting(SETTINGS_ACTIVE_PROFILE_ID_KEY)
            .await?;
        let mut stored_profiles = if active_id.is_some() {
            Some(self.load_raw_profiles().await?)
        } else {
            None
        };
        let active_profile_exists = active_id
            .as_deref()
            .zip(stored_profiles.as_deref())
            .is_some_and(|(id, list)| list.iter().any(|p| p.id == id));

        // 准备 SQLite 原子批写内容
        let updated_profiles_json = if let Some(ref id) = active_id
            && let Some(ref mut stored) = stored_profiles
            && let Some(item) = stored.iter_mut().find(|p| p.id == *id)
        {
            item.provider = resolved_provider.clone();
            item.api_url = resolved_url.clone();
            item.model_id = resolved_model.clone();
            item.updated_at = self.clock.now_unix_millis().to_string();
            Some(
                serde_json::to_string(stored)
                    .map_err(|e| DomainError::Config(format!("序列化 API 配置方案失败: {e}")))?,
            )
        } else {
            None
        };

        let mut upserts = vec![
            ("ai_api_url", resolved_url.as_str()),
            ("ai_model_id", resolved_model.as_str()),
            ("ai_provider", resolved_provider.as_str()),
        ];
        if let Some(ref json) = updated_profiles_json {
            upserts.push((SETTINGS_API_PROFILES_KEY, json.as_str()));
        }
        let deletes: &[&str] = if !trimmed_key.is_empty() {
            &["ai_api_key"]
        } else {
            &[]
        };

        // 若有新密钥，先写入密钥库并准备回滚闭包，再一次性原子更新 SQLite
        if !trimmed_key.is_empty() {
            let prev_main = self.secrets.read_api_key();
            let prev_profile_key = if active_profile_exists && let Some(id) = active_id.as_deref() {
                let slot = profile_secret_account(id);
                let prev = self.secrets.read_named_secret(&slot);
                self.secrets.write_named_secret(&slot, trimmed_key)?;
                Some((slot, prev))
            } else {
                None
            };
            if let Err(err) = self.secrets.write_api_key(trimmed_key) {
                if let Some((slot, prev)) = prev_profile_key {
                    restore_named_secret(self.secrets.as_ref(), &slot, prev);
                }
                return Err(err.into());
            }

            if let Err(db_err) = self
                .ports
                .settings
                .apply_settings_batch(&upserts, deletes)
                .await
            {
                restore_main_secret(self.secrets.as_ref(), prev_main);
                if let Some((slot, prev)) = prev_profile_key {
                    restore_named_secret(self.secrets.as_ref(), &slot, prev);
                }
                return Err(db_err.into());
            }
        } else {
            self.ports
                .settings
                .apply_settings_batch(&upserts, deletes)
                .await?;
        }

        self.ports
            .settings
            .add_operation_log("更改设置", "更新 AI API 配置")
            .await?;
        Ok(())
    }

    // ==================== 多套 AI API 配置方案 ====================

    async fn load_raw_profiles(&self) -> Result<Vec<StoredApiProfile>, AppError> {
        let raw = self
            .ports
            .settings
            .get_setting(SETTINGS_API_PROFILES_KEY)
            .await?;
        let Some(text) = raw.filter(|s| !s.trim().is_empty()) else {
            return Ok(Vec::new());
        };
        Ok(serde_json::from_str::<Vec<StoredApiProfile>>(&text).unwrap_or_default())
    }

    /// 纯读获取当前配置方案列表与激活 ID（不落盘、不写密钥库）。
    async fn read_profiles_state(
        &self,
    ) -> Result<(Vec<StoredApiProfile>, Option<String>, bool), AppError> {
        let profiles = self.load_raw_profiles().await?;
        let active_id = self
            .ports
            .settings
            .get_setting(SETTINGS_ACTIVE_PROFILE_ID_KEY)
            .await?
            .filter(|s| !s.trim().is_empty());

        if profiles.is_empty() {
            let existing_url = self.ports.settings.get_setting("ai_api_url").await?;
            let existing_model = self.ports.settings.get_setting("ai_model_id").await?;
            let existing_provider = self.ports.settings.get_setting("ai_provider").await?;
            let existing_key = self.read_effective_api_key().await?;
            let has_legacy_cfg = existing_url
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
                || !existing_key.trim().is_empty();

            if has_legacy_cfg {
                let id = "profile-default".to_string();
                let provider = existing_provider
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "custom".to_string());
                let api_url = existing_url
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "https://api.openai.com".to_string());
                let model_id = existing_model
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "gpt-4o-mini".to_string());
                let name = resolve_profile_name("", &provider, &model_id);
                let synthetic = vec![StoredApiProfile {
                    id: id.clone(),
                    name,
                    provider,
                    api_url,
                    model_id,
                    updated_at: String::new(),
                }];
                return Ok((synthetic, Some(id), true));
            }
            return Ok((Vec::new(), None, false));
        }

        let resolved_active = if active_id
            .as_deref()
            .is_some_and(|id| profiles.iter().any(|p| p.id == id))
        {
            active_id
        } else {
            Some(profiles[0].id.clone())
        };
        Ok((profiles, resolved_active, false))
    }

    fn to_public_profile(
        &self,
        profile: &StoredApiProfile,
        active_id: Option<&str>,
        legacy_fallback_key: Option<&str>,
    ) -> PublicApiProfile {
        let key = self
            .secrets
            .read_named_secret(&profile_secret_account(&profile.id))
            .filter(|s| !s.trim().is_empty())
            .or_else(|| legacy_fallback_key.map(str::to_string))
            .unwrap_or_default();
        let trimmed = key.trim();
        PublicApiProfile {
            id: profile.id.clone(),
            name: profile.name.clone(),
            provider: profile.provider.clone(),
            api_url: profile.api_url.clone(),
            model_id: profile.model_id.clone(),
            api_key_preview: mask_api_key(trimmed),
            has_api_key: !trimmed.is_empty(),
            is_active: active_id == Some(profile.id.as_str()),
            updated_at: profile.updated_at.clone(),
        }
    }

    pub async fn list_api_profiles(&self) -> Result<Vec<PublicApiProfile>, AppError> {
        let (profiles, active_id, is_synthetic) = self.read_profiles_state().await?;
        let fallback_key = if is_synthetic {
            Some(self.read_effective_api_key().await?)
        } else {
            None
        };
        Ok(profiles
            .iter()
            .map(|p| self.to_public_profile(p, active_id.as_deref(), fallback_key.as_deref()))
            .collect())
    }

    pub fn get_profile_api_key_internal(&self, profile_id: &str) -> Option<String> {
        let trimmed = profile_id.trim();
        if trimmed.is_empty() {
            return None;
        }
        self.secrets
            .read_named_secret(&profile_secret_account(trimmed))
    }

    /// 读取指定配置方案的完整配置（纯读，不存在时返回 `NotFound`）。
    pub async fn get_profile_api_config_internal(
        &self,
        profile_id: &str,
    ) -> Result<ApiConfig, AppError> {
        let trimmed = validate_non_blank(
            profile_id,
            ErrorCode::ValidationFailed,
            "配置方案 ID 不能为空",
        )?;
        let (profiles, _, is_synthetic) = self.read_profiles_state().await?;
        let Some(profile) = profiles.into_iter().find(|p| p.id == trimmed) else {
            return Err(DomainError::not_found(
                ErrorCode::NotFound,
                format!("未找到指定 API 配置方案：{trimmed}"),
            )
            .into());
        };
        let mut api_key = self
            .secrets
            .read_named_secret(&profile_secret_account(&profile.id))
            .unwrap_or_default();
        if api_key.trim().is_empty() && is_synthetic {
            api_key = self.read_effective_api_key().await?;
        }
        Ok(ApiConfig {
            api_key,
            api_url: profile.api_url,
            model_id: profile.model_id,
            provider: profile.provider,
        })
    }

    pub async fn save_api_profile(
        &self,
        input: SaveApiProfileInput,
    ) -> Result<PublicApiProfile, AppError> {
        let _guard = self.profile_lock.lock().await;
        self.migrate_legacy_api_config_locked().await?;

        let mut profiles = self.load_raw_profiles().await?;
        let mut active_id = self
            .ports
            .settings
            .get_setting(SETTINGS_ACTIVE_PROFILE_ID_KEY)
            .await?
            .filter(|s| !s.trim().is_empty());

        let api_url = validate_non_blank(
            &input.api_url,
            ErrorCode::ValidationFailed,
            "API 地址不能为空",
        )?;
        let provider = default_if_blank(&input.provider, "custom");
        let model_id = default_if_blank(&input.model_id, "gpt-4o-mini");
        let name = resolve_profile_name(&input.name, &provider, &model_id);
        let trimmed_key = input.api_key.trim().to_string();
        let now = self.clock.now_unix_millis().to_string();

        let requested_id = input
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let (target_id, is_update) = match requested_id {
            Some(id) if profiles.iter().any(|p| p.id == id) => (id, true),
            _ => (generate_profile_id(self.clock.as_ref()), false),
        };

        let secret_slot = profile_secret_account(&target_id);
        let key_to_write = if !trimmed_key.is_empty() {
            Some(trimmed_key)
        } else if !is_update
            && let Some(src_id) = input
                .copy_key_from_profile_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            self.secrets
                .read_named_secret(&profile_secret_account(src_id))
        } else {
            None
        };

        let updated_profile = StoredApiProfile {
            id: target_id.clone(),
            name: name.clone(),
            provider,
            api_url,
            model_id,
            updated_at: now,
        };

        if let Some(existing) = profiles.iter_mut().find(|p| p.id == target_id) {
            *existing = updated_profile.clone();
        } else {
            profiles.push(updated_profile.clone());
        }

        let should_activate = input.activate.unwrap_or(true)
            || active_id.as_deref() == Some(target_id.as_str())
            || profiles.len() == 1;

        let profiles_json = serde_json::to_string(&profiles)
            .map_err(|e| DomainError::Config(format!("序列化 API 配置方案失败: {e}")))?;

        let mut upserts = vec![(SETTINGS_API_PROFILES_KEY, profiles_json.as_str())];
        let deletes: &[&str] = if should_activate {
            upserts.push((SETTINGS_ACTIVE_PROFILE_ID_KEY, updated_profile.id.as_str()));
            upserts.push(("ai_api_url", updated_profile.api_url.as_str()));
            upserts.push(("ai_model_id", updated_profile.model_id.as_str()));
            upserts.push(("ai_provider", updated_profile.provider.as_str()));
            &["ai_api_key"]
        } else {
            &[]
        };

        // 先写入密钥库槽位（失败不污染 SQLite），再原子提交 SQLite（失败回滚密钥槽位）
        let prev_slot_key = if let Some(ref key) = key_to_write {
            let prev = self.secrets.read_named_secret(&secret_slot);
            self.secrets.write_named_secret(&secret_slot, key)?;
            Some(prev)
        } else {
            None
        };

        if let Err(db_err) = self
            .ports
            .settings
            .apply_settings_batch(&upserts, deletes)
            .await
        {
            if let Some(prev) = prev_slot_key {
                restore_named_secret(self.secrets.as_ref(), &secret_slot, prev);
            }
            return Err(db_err.into());
        }

        if should_activate {
            let effective_key = self.secrets.read_named_secret(&secret_slot);
            match effective_key {
                Some(key) if !key.trim().is_empty() => {
                    self.secrets.write_api_key(key.trim())?;
                }
                _ => {
                    self.secrets.delete_api_key()?;
                }
            }
            active_id = Some(target_id.clone());
        }

        self.ports
            .settings
            .add_operation_log(
                "更改设置",
                &format!(
                    "{} AI API 配置方案：{}",
                    if is_update { "更新" } else { "新建" },
                    name
                ),
            )
            .await?;

        Ok(self.to_public_profile(&updated_profile, active_id.as_deref(), None))
    }

    pub async fn activate_api_profile(
        &self,
        profile_id: &str,
    ) -> Result<PublicApiConfig, AppError> {
        let _guard = self.profile_lock.lock().await;
        self.migrate_legacy_api_config_locked().await?;

        let trimmed_id = validate_non_blank(
            profile_id,
            ErrorCode::ValidationFailed,
            "配置方案 ID 不能为空",
        )?;
        let profiles = self.load_raw_profiles().await?;
        let Some(target) = profiles.iter().find(|p| p.id == trimmed_id) else {
            return Err(DomainError::not_found(
                ErrorCode::NotFound,
                format!("未找到指定 API 配置方案：{trimmed_id}"),
            )
            .into());
        };

        self.ports
            .settings
            .apply_settings_batch(
                &[
                    (SETTINGS_ACTIVE_PROFILE_ID_KEY, target.id.as_str()),
                    ("ai_api_url", target.api_url.as_str()),
                    ("ai_model_id", target.model_id.as_str()),
                    ("ai_provider", target.provider.as_str()),
                ],
                &["ai_api_key"],
            )
            .await?;

        let profile_key = self
            .secrets
            .read_named_secret(&profile_secret_account(&target.id));
        match profile_key {
            Some(key) if !key.trim().is_empty() => {
                self.secrets.write_api_key(key.trim())?;
            }
            _ => {
                self.secrets.delete_api_key()?;
            }
        }

        self.ports
            .settings
            .add_operation_log(
                "更改设置",
                &format!("切换 AI API 配置方案：{}", target.name),
            )
            .await?;
        self.get_public_api_config().await
    }

    pub async fn delete_api_profile(
        &self,
        profile_id: &str,
    ) -> Result<Vec<PublicApiProfile>, AppError> {
        let _guard = self.profile_lock.lock().await;
        self.migrate_legacy_api_config_locked().await?;

        let trimmed_id = validate_non_blank(
            profile_id,
            ErrorCode::ValidationFailed,
            "配置方案 ID 不能为空",
        )?;
        let mut profiles = self.load_raw_profiles().await?;
        let active_id = self
            .ports
            .settings
            .get_setting(SETTINGS_ACTIVE_PROFILE_ID_KEY)
            .await?
            .filter(|s| !s.trim().is_empty());

        let Some(pos) = profiles.iter().position(|p| p.id == trimmed_id) else {
            return Err(DomainError::not_found(
                ErrorCode::NotFound,
                format!("未找到指定 API 配置方案：{trimmed_id}"),
            )
            .into());
        };
        let removed = profiles.remove(pos);
        let deleting_active = active_id.as_deref() == Some(removed.id.as_str());
        let next_active_profile = if deleting_active {
            profiles.first().cloned()
        } else {
            None
        };
        let next_active_id = if deleting_active {
            next_active_profile.as_ref().map(|p| p.id.clone())
        } else {
            active_id
        };

        let profiles_json = serde_json::to_string(&profiles)
            .map_err(|e| DomainError::Config(format!("序列化 API 配置方案失败: {e}")))?;

        let mut upserts = vec![(SETTINGS_API_PROFILES_KEY, profiles_json.as_str())];
        let deletes: &[&str] = if deleting_active {
            if let Some(ref first) = next_active_profile {
                upserts.push((SETTINGS_ACTIVE_PROFILE_ID_KEY, first.id.as_str()));
                upserts.push(("ai_api_url", first.api_url.as_str()));
                upserts.push(("ai_model_id", first.model_id.as_str()));
                upserts.push(("ai_provider", first.provider.as_str()));
                &["ai_api_key"]
            } else {
                &[SETTINGS_ACTIVE_PROFILE_ID_KEY, "ai_api_key"]
            }
        } else {
            &[]
        };

        // 严格顺序：先原子提交 SQLite 更新，成功后再删除密钥库槽位（避免 DB 失败导致密钥不可逆丢失）
        self.ports
            .settings
            .apply_settings_batch(&upserts, deletes)
            .await?;

        self.secrets
            .delete_named_secret(&profile_secret_account(&removed.id))?;
        if deleting_active {
            if let Some(ref first) = next_active_profile {
                match self
                    .secrets
                    .read_named_secret(&profile_secret_account(&first.id))
                {
                    Some(key) if !key.trim().is_empty() => {
                        self.secrets.write_api_key(key.trim())?;
                    }
                    _ => {
                        self.secrets.delete_api_key()?;
                    }
                }
            } else {
                self.secrets.delete_api_key()?;
            }
        }

        self.ports
            .settings
            .add_operation_log(
                "更改设置",
                &format!("删除 AI API 配置方案：{}", removed.name),
            )
            .await?;

        Ok(profiles
            .iter()
            .map(|p| self.to_public_profile(p, next_active_id.as_deref(), None))
            .collect())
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

fn restore_named_secret(secrets: &dyn SecretStore, slot: &str, prev: Option<String>) {
    match prev {
        Some(old) => {
            let _ = secrets.write_named_secret(slot, &old);
        }
        None => {
            let _ = secrets.delete_named_secret(slot);
        }
    }
}

fn restore_main_secret(secrets: &dyn SecretStore, prev: Option<String>) {
    match prev {
        Some(old) => {
            let _ = secrets.write_api_key(&old);
        }
        None => {
            let _ = secrets.delete_api_key();
        }
    }
}
