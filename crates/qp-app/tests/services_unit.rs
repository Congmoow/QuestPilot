use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use qp_app::{
    AppPorts, AppServices, BankPort, ChatHistoryPort, Clock, DraftPort, KnowledgePort,
    MaintenancePort, PracticePort, PromptPort, QuestionPort, ReviewPort, SaveApiProfileInput,
    SecretStore, SemanticPort, SettingsPort, StatsPort, WrongBookPort,
};
use qp_domain::{
    ApiConfig, AutoKnowledgeAssignment, AutoKnowledgeResult, BankKnowledgeOverview, ChangeEvent,
    ChatHistory, CreateQuestionBankInput, CreateQuestionInput, DailyActivityPoint, DashboardStats,
    DbHealthStatus, DedupResult, DomainError, DueReviewItem, ErrorCode, FsrsForecastDay,
    FsrsOptimizationSample, FsrsParameters, FsrsRating, FsrsReviewOutcome, ImportResult,
    KnowledgeMastery, KnowledgePoint, OperationLog, PracticeFinishInput, PracticeRecord,
    PracticeRecordInput, PracticeStats, Prompt, Question, QuestionBank, QuestionKnowledgeLink,
    QuestionRevision, ReviewCardState, ReviewState, SemanticDedupResult, SimilarQuestion,
    TypeDistribution, WRONG_BOOK_THRESHOLD_KEY, WrongBookCount, WrongBookItem,
    WrongBookPracticeResult,
};
use serde_json::Value;

// ── Lightweight In-Memory Fakes (Zero SQLite) ────────────────────────────────

#[derive(Default)]
struct FakeClock {
    millis: i64,
}

impl Clock for FakeClock {
    fn now_utc_sqlite(&self) -> String {
        "2026-06-01 12:00:00".to_string()
    }
    fn now_unix_millis(&self) -> i64 {
        self.millis
    }
}

#[derive(Default)]
struct FakeSecrets {
    data: Mutex<HashMap<String, String>>,
    write_calls: AtomicUsize,
    delete_calls: AtomicUsize,
    active_writes: AtomicUsize,
    max_active_writes: AtomicUsize,
    write_delay_ms: AtomicUsize,
    fail_next_main_write: AtomicBool,
    fail_next_main_delete: AtomicBool,
    fail_next_profile_delete: AtomicBool,
    fail_all_main_writes: AtomicBool,
    fail_strict_reads: AtomicBool,
    strict_reads: AtomicUsize,
    fail_after_strict_reads: AtomicUsize,
    fail_next_named_write_after_insert: AtomicBool,
}

impl FakeSecrets {
    fn get_slot(&self, account: &str) -> Option<String> {
        self.data.lock().unwrap().get(account).cloned()
    }

    fn max_active_writes(&self) -> usize {
        self.max_active_writes.load(Ordering::SeqCst)
    }

    fn strict_read_error(&self) -> Result<(), DomainError> {
        let count = self.strict_reads.fetch_add(1, Ordering::SeqCst) + 1;
        let fail_after = self.fail_after_strict_reads.load(Ordering::SeqCst);
        if self.fail_strict_reads.load(Ordering::SeqCst) || (fail_after > 0 && count >= fail_after)
        {
            Err(DomainError::SecretStore(
                "simulated keyring read failure".into(),
            ))
        } else {
            Ok(())
        }
    }

    fn reset_strict_reads(&self) {
        self.strict_reads.store(0, Ordering::SeqCst);
    }
}

impl SecretStore for FakeSecrets {
    fn read_api_key(&self) -> Option<String> {
        self.read_named_secret("ai_api_key")
    }
    fn try_read_api_key(&self) -> Result<Option<String>, DomainError> {
        self.strict_read_error()?;
        Ok(self.read_api_key())
    }
    fn write_api_key(&self, key: &str) -> Result<(), DomainError> {
        self.write_named_secret("ai_api_key", key)
    }
    fn delete_api_key(&self) -> Result<(), DomainError> {
        self.delete_named_secret("ai_api_key")
    }
    fn read_named_secret(&self, account: &str) -> Option<String> {
        self.data.lock().unwrap().get(account).cloned()
    }
    fn try_read_named_secret(&self, account: &str) -> Result<Option<String>, DomainError> {
        self.strict_read_error()?;
        Ok(self.read_named_secret(account))
    }
    fn write_named_secret(&self, account: &str, key: &str) -> Result<(), DomainError> {
        self.write_calls.fetch_add(1, Ordering::SeqCst);
        if account == "ai_api_key"
            && (self.fail_all_main_writes.load(Ordering::SeqCst)
                || self.fail_next_main_write.swap(false, Ordering::SeqCst))
        {
            return Err(DomainError::SecretStore(
                "simulated main key failure".into(),
            ));
        }
        let active = self.active_writes.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_active_writes.fetch_max(active, Ordering::SeqCst);
        let delay_ms = self.write_delay_ms.load(Ordering::SeqCst);
        if delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(delay_ms as u64));
        }
        self.data
            .lock()
            .unwrap()
            .insert(account.to_string(), key.to_string());
        self.active_writes.fetch_sub(1, Ordering::SeqCst);
        if self
            .fail_next_named_write_after_insert
            .swap(false, Ordering::SeqCst)
        {
            return Err(DomainError::SecretStore(
                "simulated keyring write verification failure".into(),
            ));
        }
        Ok(())
    }
    fn delete_named_secret(&self, account: &str) -> Result<(), DomainError> {
        self.delete_calls.fetch_add(1, Ordering::SeqCst);
        if account != "ai_api_key" && self.fail_next_profile_delete.swap(false, Ordering::SeqCst) {
            return Err(DomainError::SecretStore(
                "simulated profile slot cleanup failure".into(),
            ));
        }
        if account == "ai_api_key" && self.fail_next_main_delete.swap(false, Ordering::SeqCst) {
            return Err(DomainError::SecretStore(
                "simulated main key delete failure".into(),
            ));
        }
        self.data.lock().unwrap().remove(account);
        Ok(())
    }
}

#[derive(Default)]
struct FakeBankRepo {
    banks: Mutex<Vec<QuestionBank>>,
}

#[async_trait]
impl BankPort for FakeBankRepo {
    async fn create(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<QuestionBank, DomainError> {
        let mut list = self.banks.lock().unwrap();
        let id = (list.len() as i64) + 1;
        let bank = QuestionBank {
            id,
            name: name.to_string(),
            description: description.map(str::to_string),
            created_at: "2026-06-01 12:00:00".into(),
            updated_at: "2026-06-01 12:00:00".into(),
            question_count: 0,
        };
        list.push(bank.clone());
        Ok(bank)
    }
    async fn list_all(&self) -> Result<Vec<QuestionBank>, DomainError> {
        Ok(self.banks.lock().unwrap().clone())
    }
    async fn find_by_id(&self, id: i64) -> Result<Option<QuestionBank>, DomainError> {
        Ok(self
            .banks
            .lock()
            .unwrap()
            .iter()
            .find(|b| b.id == id)
            .cloned())
    }
    async fn update(
        &self,
        id: i64,
        name: &str,
        description: Option<&str>,
    ) -> Result<Option<QuestionBank>, DomainError> {
        let mut list = self.banks.lock().unwrap();
        let Some(bank) = list.iter_mut().find(|b| b.id == id) else {
            return Ok(None);
        };
        bank.name = name.to_string();
        bank.description = description.map(str::to_string);
        Ok(Some(bank.clone()))
    }
    async fn delete(&self, id: i64) -> Result<(), DomainError> {
        self.banks.lock().unwrap().retain(|b| b.id != id);
        Ok(())
    }
}

#[derive(Default)]
struct FakeQuestionRepo {
    questions: Mutex<Vec<Question>>,
}

#[async_trait]
impl QuestionPort for FakeQuestionRepo {
    async fn create(
        &self,
        bank_id: i64,
        data: CreateQuestionInput,
    ) -> Result<Question, DomainError> {
        let mut list = self.questions.lock().unwrap();
        let id = (list.len() as i64) + 1;
        let q = Question {
            id,
            bank_id,
            r#type: data.r#type,
            content: data.content,
            options: data.options,
            answer: data.answer,
            analysis: data.analysis,
            created_at: "2026-06-01 12:00:00".into(),
            updated_at: "2026-06-01 12:00:00".into(),
        };
        list.push(q.clone());
        Ok(q)
    }
    async fn create_batch(
        &self,
        _bank_id: i64,
        _questions: Vec<CreateQuestionInput>,
    ) -> Result<ImportResult, DomainError> {
        unimplemented!()
    }
    async fn get_by_bank_paginated(
        &self,
        _bank_id: i64,
        _offset: u32,
        _limit: u32,
        _question_type: Option<&str>,
    ) -> Result<(Vec<Question>, i64), DomainError> {
        unimplemented!()
    }
    async fn search_paginated(
        &self,
        _bank_id: i64,
        _keyword: &str,
        _offset: u32,
        _limit: u32,
        _question_type: Option<&str>,
    ) -> Result<(Vec<Question>, i64), DomainError> {
        unimplemented!()
    }
    async fn get_random(
        &self,
        _bank_id: i64,
        _limit: Option<u32>,
        _question_type: Option<&str>,
    ) -> Result<Vec<Question>, DomainError> {
        unimplemented!()
    }
    async fn find_by_id(&self, id: i64) -> Result<Option<Question>, DomainError> {
        Ok(self
            .questions
            .lock()
            .unwrap()
            .iter()
            .find(|q| q.id == id)
            .cloned())
    }
    async fn find_by_ids(&self, _ids: &[i64]) -> Result<Vec<Question>, DomainError> {
        unimplemented!()
    }
    async fn list_filtered_paginated(
        &self,
        _bank_id: Option<i64>,
        _only_without_analysis: bool,
        _question_type: Option<&str>,
        _offset: u32,
        _limit: u32,
    ) -> Result<(Vec<Question>, i64), DomainError> {
        unimplemented!()
    }
    async fn get_analysis_counts_by_bank(&self) -> Result<Vec<(i64, i64)>, DomainError> {
        unimplemented!()
    }
    async fn update(
        &self,
        _id: i64,
        _data: CreateQuestionInput,
    ) -> Result<Option<Question>, DomainError> {
        unimplemented!()
    }
    async fn soft_delete(&self, _ids: &[i64]) -> Result<(), DomainError> {
        unimplemented!()
    }
    async fn restore(&self, _ids: &[i64]) -> Result<u64, DomainError> {
        unimplemented!()
    }
    async fn list_trash(&self, _bank_id: Option<i64>) -> Result<Vec<Question>, DomainError> {
        unimplemented!()
    }
    async fn list_revisions(
        &self,
        _question_id: i64,
    ) -> Result<Vec<QuestionRevision>, DomainError> {
        unimplemented!()
    }
    async fn find_duplicates(&self, _bank_id: i64) -> Result<DedupResult, DomainError> {
        unimplemented!()
    }
    async fn prepare_export(&self, _bank_id: i64) -> Result<(String, Vec<Question>), DomainError> {
        unimplemented!()
    }
}

#[derive(Default)]
struct FakeSettingsRepo {
    kv: Mutex<HashMap<String, String>>,
    write_calls: AtomicUsize,
    fail_next_batch: AtomicBool,
    fail_operation_log: AtomicBool,
}

impl FakeSettingsRepo {
    fn seed(&self, key: &str, value: &str) {
        self.kv
            .lock()
            .unwrap()
            .insert(key.to_string(), value.to_string());
    }
    fn get_raw(&self, key: &str) -> Option<String> {
        self.kv.lock().unwrap().get(key).cloned()
    }
}

#[async_trait]
impl SettingsPort for FakeSettingsRepo {
    async fn get_setting(&self, key: &str) -> Result<Option<String>, DomainError> {
        Ok(self.kv.lock().unwrap().get(key).cloned())
    }
    async fn set_setting(&self, key: &str, value: &str) -> Result<(), DomainError> {
        self.write_calls.fetch_add(1, Ordering::SeqCst);
        self.kv
            .lock()
            .unwrap()
            .insert(key.to_string(), value.to_string());
        Ok(())
    }
    async fn delete_setting(&self, key: &str) -> Result<(), DomainError> {
        self.write_calls.fetch_add(1, Ordering::SeqCst);
        self.kv.lock().unwrap().remove(key);
        Ok(())
    }
    async fn apply_settings_batch(
        &self,
        upserts: &[(&str, &str)],
        deletes: &[&str],
    ) -> Result<(), DomainError> {
        if self.fail_next_batch.swap(false, Ordering::SeqCst) {
            return Err(DomainError::Database("simulated batch failure".into()));
        }
        self.write_calls.fetch_add(1, Ordering::SeqCst);
        let mut map = self.kv.lock().unwrap();
        for &(k, v) in upserts {
            map.insert(k.to_string(), v.to_string());
        }
        for &k in deletes {
            map.remove(k);
        }
        Ok(())
    }
    async fn add_operation_log(&self, _action: &str, _detail: &str) -> Result<(), DomainError> {
        if self.fail_operation_log.swap(false, Ordering::SeqCst) {
            return Err(DomainError::Database(
                "simulated operation log failure".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Default)]
struct FakeReviewRepo {
    last_threshold: AtomicU32,
    samples: Mutex<Vec<FsrsOptimizationSample>>,
}

#[async_trait]
impl ReviewPort for FakeReviewRepo {
    async fn get_due_queue(
        &self,
        _bank_id: Option<i64>,
        _limit: u32,
    ) -> Result<Vec<DueReviewItem>, DomainError> {
        unimplemented!()
    }
    async fn submit_review_rating(
        &self,
        question_id: i64,
        _rating: FsrsRating,
        _params: &FsrsParameters,
        wrong_book_threshold: u32,
    ) -> Result<FsrsReviewOutcome, DomainError> {
        self.last_threshold
            .store(wrong_book_threshold, Ordering::SeqCst);
        Ok(FsrsReviewOutcome {
            state: ReviewState {
                question_id,
                stability: 2.0,
                difficulty: 5.0,
                lapses: 0,
                reps: 1,
                consecutive_correct: 1,
                state: ReviewCardState::Review,
                due_at: "2026-06-03 12:00:00".into(),
                last_review_at: Some("2026-06-01 12:00:00".into()),
            },
            interval_days: 2.0,
            retrievability: 1.0,
        })
    }
    async fn get_forecast(
        &self,
        _bank_id: Option<i64>,
        _days: u32,
    ) -> Result<Vec<FsrsForecastDay>, DomainError> {
        unimplemented!()
    }
    async fn list_optimization_samples(
        &self,
        _limit: u32,
    ) -> Result<Vec<FsrsOptimizationSample>, DomainError> {
        Ok(self.samples.lock().unwrap().clone())
    }
}

struct StubPort;

#[async_trait]
impl PracticePort for StubPort {
    async fn save_record(&self, _record: PracticeRecordInput) -> Result<(), DomainError> {
        unimplemented!()
    }
    async fn finish_session(
        &self,
        _input: &PracticeFinishInput,
        _threshold: i64,
    ) -> Result<(), DomainError> {
        unimplemented!()
    }
    async fn get_records(
        &self,
        _bank_id: i64,
        _limit: Option<u32>,
    ) -> Result<Vec<PracticeRecord>, DomainError> {
        unimplemented!()
    }
    async fn get_all_stats(&self) -> Result<Vec<PracticeStats>, DomainError> {
        unimplemented!()
    }
}

#[async_trait]
impl WrongBookPort for StubPort {
    async fn get_counts_by_bank(&self) -> Result<Vec<WrongBookCount>, DomainError> {
        unimplemented!()
    }
    async fn get_items_paginated(
        &self,
        _bank_id: Option<i64>,
        _offset: u32,
        _limit: u32,
    ) -> Result<(Vec<WrongBookItem>, i64), DomainError> {
        unimplemented!()
    }
    async fn get_random_questions(
        &self,
        _bank_id: Option<i64>,
        _limit: Option<u32>,
    ) -> Result<Vec<Question>, DomainError> {
        unimplemented!()
    }
    async fn update_from_practice(
        &self,
        _results: &[WrongBookPracticeResult],
        _threshold: i64,
    ) -> Result<(), DomainError> {
        unimplemented!()
    }
    async fn remove_item(&self, _question_id: i64) -> Result<(), DomainError> {
        unimplemented!()
    }
    async fn clear(&self, _bank_id: Option<i64>) -> Result<(), DomainError> {
        unimplemented!()
    }
}

#[async_trait]
impl StatsPort for StubPort {
    async fn get_dashboard(&self) -> Result<DashboardStats, DomainError> {
        unimplemented!()
    }
    async fn get_operation_logs(
        &self,
        _limit: Option<u32>,
    ) -> Result<Vec<OperationLog>, DomainError> {
        unimplemented!()
    }
    async fn get_type_distribution(
        &self,
        _bank_id: Option<i64>,
    ) -> Result<Vec<TypeDistribution>, DomainError> {
        unimplemented!()
    }
    async fn get_activity_heatmap(
        &self,
        _days: u32,
    ) -> Result<Vec<DailyActivityPoint>, DomainError> {
        unimplemented!()
    }
}

#[async_trait]
impl DraftPort for StubPort {
    async fn save(&self, _data: Value) -> Result<(), DomainError> {
        unimplemented!()
    }
    async fn load(&self) -> Result<Option<Value>, DomainError> {
        unimplemented!()
    }
    async fn clear(&self) -> Result<(), DomainError> {
        unimplemented!()
    }
}

#[async_trait]
impl PromptPort for StubPort {
    async fn list_all(&self) -> Result<Vec<Prompt>, DomainError> {
        unimplemented!()
    }
    async fn find_by_id(&self, _id: i64) -> Result<Option<Prompt>, DomainError> {
        unimplemented!()
    }
    async fn create(&self, _name: &str, _content: &str) -> Result<Prompt, DomainError> {
        unimplemented!()
    }
    async fn update(
        &self,
        _id: i64,
        _name: &str,
        _content: &str,
    ) -> Result<Option<Prompt>, DomainError> {
        unimplemented!()
    }
    async fn delete(&self, _id: i64) -> Result<(), DomainError> {
        unimplemented!()
    }
}

#[async_trait]
impl ChatHistoryPort for StubPort {
    async fn save(
        &self,
        _title: &str,
        _messages: Value,
        _prompt_id: Option<i64>,
    ) -> Result<ChatHistory, DomainError> {
        unimplemented!()
    }
    async fn update(&self, _id: i64, _messages: Value) -> Result<Option<ChatHistory>, DomainError> {
        unimplemented!()
    }
    async fn list_all(&self, _limit: Option<u32>) -> Result<Vec<ChatHistory>, DomainError> {
        unimplemented!()
    }
    async fn find_by_id(&self, _id: i64) -> Result<Option<ChatHistory>, DomainError> {
        unimplemented!()
    }
    async fn delete(&self, _id: i64) -> Result<(), DomainError> {
        unimplemented!()
    }
}

#[async_trait]
impl MaintenancePort for StubPort {
    async fn health_status(&self) -> Result<DbHealthStatus, DomainError> {
        unimplemented!()
    }
    async fn change_log_watermark(&self) -> Result<(i64, i64), DomainError> {
        unimplemented!()
    }
    async fn list_changes_since(
        &self,
        _since_seq: i64,
        _limit: u32,
    ) -> Result<Vec<ChangeEvent>, DomainError> {
        unimplemented!()
    }
    async fn create_snapshot(&self, _target_path: &str) -> Result<(), DomainError> {
        unimplemented!()
    }
}

#[async_trait]
impl KnowledgePort for StubPort {
    async fn list_knowledge_points(
        &self,
        _bank_id: i64,
    ) -> Result<Vec<KnowledgePoint>, DomainError> {
        unimplemented!()
    }
    async fn create_knowledge_point(
        &self,
        _bank_id: i64,
        _name: &str,
        _parent_id: Option<i64>,
    ) -> Result<KnowledgePoint, DomainError> {
        unimplemented!()
    }
    async fn delete_knowledge_point(&self, _id: i64) -> Result<(), DomainError> {
        unimplemented!()
    }
    async fn link_question_knowledge_points(
        &self,
        _question_id: i64,
        _kp_ids: &[i64],
    ) -> Result<(), DomainError> {
        unimplemented!()
    }
    async fn get_knowledge_mastery(
        &self,
        _bank_id: Option<i64>,
    ) -> Result<Vec<KnowledgeMastery>, DomainError> {
        unimplemented!()
    }
    async fn rename_knowledge_point(
        &self,
        _id: i64,
        _name: &str,
    ) -> Result<KnowledgePoint, DomainError> {
        unimplemented!()
    }
    async fn merge_knowledge_points(
        &self,
        _source_id: i64,
        _target_id: i64,
    ) -> Result<KnowledgePoint, DomainError> {
        unimplemented!()
    }
    async fn list_bank_question_knowledge_links(
        &self,
        _bank_id: i64,
    ) -> Result<Vec<QuestionKnowledgeLink>, DomainError> {
        unimplemented!()
    }
    async fn get_bank_knowledge_overview(
        &self,
        _bank_id: i64,
    ) -> Result<BankKnowledgeOverview, DomainError> {
        unimplemented!()
    }
    async fn auto_classify_bank_local(
        &self,
        _bank_id: i64,
        _force_rebuild: bool,
    ) -> Result<AutoKnowledgeResult, DomainError> {
        unimplemented!()
    }
    async fn apply_ai_knowledge_taxonomy(
        &self,
        _bank_id: i64,
        _assignments: &[AutoKnowledgeAssignment],
        _replace_auto: bool,
    ) -> Result<AutoKnowledgeResult, DomainError> {
        unimplemented!()
    }
}

#[async_trait]
impl SemanticPort for StubPort {
    async fn find_semantic_duplicates(
        &self,
        _bank_id: i64,
        _threshold: f64,
    ) -> Result<SemanticDedupResult, DomainError> {
        unimplemented!()
    }
    async fn find_similar_questions(
        &self,
        _question_id: i64,
        _limit: u32,
    ) -> Result<Vec<SimilarQuestion>, DomainError> {
        unimplemented!()
    }
    async fn search_questions_semantic(
        &self,
        _bank_id: Option<i64>,
        _query: &str,
        _limit: u32,
    ) -> Result<Vec<SimilarQuestion>, DomainError> {
        unimplemented!()
    }
    async fn search_questions_hybrid(
        &self,
        _bank_id: Option<i64>,
        _query: &str,
        _limit: u32,
    ) -> Result<Vec<SimilarQuestion>, DomainError> {
        unimplemented!()
    }
    fn active_embedder_id(&self) -> String {
        "fake-embedder".into()
    }
}

struct TestHarness {
    app: AppServices,
    settings: Arc<FakeSettingsRepo>,
    secrets: Arc<FakeSecrets>,
    review: Arc<FakeReviewRepo>,
}

fn build_harness() -> TestHarness {
    let stub = Arc::new(StubPort);
    let settings = Arc::new(FakeSettingsRepo::default());
    let secrets = Arc::new(FakeSecrets::default());
    let review = Arc::new(FakeReviewRepo::default());
    let ports = AppPorts {
        banks: Arc::new(FakeBankRepo::default()),
        questions: Arc::new(FakeQuestionRepo::default()),
        practice: stub.clone(),
        wrong_book: stub.clone(),
        stats: stub.clone(),
        settings: settings.clone(),
        draft: stub.clone(),
        prompts: stub.clone(),
        chat_history: stub.clone(),
        maintenance: stub.clone(),
        review: review.clone(),
        knowledge: stub.clone(),
        semantic: stub,
    };
    let app = AppServices::from_ports(ports, secrets.clone()).with_clock(Arc::new(FakeClock {
        millis: 1_700_000_000_000,
    }));
    TestHarness {
        app,
        settings,
        secrets,
        review,
    }
}

// ── Unit Tests (Zero SQLite) ─────────────────────────────────────────────────

#[tokio::test]
async fn bank_creation_validates_name_and_trims_whitespace() {
    let h = build_harness();

    let err = h
        .app
        .create_bank(CreateQuestionBankInput {
            name: "   ".into(),
            description: None,
        })
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidBankName);

    let bank = h
        .app
        .create_bank(CreateQuestionBankInput {
            name: "  计算机网络  ".into(),
            description: Some("  期末复习  ".into()),
        })
        .await
        .unwrap();
    assert_eq!(bank.name, "计算机网络");
    assert_eq!(bank.description.as_deref(), Some("期末复习"));
}

#[tokio::test]
async fn question_create_and_fetch_work_with_in_memory_fake() {
    let h = build_harness();
    let bank = h
        .app
        .create_bank(CreateQuestionBankInput {
            name: "OS".into(),
            description: None,
        })
        .await
        .unwrap();
    let created = h
        .app
        .create_question(
            bank.id,
            CreateQuestionInput {
                r#type: "boolean".into(),
                content: "进程是资源分配的基本单位".into(),
                options: None,
                answer: "正确".into(),
                analysis: Some("线程是调度的基本单位".into()),
            },
        )
        .await
        .unwrap();
    let fetched = h.app.get_question_by_id(created.id).await.unwrap().unwrap();
    assert_eq!(fetched.content, "进程是资源分配的基本单位");
    assert_eq!(fetched.bank_id, bank.id);
}

#[tokio::test]
async fn submit_review_rating_resolves_and_forwards_wrong_book_threshold() {
    let h = build_harness();

    // 默认阈值 3
    h.app
        .submit_review_rating(1, FsrsRating::Good)
        .await
        .unwrap();
    assert_eq!(h.review.last_threshold.load(Ordering::SeqCst), 3);

    // 自定义阈值 5
    h.settings.seed(WRONG_BOOK_THRESHOLD_KEY, "5");
    h.app
        .submit_review_rating(1, FsrsRating::Good)
        .await
        .unwrap();
    assert_eq!(h.review.last_threshold.load(Ordering::SeqCst), 5);

    // 非法阈值 0 回退为默认 3
    h.settings.seed(WRONG_BOOK_THRESHOLD_KEY, "0");
    h.app
        .submit_review_rating(1, FsrsRating::Again)
        .await
        .unwrap();
    assert_eq!(h.review.last_threshold.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn delete_api_profile_keeps_keyring_secret_intact_when_db_batch_fails() {
    let h = build_harness();

    let saved = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: None,
            name: "主力模型".into(),
            provider: "openai".into(),
            api_url: "https://api.openai.com".into(),
            model_id: "gpt-4o-mini".into(),
            api_key: "sk-secret-keep-me-1234".into(),
            copy_key_from_profile_id: None,
            activate: Some(true),
        })
        .await
        .unwrap();

    let slot = format!("ai_api_key_profile_{}", saved.id);
    assert_eq!(
        h.secrets.get_slot(&slot).as_deref(),
        Some("sk-secret-keep-me-1234")
    );
    assert_eq!(
        h.secrets.read_api_key().as_deref(),
        Some("sk-secret-keep-me-1234")
    );

    // 模拟数据库批写事务失败：必须报错且绝不能提前删除密钥库中的 secret
    h.settings.fail_next_batch.store(true, Ordering::SeqCst);
    let err = h.app.delete_api_profile(&saved.id).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::DatabaseError);
    assert_eq!(
        h.secrets.get_slot(&slot).as_deref(),
        Some("sk-secret-keep-me-1234")
    );
    assert_eq!(
        h.secrets.read_api_key().as_deref(),
        Some("sk-secret-keep-me-1234")
    );

    // 恢复正常后删除成功，此时密钥库槽位才被清理
    let remaining = h.app.delete_api_profile(&saved.id).await.unwrap();
    assert!(remaining.is_empty());
    assert!(h.secrets.get_slot(&slot).is_none());
    assert!(h.secrets.read_api_key().is_none());
}

#[tokio::test]
async fn deleting_last_profile_clears_mirrors_and_does_not_revive_on_migration() {
    let h = build_harness();
    let saved = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: None,
            name: "最后配置".into(),
            provider: "openai".into(),
            api_url: "https://last.example.com".into(),
            model_id: "last-model".into(),
            api_key: "sk-last".into(),
            copy_key_from_profile_id: None,
            activate: Some(true),
        })
        .await
        .unwrap();

    assert!(
        h.app
            .delete_api_profile(&saved.id)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(h.settings.get_raw("ai_api_url").is_none());
    assert!(h.settings.get_raw("ai_model_id").is_none());
    assert!(h.settings.get_raw("ai_provider").is_none());
    assert!(h.app.list_api_profiles().await.unwrap().is_empty());
    h.app.migrate_legacy_api_config_if_needed().await.unwrap();
    assert!(h.app.list_api_profiles().await.unwrap().is_empty());
}

#[tokio::test]
async fn profile_slot_cleanup_failure_keeps_committed_delete_successful() {
    let h = build_harness();
    let saved = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: None,
            name: "清理失败配置".into(),
            provider: "openai".into(),
            api_url: "https://cleanup.example.com".into(),
            model_id: "cleanup-model".into(),
            api_key: "sk-cleanup".into(),
            copy_key_from_profile_id: None,
            activate: Some(true),
        })
        .await
        .unwrap();
    let slot = format!("ai_api_key_profile_{}", saved.id);
    h.secrets
        .fail_next_profile_delete
        .store(true, Ordering::SeqCst);

    let remaining = h.app.delete_api_profile(&saved.id).await.unwrap();

    assert!(remaining.is_empty());
    assert!(h.app.list_api_profiles().await.unwrap().is_empty());
    assert_eq!(h.secrets.get_slot(&slot).as_deref(), Some("sk-cleanup"));
    assert!(h.secrets.read_api_key().is_none());
}

#[tokio::test]
async fn new_profile_cannot_copy_a_residual_slot_without_a_current_source_profile() {
    let h = build_harness();
    h.secrets
        .write_named_secret("ai_api_key_profile_residual", "sk-residual")
        .unwrap();

    let saved = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: None,
            name: "新配置".into(),
            provider: "openai".into(),
            api_url: "https://new.example.com".into(),
            model_id: "new-model".into(),
            api_key: String::new(),
            copy_key_from_profile_id: Some("residual".into()),
            activate: Some(true),
        })
        .await
        .unwrap();

    assert!(
        h.secrets
            .get_slot(&format!("ai_api_key_profile_{}", saved.id))
            .is_none()
    );
    assert_eq!(
        h.secrets.get_slot("ai_api_key_profile_residual").as_deref(),
        Some("sk-residual")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn profile_writes_share_one_lock_across_service_instances() {
    let h = build_harness();
    h.secrets.write_delay_ms.store(80, Ordering::SeqCst);
    let shared_lock = Arc::new(tokio::sync::Mutex::new(()));
    let app_a = h.app.clone().with_profile_lock(shared_lock.clone());
    let app_b = h.app.clone().with_profile_lock(shared_lock);

    let (first, second) = tokio::join!(
        app_a.save_api_profile(SaveApiProfileInput {
            id: None,
            name: "模型 A".into(),
            provider: "openai".into(),
            api_url: "https://api.openai.com".into(),
            model_id: "gpt-4o-mini".into(),
            api_key: "sk-a".into(),
            copy_key_from_profile_id: None,
            activate: Some(false),
        }),
        app_b.save_api_profile(SaveApiProfileInput {
            id: None,
            name: "模型 B".into(),
            provider: "openai".into(),
            api_url: "https://api.openai.com".into(),
            model_id: "gpt-4o-mini".into(),
            api_key: "sk-b".into(),
            copy_key_from_profile_id: None,
            activate: Some(false),
        }),
    );

    assert!(first.is_ok(), "first profile write failed: {first:?}");
    assert!(second.is_ok(), "second profile write failed: {second:?}");
    assert_eq!(h.secrets.max_active_writes(), 1);
}

#[tokio::test]
async fn saving_active_profile_rolls_back_settings_when_main_key_write_fails() {
    let h = build_harness();
    let saved = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: None,
            name: "旧配置".into(),
            provider: "openai".into(),
            api_url: "https://old.example.com".into(),
            model_id: "old-model".into(),
            api_key: "sk-old".into(),
            copy_key_from_profile_id: None,
            activate: Some(true),
        })
        .await
        .unwrap();

    h.secrets.fail_next_main_write.store(true, Ordering::SeqCst);
    let err = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: Some(saved.id.clone()),
            name: "新配置".into(),
            provider: "anthropic".into(),
            api_url: "https://new.example.com".into(),
            model_id: "new-model".into(),
            api_key: "sk-new".into(),
            copy_key_from_profile_id: None,
            activate: Some(true),
        })
        .await
        .unwrap_err();

    assert_eq!(err.code, ErrorCode::SecretStoreUnavailable);
    assert_eq!(
        h.settings.get_raw("ai_model_id").as_deref(),
        Some("old-model")
    );
    assert_eq!(h.settings.get_raw("ai_provider").as_deref(), Some("openai"));
    assert_eq!(h.secrets.read_api_key().as_deref(), Some("sk-old"));
    assert_eq!(
        h.secrets
            .get_slot(&format!("ai_api_key_profile_{}", saved.id))
            .as_deref(),
        Some("sk-old")
    );
}

#[tokio::test]
async fn profile_write_reports_when_secret_compensation_also_fails() {
    let h = build_harness();
    let saved = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: None,
            name: "旧配置".into(),
            provider: "openai".into(),
            api_url: "https://old.example.com".into(),
            model_id: "old-model".into(),
            api_key: "sk-old".into(),
            copy_key_from_profile_id: None,
            activate: Some(true),
        })
        .await
        .unwrap();

    h.secrets.fail_all_main_writes.store(true, Ordering::SeqCst);
    let saved_id = saved.id.clone();
    let err = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: Some(saved_id.clone()),
            name: "新配置".into(),
            provider: "anthropic".into(),
            api_url: "https://new.example.com".into(),
            model_id: "new-model".into(),
            api_key: "sk-new".into(),
            copy_key_from_profile_id: None,
            activate: Some(true),
        })
        .await
        .unwrap_err();

    assert!(err.message.contains("回滚失败"));
    assert_eq!(
        h.secrets
            .get_slot(&format!("ai_api_key_profile_{saved_id}"))
            .as_deref(),
        Some("sk-old")
    );
}

#[tokio::test]
async fn first_profile_db_failure_restores_empty_main_and_named_slots() {
    let h = build_harness();
    h.settings.fail_next_batch.store(true, Ordering::SeqCst);

    let err = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: None,
            name: "数据库失败".into(),
            provider: "openai".into(),
            api_url: "https://example.com".into(),
            model_id: "model".into(),
            api_key: "sk-secret".into(),
            copy_key_from_profile_id: None,
            activate: Some(true),
        })
        .await
        .unwrap_err();

    assert_eq!(err.code, ErrorCode::DatabaseError);
    assert!(h.secrets.read_api_key().is_none());
    assert!(h.secrets.data.lock().unwrap().is_empty());
}

#[tokio::test]
async fn corrupted_profile_storage_rejects_writes_without_overwriting_it() {
    let h = build_harness();
    h.settings.seed("ai_api_profiles", "{not-valid-json");

    let err = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: None,
            name: "不应写入".into(),
            provider: "openai".into(),
            api_url: "https://example.com".into(),
            model_id: "model".into(),
            api_key: "sk-secret".into(),
            copy_key_from_profile_id: None,
            activate: Some(true),
        })
        .await
        .unwrap_err();

    assert_eq!(err.code, ErrorCode::DatabaseCorrupted);
    assert_eq!(
        h.settings.get_raw("ai_api_profiles").as_deref(),
        Some("{not-valid-json")
    );
    assert!(h.secrets.read_api_key().is_none());
}

#[tokio::test]
async fn keyring_read_failure_is_not_treated_as_an_empty_slot() {
    let h = build_harness();
    h.secrets.fail_strict_reads.store(true, Ordering::SeqCst);

    let err = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: None,
            name: "不应清除密钥".into(),
            provider: "openai".into(),
            api_url: "https://example.com".into(),
            model_id: "model".into(),
            api_key: "sk-secret".into(),
            copy_key_from_profile_id: None,
            activate: Some(true),
        })
        .await
        .unwrap_err();

    assert_eq!(err.code, ErrorCode::SecretStoreUnavailable);
    assert!(h.settings.get_raw("ai_api_profiles").is_none());
}

#[tokio::test]
async fn named_secret_write_verification_failure_restores_the_written_slot() {
    let h = build_harness();
    h.secrets
        .fail_next_named_write_after_insert
        .store(true, Ordering::SeqCst);

    let err = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: None,
            name: "写入校验失败".into(),
            provider: "openai".into(),
            api_url: "https://example.com".into(),
            model_id: "model".into(),
            api_key: "sk-secret".into(),
            copy_key_from_profile_id: None,
            activate: Some(true),
        })
        .await
        .unwrap_err();

    assert_eq!(err.code, ErrorCode::SecretStoreUnavailable);
    assert!(h.secrets.data.lock().unwrap().is_empty());
}

#[tokio::test]
async fn post_commit_log_failure_does_not_report_profile_write_as_failed() {
    let h = build_harness();
    let saved = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: None,
            name: "旧配置".into(),
            provider: "openai".into(),
            api_url: "https://old.example.com".into(),
            model_id: "old-model".into(),
            api_key: "sk-old".into(),
            copy_key_from_profile_id: None,
            activate: Some(true),
        })
        .await
        .unwrap();

    h.settings.fail_operation_log.store(true, Ordering::SeqCst);
    let updated = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: Some(saved.id),
            name: "新配置".into(),
            provider: "anthropic".into(),
            api_url: "https://new.example.com".into(),
            model_id: "new-model".into(),
            api_key: "sk-new".into(),
            copy_key_from_profile_id: None,
            activate: Some(true),
        })
        .await
        .unwrap();

    assert_eq!(updated.model_id, "new-model");
    assert_eq!(
        h.settings.get_raw("ai_model_id").as_deref(),
        Some("new-model")
    );
}

#[tokio::test]
async fn keyring_read_failure_after_commit_window_does_not_report_duplicate_write() {
    let h = build_harness();
    let saved = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: None,
            name: "旧配置".into(),
            provider: "openai".into(),
            api_url: "https://old.example.com".into(),
            model_id: "old-model".into(),
            api_key: "sk-old".into(),
            copy_key_from_profile_id: None,
            activate: Some(true),
        })
        .await
        .unwrap();

    h.secrets.reset_strict_reads();
    h.secrets.fail_after_strict_reads.store(7, Ordering::SeqCst);
    let updated = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: Some(saved.id),
            name: "新配置".into(),
            provider: "anthropic".into(),
            api_url: "https://new.example.com".into(),
            model_id: "new-model".into(),
            api_key: "sk-new".into(),
            copy_key_from_profile_id: None,
            activate: Some(true),
        })
        .await
        .unwrap();

    assert_eq!(updated.model_id, "new-model");
    assert_eq!(
        h.settings.get_raw("ai_model_id").as_deref(),
        Some("new-model")
    );
}

#[tokio::test]
async fn activating_profile_updates_keyring_before_db_and_preserves_state_on_failure() {
    let h = build_harness();
    let active = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: None,
            name: "当前配置".into(),
            provider: "openai".into(),
            api_url: "https://old.example.com".into(),
            model_id: "old-model".into(),
            api_key: "sk-old".into(),
            copy_key_from_profile_id: None,
            activate: Some(true),
        })
        .await
        .unwrap();
    let standby = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: None,
            name: "备用配置".into(),
            provider: "anthropic".into(),
            api_url: "https://new.example.com".into(),
            model_id: "new-model".into(),
            api_key: "sk-new".into(),
            copy_key_from_profile_id: None,
            activate: Some(false),
        })
        .await
        .unwrap();

    h.secrets.fail_next_main_write.store(true, Ordering::SeqCst);
    let err = h.app.activate_api_profile(&standby.id).await.unwrap_err();

    assert_eq!(err.code, ErrorCode::SecretStoreUnavailable);
    assert_eq!(
        h.settings.get_raw("ai_active_profile_id").as_deref(),
        Some(active.id.as_str())
    );
    assert_eq!(h.secrets.read_api_key().as_deref(), Some("sk-old"));
}

#[tokio::test]
async fn deleting_active_profile_keeps_db_and_slot_when_main_key_cleanup_fails() {
    let h = build_harness();
    let active = h
        .app
        .save_api_profile(SaveApiProfileInput {
            id: None,
            name: "当前配置".into(),
            provider: "openai".into(),
            api_url: "https://old.example.com".into(),
            model_id: "old-model".into(),
            api_key: "sk-old".into(),
            copy_key_from_profile_id: None,
            activate: Some(true),
        })
        .await
        .unwrap();

    h.secrets
        .fail_next_main_delete
        .store(true, Ordering::SeqCst);
    let err = h.app.delete_api_profile(&active.id).await.unwrap_err();

    assert_eq!(err.code, ErrorCode::SecretStoreUnavailable);
    assert!(h.settings.get_raw("ai_api_profiles").is_some());
    assert_eq!(
        h.secrets
            .get_slot(&format!("ai_api_key_profile_{}", active.id))
            .as_deref(),
        Some("sk-old")
    );
    assert_eq!(h.secrets.read_api_key().as_deref(), Some("sk-old"));
}

#[tokio::test]
async fn get_public_api_config_and_list_profiles_never_mutate_storage() {
    let h = build_harness();
    // 预设历史明文 SQLite 配置（无多方案记录、无 keyring 密钥）
    h.settings.seed("ai_api_key", "sk-legacy-plaintext-9999");
    h.settings.seed("ai_api_url", "https://api.deepseek.com");
    h.settings.seed("ai_model_id", "deepseek-chat");
    h.settings.seed("ai_provider", "deepseek");

    let pub_cfg = h.app.get_public_api_config().await.unwrap();
    assert!(pub_cfg.has_api_key);
    assert_eq!(pub_cfg.api_key, "");
    assert_eq!(pub_cfg.provider, "deepseek");
    assert_eq!(h.settings.write_calls.load(Ordering::SeqCst), 0);
    assert_eq!(h.secrets.write_calls.load(Ordering::SeqCst), 0);
    assert_eq!(h.secrets.delete_calls.load(Ordering::SeqCst), 0);

    let profiles = h.app.list_api_profiles().await.unwrap();
    assert_eq!(profiles.len(), 1);
    assert!(profiles[0].has_api_key);
    assert!(profiles[0].is_active);
    assert_eq!(h.settings.write_calls.load(Ordering::SeqCst), 0);
    assert_eq!(h.secrets.write_calls.load(Ordering::SeqCst), 0);
    assert_eq!(h.secrets.delete_calls.load(Ordering::SeqCst), 0);

    // 显式调用迁移后，明文键才被迁入密钥库并从 SQLite 删除
    h.app.migrate_legacy_api_config_if_needed().await.unwrap();
    assert_eq!(
        h.secrets.read_api_key().as_deref(),
        Some("sk-legacy-plaintext-9999")
    );
    assert!(h.settings.get_raw("ai_api_key").is_none());
    assert!(h.settings.get_raw("ai_api_profiles").is_some());

    // 验证 set_api_config 写路径在单一批写中提交
    h.app
        .set_api_config(ApiConfig {
            api_key: "sk-updated-key-5678".into(),
            api_url: "https://api.openai.com".into(),
            model_id: "gpt-4o".into(),
            provider: "openai".into(),
        })
        .await
        .unwrap();
    assert_eq!(
        h.secrets.read_api_key().as_deref(),
        Some("sk-updated-key-5678")
    );
    assert_eq!(h.settings.get_raw("ai_model_id").as_deref(), Some("gpt-4o"));
}

#[tokio::test]
async fn empty_database_does_not_adopt_an_unrelated_global_key() {
    let h = build_harness();
    h.secrets.write_api_key("sk-global-only").unwrap();

    h.app.migrate_legacy_api_config_if_needed().await.unwrap();

    assert!(h.settings.get_raw("ai_api_profiles").is_none());
    assert!(
        h.secrets
            .get_slot("ai_api_key_profile_profile-default")
            .is_none()
    );
    assert_eq!(h.secrets.read_api_key().as_deref(), Some("sk-global-only"));
    let cfg = h.app.get_api_config_internal().await.unwrap();
    assert!(cfg.api_key.is_empty());
    assert!(h.app.list_api_profiles().await.unwrap().is_empty());
}

#[tokio::test]
async fn legacy_profile_migration_preserves_an_existing_named_secret() {
    let h = build_harness();
    h.settings.seed("ai_api_url", "https://legacy.example.com");
    h.settings.seed("ai_model_id", "legacy-model");
    h.settings.seed("ai_provider", "custom");
    h.secrets.write_api_key("sk-global").unwrap();
    h.secrets
        .write_named_secret("ai_api_key_profile_profile-default", "sk-existing-slot")
        .unwrap();

    h.app.migrate_legacy_api_config_if_needed().await.unwrap();

    assert!(h.settings.get_raw("ai_api_profiles").is_some());
    assert_eq!(
        h.secrets
            .get_slot("ai_api_key_profile_profile-default")
            .as_deref(),
        Some("sk-existing-slot")
    );
}

#[tokio::test]
async fn profile_only_storage_reads_the_active_profile_without_mirror_settings() {
    let h = build_harness();
    h.settings.seed(
        "ai_api_profiles",
        r#"[{"id":"profile-only","name":"Profile only","provider":"openai","apiUrl":"https://profile.example.com","modelId":"profile-model","updatedAt":"1"}]"#,
    );
    h.settings.seed("ai_active_profile_id", "profile-only");
    h.secrets
        .write_named_secret("ai_api_key_profile_profile-only", "sk-profile-only")
        .unwrap();

    let cfg = h.app.get_api_config_internal().await.unwrap();

    assert_eq!(cfg.api_key, "sk-profile-only");
    assert_eq!(cfg.api_url, "https://profile.example.com");
    assert_eq!(cfg.model_id, "profile-model");
    assert_eq!(cfg.provider, "openai");
}

#[tokio::test]
async fn optimize_fsrs_parameters_does_not_overwrite_when_samples_insufficient() {
    let h = build_harness();
    let custom_params = FsrsParameters {
        weights: vec![1.0; 19],
        desired_retention: 0.92,
        maximum_interval: 180,
    };
    let seeded_json = serde_json::to_string(&custom_params).unwrap();
    h.settings.seed("fsrs_parameters", &seeded_json);

    // 样本数不足 4 -> 不覆盖
    *h.review.samples.lock().unwrap() = vec![FsrsOptimizationSample {
        question_id: Some(1),
        elapsed_days: 0.0,
        rating: FsrsRating::Good,
    }];
    let res = h.app.optimize_fsrs_parameters().await.unwrap();
    assert_eq!(res.sample_count, 1);
    assert_eq!(h.settings.write_calls.load(Ordering::SeqCst), 0);

    // 样本数 >= 4 但每题仅 1 条（scored_sample_count == 0）-> 也不覆盖
    *h.review.samples.lock().unwrap() = (1..=5)
        .map(|qid| FsrsOptimizationSample {
            question_id: Some(qid),
            elapsed_days: 0.0,
            rating: FsrsRating::Good,
        })
        .collect();
    let res2 = h.app.optimize_fsrs_parameters().await.unwrap();
    assert_eq!(res2.sample_count, 0);
    assert_eq!(h.settings.write_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        h.settings.get_raw("fsrs_parameters").as_deref(),
        Some(seeded_json.as_str())
    );
}
