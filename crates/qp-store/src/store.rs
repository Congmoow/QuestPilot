use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock as StdRwLock};

use async_trait::async_trait;
use qp_app::{
    BankPort, ChatHistoryPort, DraftPort, KnowledgePort, MaintenancePort, PracticePort, PromptPort,
    QuestionPort, ReviewPort, SemanticPort, SettingsPort, StatsPort, WrongBookPort,
};
use qp_domain::{
    AutoKnowledgeAssignment, AutoKnowledgeResult, BankKnowledgeOverview, ChangeEvent, ChatHistory,
    CreateQuestionInput, DailyActivityPoint, DashboardStats, DbChangedBatch, DbHealthStatus,
    DedupResult, DomainError, DueReviewItem, ErrorCode, FsrsForecastDay, FsrsOptimizationSample,
    FsrsParameters, FsrsRating, FsrsReviewOutcome, ImportError, ImportResult, KnowledgeMastery,
    KnowledgePoint, OperationLog, PracticeFinishInput, PracticeRecord, PracticeRecordInput,
    PracticeStats, Prompt, Question, QuestionBank, QuestionKind, QuestionKnowledgeLink,
    QuestionRevision, ReviewCardState, ReviewState, SemanticDedupResult, SimilarQuestion,
    TypeDistribution, WRONG_BOOK_THRESHOLD_KEY, WrongBookCount, WrongBookItem,
    WrongBookPracticeResult, add_days_to_sqlite_utc, apply_practice_outcome, compute_content_hash,
    compute_text_hash, elapsed_days_between_utc, fsrs_retrievability, group_duplicates,
    schedule_fsrs_review, update_bkt_mastery,
};
use qp_embed::{
    EmbeddingItem, EmbeddingProvider, LocalNgramEmbedder, cosine_similarity, decode_vector_blob,
    encode_vector_blob, find_semantic_duplicates as cluster_semantic_duplicates, rank_similar_ids,
};
use serde_json::{Value, json};
use sqlx::{Row, SqlitePool};
use tokio::sync::broadcast;

use crate::legacy_electron::migrate_legacy_database;
use crate::upgrade::{open_and_initialize_pool, open_in_memory_pool, vacuum_snapshot};

const CHANGE_BROADCAST_CAPACITY: usize = 256;

/// 线程安全、支持异步连接池的 SQLite 仓储实现。
///
/// 在应用启动时打开一次并通过 `Arc<SqliteStore>` 注入全局状态，不再每次请求重开连接。
#[derive(Clone)]
pub struct SqliteStore {
    pub(crate) pool: SqlitePool,
    health: DbHealthStatus,
    change_tx: broadcast::Sender<DbChangedBatch>,
    embedder: Arc<StdRwLock<Arc<dyn EmbeddingProvider>>>,
}

impl SqliteStore {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self, DomainError> {
        let (pool, health) = open_and_initialize_pool(path.as_ref()).await?;
        let (change_tx, _) = broadcast::channel(CHANGE_BROADCAST_CAPACITY);
        Ok(Self {
            pool,
            health,
            change_tx,
            embedder: Arc::new(StdRwLock::new(Arc::new(LocalNgramEmbedder::default()))),
        })
    }

    pub async fn open_with_legacy_candidates(
        target_path: impl AsRef<Path>,
        legacy_candidates: &[PathBuf],
    ) -> Result<Self, DomainError> {
        let target_path = target_path.as_ref();
        migrate_legacy_database(target_path, legacy_candidates).await?;
        Self::open(target_path).await
    }

    pub async fn open_in_memory() -> Result<Self, DomainError> {
        let (pool, health) = open_in_memory_pool().await?;
        let (change_tx, _) = broadcast::channel(CHANGE_BROADCAST_CAPACITY);
        Ok(Self {
            pool,
            health,
            change_tx,
            embedder: Arc::new(StdRwLock::new(Arc::new(LocalNgramEmbedder::default()))),
        })
    }

    /// 构造时替换语义向量提供者（便于单测与初始化注入）。
    pub fn with_embedder(self, embedder: Arc<dyn EmbeddingProvider>) -> Self {
        self.set_embedder(embedder);
        self
    }

    /// 运行时热切换语义向量提供者（模型或维度变化时将在下次检索/查重自动批量迁移缓存，并释放旧模型内存）。
    pub fn set_embedder(&self, embedder: Arc<dyn EmbeddingProvider>) {
        if let Ok(mut guard) = self.embedder.write() {
            *guard = embedder;
        }
    }

    /// 获取当前活跃的语义向量提供者句柄。
    pub fn current_embedder(&self) -> Arc<dyn EmbeddingProvider> {
        self.embedder
            .read()
            .map(|guard| guard.clone())
            .unwrap_or_else(|_| Arc::new(LocalNgramEmbedder::default()))
    }

    pub fn embedding_model_id(&self) -> String {
        self.current_embedder().model_id().to_string()
    }

    /// 绑定外部共享的变更广播发送器（便于热重载数据库时保持已有订阅不断流）。
    pub fn with_change_sender(mut self, change_tx: broadcast::Sender<DbChangedBatch>) -> Self {
        self.change_tx = change_tx;
        self
    }

    /// 订阅提交后的实时 SQLite 变更批次流。
    pub fn subscribe_changes(&self) -> broadcast::Receiver<DbChangedBatch> {
        self.change_tx.subscribe()
    }

    pub fn change_sender(&self) -> broadcast::Sender<DbChangedBatch> {
        self.change_tx.clone()
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    pub fn health(&self) -> &DbHealthStatus {
        &self.health
    }

    pub async fn close(&self) {
        self.pool.close().await;
    }

    /// 按保留上限裁剪 `change_log` 并推进 `min_seq` 水位（供维护任务与回归测试调用）。
    pub async fn prune_change_log(&self, max_rows: i64) -> Result<i64, DomainError> {
        crate::upgrade::prune_change_log_with_cap(&self.pool, max_rows).await
    }

    pub(crate) fn publish_changes(&self, events: Vec<ChangeEvent>) {
        if let Some(latest_seq) = events.last().map(|event| event.seq) {
            let _ = self.change_tx.send(DbChangedBatch {
                latest_seq,
                events,
                full_refresh: None,
            });
        }
    }
}

// ── 辅助映射与内部记录 ────────────────────────────────────────────────────────

pub(crate) async fn record_change_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    table_name: &str,
    pk: i64,
    op: &str,
) -> Result<ChangeEvent, DomainError> {
    let row = sqlx::query(
        "INSERT INTO change_log (table_name, pk, op, created_at)
         VALUES (?1, ?2, ?3, datetime('now'))
         RETURNING seq, table_name, pk, op, created_at",
    )
    .bind(table_name)
    .bind(pk)
    .bind(op)
    .fetch_one(&mut **tx)
    .await
    .map_err(|e| DomainError::Database(format!("写入变更日志失败: {e}")))?;

    Ok(ChangeEvent {
        seq: row.get("seq"),
        table_name: row.get("table_name"),
        pk: row.get("pk"),
        op: row.get("op"),
        created_at: row.get("created_at"),
    })
}

async fn add_operation_log_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    action: &str,
    detail: &str,
) -> Result<(), DomainError> {
    sqlx::query(
        "INSERT INTO operation_logs (action, detail, created_at)
         VALUES (?1, ?2, datetime('now'))",
    )
    .bind(action)
    .bind(detail)
    .execute(&mut **tx)
    .await
    .map_err(|e| DomainError::Database(format!("写入操作日志失败: {e}")))?;
    Ok(())
}

/// 在同一事务内写入单题作答事件、更新 FSRS `review_states` 与 BKT 知识点掌握度。
async fn apply_practice_attempt_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    session_id: Option<i64>,
    question_id: i64,
    bank_id: i64,
    is_correct: bool,
    safe_threshold: i64,
    now: &str,
) -> Result<Vec<ChangeEvent>, DomainError> {
    let grade = if is_correct { "correct" } else { "incorrect" };
    sqlx::query(
        "INSERT INTO attempts (session_id, question_id, bank_id, answer, grade, duration_ms, answered_at)
         VALUES (?1, ?2, ?3, '{}', ?4, 0, ?5)",
    )
    .bind(session_id)
    .bind(question_id)
    .bind(bank_id)
    .bind(grade)
    .bind(now)
    .execute(&mut **tx)
    .await
    .map_err(|e| DomainError::Database(format!("写入作答事件失败: {e}")))?;

    let prev_row = sqlx::query(
        "SELECT stability, difficulty, lapses, reps, consecutive_correct, state,
                in_wrong_book, added_to_wrong_book_at, last_wrong_at, due_at, last_review_at
         FROM review_states WHERE question_id = ?1",
    )
    .bind(question_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| DomainError::Database(e.to_string()))?;

    let prev_in_wrong_book = prev_row
        .as_ref()
        .is_some_and(|r| r.get::<i64, _>("in_wrong_book") == 1);
    let prev_added_at = prev_row
        .as_ref()
        .map(|r| r.get::<String, _>("added_to_wrong_book_at"))
        .unwrap_or_else(|| now.to_string());
    let prev_last_wrong = prev_row
        .as_ref()
        .map(|r| r.get::<String, _>("last_wrong_at"))
        .unwrap_or_else(|| now.to_string());

    let prev_state = prev_row.map(|r| ReviewState {
        question_id,
        stability: r.get("stability"),
        difficulty: r.get("difficulty"),
        lapses: r.get("lapses"),
        reps: r.get("reps"),
        consecutive_correct: r.get("consecutive_correct"),
        state: parse_card_state(&r.get::<String, _>("state")),
        due_at: r.get("due_at"),
        last_review_at: r.get("last_review_at"),
    });

    let next = apply_practice_outcome(prev_state, question_id, is_correct, now);
    let next_in_wrong_book =
        i64::from(!is_correct || (prev_in_wrong_book && next.consecutive_correct < safe_threshold));
    let next_added_at = if !is_correct && !prev_in_wrong_book {
        now.to_string()
    } else {
        prev_added_at
    };
    let next_last_wrong = if !is_correct {
        now.to_string()
    } else {
        prev_last_wrong
    };

    sqlx::query(
        "INSERT INTO review_states
           (question_id, bank_id, stability, difficulty, lapses, reps, consecutive_correct,
            state, in_wrong_book, added_to_wrong_book_at, last_wrong_at, due_at, last_review_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
         ON CONFLICT(question_id) DO UPDATE SET
           bank_id = excluded.bank_id,
           stability = excluded.stability,
           difficulty = excluded.difficulty,
           lapses = excluded.lapses,
           reps = excluded.reps,
           consecutive_correct = excluded.consecutive_correct,
           state = excluded.state,
           in_wrong_book = excluded.in_wrong_book,
           added_to_wrong_book_at = excluded.added_to_wrong_book_at,
           last_wrong_at = excluded.last_wrong_at,
           due_at = excluded.due_at,
           last_review_at = excluded.last_review_at",
    )
    .bind(question_id)
    .bind(bank_id)
    .bind(next.stability)
    .bind(next.difficulty)
    .bind(next.lapses)
    .bind(next.reps)
    .bind(next.consecutive_correct)
    .bind(next.state.as_str())
    .bind(next_in_wrong_book)
    .bind(&next_added_at)
    .bind(&next_last_wrong)
    .bind(&next.due_at)
    .bind(&next.last_review_at)
    .execute(&mut **tx)
    .await
    .map_err(|e| DomainError::Database(format!("更新复习状态失败: {e}")))?;

    let mut changes = vec![record_change_tx(tx, "review_states", question_id, "update").await?];
    let bkt_changes = update_bkt_for_question_tx(tx, question_id, is_correct, now).await?;
    changes.extend(bkt_changes);
    Ok(changes)
}

fn map_question_row(row: &sqlx::sqlite::SqliteRow) -> Result<Question, DomainError> {
    let payload_str: String = row.get("payload");
    let kind: QuestionKind = serde_json::from_str(&payload_str)
        .map_err(|e| DomainError::Database(format!("反序列化题目载荷失败: {e}")))?;
    let (qtype, options, answer) = kind.to_legacy_fields();
    Ok(Question {
        id: row.get("id"),
        bank_id: row.get("bank_id"),
        r#type: qtype,
        content: row.get("stem_md"),
        options,
        answer,
        analysis: row.get("analysis_md"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    })
}

fn map_bank_row(row: &sqlx::sqlite::SqliteRow) -> QuestionBank {
    QuestionBank {
        id: row.get("id"),
        name: row.get("name"),
        description: row.get("description"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
        question_count: row.get("question_count"),
    }
}

fn map_prompt_row(row: &sqlx::sqlite::SqliteRow) -> Prompt {
    Prompt {
        id: row.get("id"),
        name: row.get("name"),
        content: row.get("content"),
        is_default: row.get::<i64, _>("is_default") == 1,
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }
}

fn map_chat_row(row: &sqlx::sqlite::SqliteRow, include_messages: bool) -> ChatHistory {
    let messages = if include_messages {
        let raw: Option<String> = row.get("messages");
        raw.as_deref()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
    } else {
        None
    };
    ChatHistory {
        id: row.get("id"),
        title: row.get("title"),
        messages,
        prompt_id: row.get("prompt_id"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }
}

fn parse_card_state(raw: &str) -> ReviewCardState {
    match raw {
        "learning" => ReviewCardState::Learning,
        "review" => ReviewCardState::Review,
        "relearning" => ReviewCardState::Relearning,
        _ => ReviewCardState::New,
    }
}

async fn bank_exists(pool: &SqlitePool, bank_id: i64) -> Result<bool, DomainError> {
    let exists: i64 = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM banks WHERE id = ?1)")
        .bind(bank_id)
        .fetch_one(pool)
        .await
        .map_err(|e| DomainError::Database(format!("检查题库存在性失败: {e}")))?;
    Ok(exists == 1)
}

async fn touch_bank_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    bank_id: i64,
) -> Result<(), DomainError> {
    sqlx::query("UPDATE banks SET updated_at = datetime('now') WHERE id = ?1")
        .bind(bank_id)
        .execute(&mut **tx)
        .await
        .map_err(|e| DomainError::Database(format!("更新题库时间失败: {e}")))?;
    Ok(())
}

async fn update_bkt_for_question_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    question_id: i64,
    is_correct: bool,
    now: &str,
) -> Result<Vec<ChangeEvent>, DomainError> {
    let kp_rows = sqlx::query(
        "SELECT qkp.kp_id, COALESCE(ms.p_mastered, 0.2) AS p_mastered,
                COALESCE(ms.evidence_count, 0) AS evidence_count
         FROM question_knowledge_points qkp
         LEFT JOIN mastery_states ms ON ms.kp_id = qkp.kp_id
         WHERE qkp.question_id = ?1",
    )
    .bind(question_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(|e| DomainError::Database(format!("读取关联知识点掌握度失败: {e}")))?;

    let mut changes = Vec::with_capacity(kp_rows.len());
    for row in kp_rows {
        let kp_id: i64 = row.get("kp_id");
        let prev_mastered: f64 = row.get("p_mastered");
        let prev_evidence: i64 = row.get("evidence_count");
        let next_mastered = update_bkt_mastery(prev_mastered, is_correct);

        sqlx::query(
            "INSERT INTO mastery_states (kp_id, p_mastered, evidence_count, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(kp_id) DO UPDATE SET
               p_mastered = excluded.p_mastered,
               evidence_count = excluded.evidence_count,
               updated_at = excluded.updated_at",
        )
        .bind(kp_id)
        .bind(next_mastered)
        .bind(prev_evidence + 1)
        .bind(now)
        .execute(&mut **tx)
        .await
        .map_err(|e| DomainError::Database(format!("更新知识点掌握度失败: {e}")))?;

        changes.push(record_change_tx(tx, "mastery_states", kp_id, "update").await?);
    }
    Ok(changes)
}

// ── BankPort ─────────────────────────────────────────────────────────────────

#[async_trait]
impl BankPort for SqliteStore {
    async fn create(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<QuestionBank, DomainError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启创建题库事务失败: {e}")))?;

        let res = sqlx::query(
            "INSERT INTO banks (name, description, created_at, updated_at)
             VALUES (?1, ?2, datetime('now'), datetime('now'))",
        )
        .bind(name)
        .bind(description)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("创建题库失败: {e}")))?;

        let id = res.last_insert_rowid();
        add_operation_log_tx(&mut tx, "创建题库", &format!("创建题库: {name}")).await?;
        let change = record_change_tx(&mut tx, "banks", id, "insert").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交创建题库事务失败: {e}")))?;
        self.publish_changes(vec![change]);

        BankPort::find_by_id(self, id)
            .await?
            .ok_or_else(|| DomainError::Database("创建题库后读取失败".to_string()))
    }

    async fn list_all(&self) -> Result<Vec<QuestionBank>, DomainError> {
        let rows = sqlx::query(
            "SELECT b.id, b.name, b.description, b.created_at, b.updated_at,
                    COUNT(q.id) AS question_count
             FROM banks b
             LEFT JOIN questions q ON b.id = q.bank_id AND q.deleted_at IS NULL
             GROUP BY b.id
             ORDER BY b.updated_at DESC, b.id DESC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("查询题库列表失败: {e}")))?;
        Ok(rows.iter().map(map_bank_row).collect())
    }

    async fn find_by_id(&self, id: i64) -> Result<Option<QuestionBank>, DomainError> {
        let row = sqlx::query(
            "SELECT b.id, b.name, b.description, b.created_at, b.updated_at,
                    COUNT(q.id) AS question_count
             FROM banks b
             LEFT JOIN questions q ON b.id = q.bank_id AND q.deleted_at IS NULL
             WHERE b.id = ?1
             GROUP BY b.id",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("读取题库失败: {e}")))?;
        Ok(row.as_ref().map(map_bank_row))
    }

    async fn update(
        &self,
        id: i64,
        name: &str,
        description: Option<&str>,
    ) -> Result<Option<QuestionBank>, DomainError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启更新题库事务失败: {e}")))?;

        let res = sqlx::query(
            "UPDATE banks SET name = ?1, description = ?2, updated_at = datetime('now') WHERE id = ?3",
        )
        .bind(name)
        .bind(description)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("更新题库失败: {e}")))?;

        let mut changes = Vec::new();
        if res.rows_affected() > 0 {
            add_operation_log_tx(&mut tx, "更新题库", &format!("更新题库: {name}")).await?;
            changes.push(record_change_tx(&mut tx, "banks", id, "update").await?);
        }
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交更新题库事务失败: {e}")))?;
        self.publish_changes(changes);

        BankPort::find_by_id(self, id).await
    }

    async fn delete(&self, id: i64) -> Result<(), DomainError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启删除题库事务失败: {e}")))?;

        sqlx::query("DELETE FROM banks WHERE id = ?1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("删除题库失败: {e}")))?;

        add_operation_log_tx(&mut tx, "删除题库", &format!("删除题库 ID: {id}")).await?;
        let change = record_change_tx(&mut tx, "banks", id, "delete").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交删除题库事务失败: {e}")))?;
        self.publish_changes(vec![change]);
        Ok(())
    }
}

// ── QuestionPort ─────────────────────────────────────────────────────────────

#[async_trait]
impl QuestionPort for SqliteStore {
    async fn create(
        &self,
        bank_id: i64,
        data: CreateQuestionInput,
    ) -> Result<Question, DomainError> {
        if !bank_exists(&self.pool, bank_id).await? {
            return Err(DomainError::not_found(
                ErrorCode::BankNotFound,
                "题库不存在",
            ));
        }

        let kind = QuestionKind::from_legacy(
            &data.r#type,
            &data.content,
            data.options.as_ref(),
            &data.answer,
        )?;
        let stem_md = data.content.trim().to_string();
        let analysis_md = data.analysis.and_then(|s| {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        });
        let payload_json = serde_json::to_string(&kind)
            .map_err(|e| DomainError::Database(format!("序列化题目载荷失败: {e}")))?;
        let content_hash = compute_content_hash(&stem_md, &kind);

        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启创建题目事务失败: {e}")))?;

        let res = sqlx::query(
            "INSERT INTO questions
               (bank_id, kind, stem_md, payload, analysis_md, content_hash, version, deleted_at, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, NULL, datetime('now'), datetime('now'))",
        )
        .bind(bank_id)
        .bind(kind.kind_str())
        .bind(&stem_md)
        .bind(&payload_json)
        .bind(&analysis_md)
        .bind(&content_hash)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("创建题目失败: {e}")))?;

        let id = res.last_insert_rowid();
        let snapshot = json!({
            "kind": kind,
            "stemMd": stem_md,
            "analysisMd": analysis_md,
        })
        .to_string();

        sqlx::query(
            "INSERT INTO question_revisions (question_id, version, snapshot, created_at)
             VALUES (?1, 1, ?2, datetime('now'))",
        )
        .bind(id)
        .bind(&snapshot)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("写入题目版本快照失败: {e}")))?;

        touch_bank_tx(&mut tx, bank_id).await?;
        add_operation_log_tx(&mut tx, "添加题目", &format!("题库 ID {bank_id} 新增题目")).await?;
        let change = record_change_tx(&mut tx, "questions", id, "insert").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交创建题目事务失败: {e}")))?;
        self.publish_changes(vec![change]);

        QuestionPort::find_by_id(self, id)
            .await?
            .ok_or_else(|| DomainError::Database("创建题目后读取失败".to_string()))
    }

    async fn create_batch(
        &self,
        bank_id: i64,
        questions: Vec<CreateQuestionInput>,
    ) -> Result<ImportResult, DomainError> {
        if bank_id <= 0 || !bank_exists(&self.pool, bank_id).await? {
            return Err(DomainError::not_found(
                ErrorCode::BankNotFound,
                "题库不存在",
            ));
        }
        if questions.is_empty() {
            return Err(DomainError::validation(
                ErrorCode::ValidationFailed,
                "题目列表不能为空",
            ));
        }

        let mut valid_rows = Vec::new();
        let mut errors = Vec::new();

        for (index, item) in questions.into_iter().enumerate() {
            match QuestionKind::from_legacy(
                &item.r#type,
                &item.content,
                item.options.as_ref(),
                &item.answer,
            ) {
                Ok(kind) => {
                    let stem_md = item.content.trim().to_string();
                    let analysis_md = item.analysis.and_then(|s| {
                        let t = s.trim();
                        if t.is_empty() {
                            None
                        } else {
                            Some(t.to_string())
                        }
                    });
                    let content_hash = compute_content_hash(&stem_md, &kind);
                    valid_rows.push((kind, stem_md, analysis_md, content_hash));
                }
                Err(err) => {
                    errors.push(ImportError {
                        index,
                        message: err.to_string(),
                    });
                }
            }
        }

        let success = valid_rows.len();
        let failed = errors.len();

        if success > 0 {
            let mut tx = self
                .pool
                .begin_with("BEGIN IMMEDIATE")
                .await
                .map_err(|e| DomainError::Database(format!("开启批量导入事务失败: {e}")))?;
            let mut changes = Vec::with_capacity(valid_rows.len());

            for (kind, stem_md, analysis_md, content_hash) in valid_rows {
                let payload_json = serde_json::to_string(&kind)
                    .map_err(|e| DomainError::Database(format!("序列化题目载荷失败: {e}")))?;
                let res = sqlx::query(
                    "INSERT INTO questions
                       (bank_id, kind, stem_md, payload, analysis_md, content_hash, version, deleted_at, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, NULL, datetime('now'), datetime('now'))",
                )
                .bind(bank_id)
                .bind(kind.kind_str())
                .bind(&stem_md)
                .bind(&payload_json)
                .bind(&analysis_md)
                .bind(&content_hash)
                .execute(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(format!("批量写入题目失败: {e}")))?;

                let qid = res.last_insert_rowid();
                let snapshot = json!({
                    "kind": kind,
                    "stemMd": stem_md,
                    "analysisMd": analysis_md,
                })
                .to_string();
                sqlx::query(
                    "INSERT INTO question_revisions (question_id, version, snapshot, created_at)
                     VALUES (?1, 1, ?2, datetime('now'))",
                )
                .bind(qid)
                .bind(&snapshot)
                .execute(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(format!("批量写入版本快照失败: {e}")))?;

                changes.push(record_change_tx(&mut tx, "questions", qid, "insert").await?);
            }

            touch_bank_tx(&mut tx, bank_id).await?;
            add_operation_log_tx(
                &mut tx,
                "批量导入",
                &format!("导入 {success} 道题目（失败 {failed} 道）"),
            )
            .await?;
            tx.commit()
                .await
                .map_err(|e| DomainError::Database(format!("提交批量导入事务失败: {e}")))?;
            self.publish_changes(changes);
        }

        Ok(ImportResult {
            success,
            failed,
            errors,
        })
    }

    async fn get_by_bank_paginated(
        &self,
        bank_id: i64,
        offset: u32,
        limit: u32,
        question_type: Option<&str>,
    ) -> Result<(Vec<Question>, i64), DomainError> {
        self.search_paginated(bank_id, "", offset, limit, question_type)
            .await
    }

    async fn search_paginated(
        &self,
        bank_id: i64,
        keyword: &str,
        offset: u32,
        limit: u32,
        question_type: Option<&str>,
    ) -> Result<(Vec<Question>, i64), DomainError> {
        let safe_limit = i64::from(limit.clamp(1, 1000));
        let safe_offset = i64::from(offset);
        let kw = keyword.trim();
        let qt = question_type.map(str::trim).filter(|s| !s.is_empty());

        let (rows, total) = match (kw.is_empty(), qt) {
            (true, None) => {
                let rows = sqlx::query(
                    "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
                     FROM questions
                     WHERE bank_id = ?1 AND deleted_at IS NULL
                     ORDER BY created_at DESC, id DESC
                     LIMIT ?2 OFFSET ?3",
                )
                .bind(bank_id)
                .bind(safe_limit)
                .bind(safe_offset)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| DomainError::Database(format!("查询题目列表失败: {e}")))?;

                let total: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM questions WHERE bank_id = ?1 AND deleted_at IS NULL",
                )
                .bind(bank_id)
                .fetch_one(&self.pool)
                .await
                .map_err(|e| DomainError::Database(format!("统计题目总数失败: {e}")))?;
                (rows, total)
            }
            (true, Some(kind)) => {
                let rows = sqlx::query(
                    "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
                     FROM questions
                     WHERE bank_id = ?1 AND deleted_at IS NULL AND kind = ?2
                     ORDER BY created_at DESC, id DESC
                     LIMIT ?3 OFFSET ?4",
                )
                .bind(bank_id)
                .bind(kind)
                .bind(safe_limit)
                .bind(safe_offset)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| DomainError::Database(format!("按题型查询题目失败: {e}")))?;

                let total: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM questions WHERE bank_id = ?1 AND deleted_at IS NULL AND kind = ?2",
                )
                .bind(bank_id)
                .bind(kind)
                .fetch_one(&self.pool)
                .await
                .map_err(|e| DomainError::Database(format!("按题型统计题目失败: {e}")))?;
                (rows, total)
            }
            (false, None) => {
                if kw.chars().count() >= 3 {
                    let fts_query = format!("\"{}\"", kw.replace('"', "\"\""));
                    let rows = sqlx::query(
                        "SELECT q.id, q.bank_id, q.kind, q.stem_md, q.payload, q.analysis_md, q.created_at, q.updated_at
                         FROM questions q
                         INNER JOIN questions_fts f ON q.id = f.rowid
                         WHERE q.bank_id = ?1 AND q.deleted_at IS NULL AND questions_fts MATCH ?2
                         ORDER BY bm25(questions_fts), q.created_at DESC, q.id DESC
                         LIMIT ?3 OFFSET ?4",
                    )
                    .bind(bank_id)
                    .bind(&fts_query)
                    .bind(safe_limit)
                    .bind(safe_offset)
                    .fetch_all(&self.pool)
                    .await
                    .map_err(|e| DomainError::Database(format!("FTS5 搜索题目失败: {e}")))?;

                    let total: i64 = sqlx::query_scalar(
                        "SELECT COUNT(*)
                         FROM questions q
                         INNER JOIN questions_fts f ON q.id = f.rowid
                         WHERE q.bank_id = ?1 AND q.deleted_at IS NULL AND questions_fts MATCH ?2",
                    )
                    .bind(bank_id)
                    .bind(&fts_query)
                    .fetch_one(&self.pool)
                    .await
                    .map_err(|e| DomainError::Database(format!("统计 FTS5 搜索结果失败: {e}")))?;
                    (rows, total)
                } else {
                    let like_kw = format!("%{kw}%");
                    let rows = sqlx::query(
                        "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
                         FROM questions
                         WHERE bank_id = ?1 AND deleted_at IS NULL
                           AND (stem_md LIKE ?2 OR COALESCE(analysis_md, '') LIKE ?2)
                         ORDER BY created_at DESC, id DESC
                         LIMIT ?3 OFFSET ?4",
                    )
                    .bind(bank_id)
                    .bind(&like_kw)
                    .bind(safe_limit)
                    .bind(safe_offset)
                    .fetch_all(&self.pool)
                    .await
                    .map_err(|e| DomainError::Database(format!("搜索题目失败: {e}")))?;

                    let total: i64 = sqlx::query_scalar(
                        "SELECT COUNT(*) FROM questions
                         WHERE bank_id = ?1 AND deleted_at IS NULL
                           AND (stem_md LIKE ?2 OR COALESCE(analysis_md, '') LIKE ?2)",
                    )
                    .bind(bank_id)
                    .bind(&like_kw)
                    .fetch_one(&self.pool)
                    .await
                    .map_err(|e| DomainError::Database(format!("统计搜索结果失败: {e}")))?;
                    (rows, total)
                }
            }
            (false, Some(kind)) => {
                if kw.chars().count() >= 3 {
                    let fts_query = format!("\"{}\"", kw.replace('"', "\"\""));
                    let rows = sqlx::query(
                        "SELECT q.id, q.bank_id, q.kind, q.stem_md, q.payload, q.analysis_md, q.created_at, q.updated_at
                         FROM questions q
                         INNER JOIN questions_fts f ON q.id = f.rowid
                         WHERE q.bank_id = ?1 AND q.deleted_at IS NULL AND q.kind = ?2 AND questions_fts MATCH ?3
                         ORDER BY bm25(questions_fts), q.created_at DESC, q.id DESC
                         LIMIT ?4 OFFSET ?5",
                    )
                    .bind(bank_id)
                    .bind(kind)
                    .bind(&fts_query)
                    .bind(safe_limit)
                    .bind(safe_offset)
                    .fetch_all(&self.pool)
                    .await
                    .map_err(|e| DomainError::Database(format!("按题型 FTS5 搜索题目失败: {e}")))?;

                    let total: i64 = sqlx::query_scalar(
                        "SELECT COUNT(*)
                         FROM questions q
                         INNER JOIN questions_fts f ON q.id = f.rowid
                         WHERE q.bank_id = ?1 AND q.deleted_at IS NULL AND q.kind = ?2 AND questions_fts MATCH ?3",
                    )
                    .bind(bank_id)
                    .bind(kind)
                    .bind(&fts_query)
                    .fetch_one(&self.pool)
                    .await
                    .map_err(|e| DomainError::Database(format!("统计 FTS5 搜索结果失败: {e}")))?;
                    (rows, total)
                } else {
                    let like_kw = format!("%{kw}%");
                    let rows = sqlx::query(
                        "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
                         FROM questions
                         WHERE bank_id = ?1 AND deleted_at IS NULL
                           AND (stem_md LIKE ?2 OR COALESCE(analysis_md, '') LIKE ?2) AND kind = ?3
                         ORDER BY created_at DESC, id DESC
                         LIMIT ?4 OFFSET ?5",
                    )
                    .bind(bank_id)
                    .bind(&like_kw)
                    .bind(kind)
                    .bind(safe_limit)
                    .bind(safe_offset)
                    .fetch_all(&self.pool)
                    .await
                    .map_err(|e| DomainError::Database(format!("按题型搜索题目失败: {e}")))?;

                    let total: i64 = sqlx::query_scalar(
                        "SELECT COUNT(*) FROM questions
                         WHERE bank_id = ?1 AND deleted_at IS NULL
                           AND (stem_md LIKE ?2 OR COALESCE(analysis_md, '') LIKE ?2) AND kind = ?3",
                    )
                    .bind(bank_id)
                    .bind(&like_kw)
                    .bind(kind)
                    .fetch_one(&self.pool)
                    .await
                    .map_err(|e| DomainError::Database(format!("统计搜索结果失败: {e}")))?;
                    (rows, total)
                }
            }
        };

        let mut questions = Vec::with_capacity(rows.len());
        for row in &rows {
            questions.push(map_question_row(row)?);
        }
        Ok((questions, total))
    }

    async fn get_random(
        &self,
        bank_id: i64,
        limit: Option<u32>,
        question_type: Option<&str>,
    ) -> Result<Vec<Question>, DomainError> {
        let safe_limit = i64::from(limit.unwrap_or(20).clamp(1, 1000));
        let qt = question_type.map(str::trim).filter(|s| !s.is_empty());

        let rows = if let Some(kind) = qt {
            sqlx::query(
                "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
                 FROM questions
                 WHERE bank_id = ?1 AND deleted_at IS NULL AND kind = ?2
                 ORDER BY RANDOM()
                 LIMIT ?3",
            )
            .bind(bank_id)
            .bind(kind)
            .bind(safe_limit)
            .fetch_all(&self.pool)
            .await
        } else {
            sqlx::query(
                "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
                 FROM questions
                 WHERE bank_id = ?1 AND deleted_at IS NULL
                 ORDER BY RANDOM()
                 LIMIT ?2",
            )
            .bind(bank_id)
            .bind(safe_limit)
            .fetch_all(&self.pool)
            .await
        }
        .map_err(|e| DomainError::Database(format!("随机抽题失败: {e}")))?;

        let mut questions = Vec::with_capacity(rows.len());
        for row in &rows {
            questions.push(map_question_row(row)?);
        }
        Ok(questions)
    }

    async fn find_by_id(&self, id: i64) -> Result<Option<Question>, DomainError> {
        let row = sqlx::query(
            "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
             FROM questions
             WHERE id = ?1 AND deleted_at IS NULL",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("读取题目失败: {e}")))?;
        row.as_ref().map(map_question_row).transpose()
    }

    async fn find_by_ids(&self, ids: &[i64]) -> Result<Vec<Question>, DomainError> {
        let mut unique_ids = Vec::new();
        let mut seen = HashSet::new();
        for &id in ids {
            if id > 0 && seen.insert(id) {
                unique_ids.push(id);
            }
        }
        if unique_ids.is_empty() {
            return Ok(Vec::new());
        }

        let placeholders = vec!["?"; unique_ids.len()].join(", ");
        let sql = format!(
            "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
             FROM questions
             WHERE id IN ({placeholders}) AND deleted_at IS NULL"
        );
        let mut q = sqlx::query(&sql);
        for id in &unique_ids {
            q = q.bind(*id);
        }
        let rows = q
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("批量读取题目失败: {e}")))?;

        let mut by_id = HashMap::with_capacity(rows.len());
        for row in &rows {
            let question = map_question_row(row)?;
            by_id.insert(question.id, question);
        }

        let mut ordered = Vec::with_capacity(by_id.len());
        for id in unique_ids {
            if let Some(question) = by_id.remove(&id) {
                ordered.push(question);
            }
        }
        Ok(ordered)
    }

    async fn list_filtered_paginated(
        &self,
        bank_id: Option<i64>,
        only_without_analysis: bool,
        question_type: Option<&str>,
        offset: u32,
        limit: u32,
    ) -> Result<(Vec<Question>, i64), DomainError> {
        let safe_limit = i64::from(limit.clamp(1, 50));
        let safe_offset = i64::from(offset);
        let clean_bank_id = bank_id.filter(|v| *v > 0);
        let clean_type = question_type
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "all");

        let mut conditions = vec!["deleted_at IS NULL".to_string()];
        if clean_bank_id.is_some() {
            conditions.push("bank_id = ?".to_string());
        }
        if only_without_analysis {
            conditions.push("(analysis_md IS NULL OR TRIM(analysis_md) = '')".to_string());
        }
        if clean_type.is_some() {
            conditions.push("kind = ?".to_string());
        }
        let where_clause = conditions.join(" AND ");

        let count_sql = format!("SELECT COUNT(*) FROM questions WHERE {where_clause}");
        let mut count_q = sqlx::query_scalar::<_, i64>(&count_sql);
        if let Some(bid) = clean_bank_id {
            count_q = count_q.bind(bid);
        }
        if let Some(kind) = clean_type {
            count_q = count_q.bind(kind);
        }
        let total = count_q
            .fetch_one(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("统计筛选题目数量失败: {e}")))?;

        let list_sql = format!(
            "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
             FROM questions
             WHERE {where_clause}
             ORDER BY id ASC
             LIMIT ? OFFSET ?"
        );
        let mut list_q = sqlx::query(&list_sql);
        if let Some(bid) = clean_bank_id {
            list_q = list_q.bind(bid);
        }
        if let Some(kind) = clean_type {
            list_q = list_q.bind(kind);
        }
        let rows = list_q
            .bind(safe_limit)
            .bind(safe_offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("筛选题目列表失败: {e}")))?;

        let mut questions = Vec::with_capacity(rows.len());
        for row in &rows {
            questions.push(map_question_row(row)?);
        }
        Ok((questions, total))
    }

    async fn get_analysis_counts_by_bank(&self) -> Result<Vec<(i64, i64)>, DomainError> {
        let rows = sqlx::query(
            "SELECT bank_id, COUNT(*) AS cnt
             FROM questions
             WHERE deleted_at IS NULL
               AND analysis_md IS NOT NULL
               AND TRIM(analysis_md) <> ''
             GROUP BY bank_id",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("统计各题库解析覆盖率失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| (r.get("bank_id"), r.get("cnt")))
            .collect())
    }

    async fn update(
        &self,
        id: i64,
        data: CreateQuestionInput,
    ) -> Result<Option<Question>, DomainError> {
        let parsed_kind = QuestionKind::from_legacy(
            &data.r#type,
            &data.content,
            data.options.as_ref(),
            &data.answer,
        )?;
        let stem_md = data.content.trim().to_string();
        let analysis_md = data.analysis.and_then(|s| {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        });

        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启更新题目事务失败: {e}")))?;

        let existing = sqlx::query(
            "SELECT bank_id, version, payload FROM questions WHERE id = ?1 AND deleted_at IS NULL",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("读取待更新题目失败: {e}")))?;

        let Some(existing_row) = existing else {
            return Ok(None);
        };
        let bank_id: i64 = existing_row.get("bank_id");
        let next_version: i64 = existing_row.get::<i64, _>("version") + 1;
        let existing_payload: String = existing_row.get("payload");
        let existing_kind = serde_json::from_str::<QuestionKind>(&existing_payload).ok();

        // 通过兼容扁平 DTO 更新时，保留未在旧版表单暴露的 rubric 与填空多可接受答案，防止富信息静默丢失
        let kind = match (parsed_kind, existing_kind) {
            (
                QuestionKind::Short {
                    reference_answer,
                    rubric: None,
                },
                Some(QuestionKind::Short {
                    rubric: Some(prev_rubric),
                    ..
                }),
            ) => QuestionKind::Short {
                reference_answer,
                rubric: Some(prev_rubric),
            },
            (
                QuestionKind::Fill { mut blanks },
                Some(QuestionKind::Fill {
                    blanks: prev_blanks,
                }),
            ) if blanks.len() == prev_blanks.len() => {
                for (new_blank, old_blank) in blanks.iter_mut().zip(prev_blanks) {
                    if let (Some(new_primary), Some(old_primary)) = (
                        new_blank.acceptable_answers.first(),
                        old_blank.acceptable_answers.first(),
                    ) && new_primary.trim().eq_ignore_ascii_case(old_primary.trim())
                        && old_blank.acceptable_answers.len() > 1
                    {
                        for extra in old_blank.acceptable_answers.into_iter().skip(1) {
                            if !new_blank
                                .acceptable_answers
                                .iter()
                                .any(|a| a.eq_ignore_ascii_case(&extra))
                            {
                                new_blank.acceptable_answers.push(extra);
                            }
                        }
                    }
                }
                QuestionKind::Fill { blanks }
            }
            (incoming, _) => incoming,
        };

        let payload_json = serde_json::to_string(&kind)
            .map_err(|e| DomainError::Database(format!("序列化题目载荷失败: {e}")))?;
        let content_hash = compute_content_hash(&stem_md, &kind);

        sqlx::query(
            "UPDATE questions
             SET kind = ?1, stem_md = ?2, payload = ?3, analysis_md = ?4,
                 content_hash = ?5, version = ?6, updated_at = datetime('now')
             WHERE id = ?7",
        )
        .bind(kind.kind_str())
        .bind(&stem_md)
        .bind(&payload_json)
        .bind(&analysis_md)
        .bind(&content_hash)
        .bind(next_version)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("更新题目失败: {e}")))?;

        // 题目内容/选项/答案/解析任一变更都立即失效旧向量缓存
        sqlx::query("DELETE FROM question_embeddings WHERE question_id = ?1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("清理过期题目向量缓存失败: {e}")))?;

        let snapshot = json!({
            "kind": kind,
            "stemMd": stem_md,
            "analysisMd": analysis_md,
        })
        .to_string();
        sqlx::query(
            "INSERT INTO question_revisions (question_id, version, snapshot, created_at)
             VALUES (?1, ?2, ?3, datetime('now'))",
        )
        .bind(id)
        .bind(next_version)
        .bind(&snapshot)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("写入题目版本快照失败: {e}")))?;

        touch_bank_tx(&mut tx, bank_id).await?;
        add_operation_log_tx(
            &mut tx,
            "更新题目",
            &format!("更新题目 ID: {id} (v{next_version})"),
        )
        .await?;
        let change = record_change_tx(&mut tx, "questions", id, "update").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交更新题目事务失败: {e}")))?;
        self.publish_changes(vec![change]);

        QuestionPort::find_by_id(self, id).await
    }

    async fn soft_delete(&self, ids: &[i64]) -> Result<(), DomainError> {
        if ids.is_empty() {
            return Ok(());
        }
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启软删除事务失败: {e}")))?;

        let mut touched_banks = Vec::new();
        let mut changes = Vec::new();
        for &id in ids {
            if let Some(bank_id) = sqlx::query_scalar::<_, i64>(
                "SELECT bank_id FROM questions WHERE id = ?1 AND deleted_at IS NULL",
            )
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?
            {
                if !touched_banks.contains(&bank_id) {
                    touched_banks.push(bank_id);
                }
                sqlx::query(
                    "UPDATE questions SET deleted_at = datetime('now'), updated_at = datetime('now') WHERE id = ?1",
                )
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(format!("软删除题目失败: {e}")))?;
                changes.push(record_change_tx(&mut tx, "questions", id, "delete").await?);
            }
        }

        for bank_id in touched_banks {
            touch_bank_tx(&mut tx, bank_id).await?;
        }
        add_operation_log_tx(
            &mut tx,
            "移入回收站",
            &format!("移入回收站 {} 道题目", ids.len()),
        )
        .await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交软删除事务失败: {e}")))?;
        self.publish_changes(changes);
        Ok(())
    }

    async fn restore(&self, ids: &[i64]) -> Result<u64, DomainError> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启恢复题目事务失败: {e}")))?;

        let mut restored = 0u64;
        let mut changes = Vec::new();
        for &id in ids {
            let res = sqlx::query(
                "UPDATE questions SET deleted_at = NULL, updated_at = datetime('now')
                 WHERE id = ?1 AND deleted_at IS NOT NULL",
            )
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("恢复题目失败: {e}")))?;
            if res.rows_affected() > 0 {
                restored += res.rows_affected();
                changes.push(record_change_tx(&mut tx, "questions", id, "update").await?);
            }
        }
        if restored > 0 {
            add_operation_log_tx(
                &mut tx,
                "恢复题目",
                &format!("从回收站恢复 {restored} 道题目"),
            )
            .await?;
        }
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交恢复题目事务失败: {e}")))?;
        self.publish_changes(changes);
        Ok(restored)
    }

    async fn list_trash(&self, bank_id: Option<i64>) -> Result<Vec<Question>, DomainError> {
        let rows = if let Some(bid) = bank_id.filter(|v| *v > 0) {
            sqlx::query(
                "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
                 FROM questions
                 WHERE bank_id = ?1 AND deleted_at IS NOT NULL
                 ORDER BY deleted_at DESC, id DESC",
            )
            .bind(bid)
            .fetch_all(&self.pool)
            .await
        } else {
            sqlx::query(
                "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
                 FROM questions
                 WHERE deleted_at IS NOT NULL
                 ORDER BY deleted_at DESC, id DESC",
            )
            .fetch_all(&self.pool)
            .await
        }
        .map_err(|e| DomainError::Database(format!("查询回收站失败: {e}")))?;

        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            out.push(map_question_row(row)?);
        }
        Ok(out)
    }

    async fn list_revisions(&self, question_id: i64) -> Result<Vec<QuestionRevision>, DomainError> {
        let rows = sqlx::query(
            "SELECT id, question_id, version, snapshot, created_at
             FROM question_revisions
             WHERE question_id = ?1
             ORDER BY version DESC, id DESC",
        )
        .bind(question_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("读取题目历史版本失败: {e}")))?;

        let mut revisions = Vec::with_capacity(rows.len());
        for row in rows {
            let raw: String = row.get("snapshot");
            let snapshot = serde_json::from_str::<Value>(&raw).unwrap_or(Value::Null);
            revisions.push(QuestionRevision {
                id: row.get("id"),
                question_id: row.get("question_id"),
                version: row.get("version"),
                snapshot,
                created_at: row.get("created_at"),
            });
        }
        Ok(revisions)
    }

    async fn find_duplicates(&self, bank_id: i64) -> Result<DedupResult, DomainError> {
        let rows = sqlx::query(
            "SELECT id, content_hash, stem_md
             FROM questions
             WHERE bank_id = ?1 AND deleted_at IS NULL
             ORDER BY created_at ASC, id ASC",
        )
        .bind(bank_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("精确查重查询失败: {e}")))?;

        let items: Vec<(i64, String, String)> = rows
            .into_iter()
            .map(|r| (r.get("id"), r.get("content_hash"), r.get("stem_md")))
            .collect();
        Ok(group_duplicates(items))
    }

    async fn prepare_export(&self, bank_id: i64) -> Result<(String, Vec<Question>), DomainError> {
        let bank_name: Option<String> = sqlx::query_scalar("SELECT name FROM banks WHERE id = ?1")
            .bind(bank_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("读取题库失败: {e}")))?;

        let bank_name = bank_name
            .ok_or_else(|| DomainError::not_found(ErrorCode::BankNotFound, "题库不存在"))?;

        let rows = sqlx::query(
            "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
             FROM questions
             WHERE bank_id = ?1 AND deleted_at IS NULL
             ORDER BY created_at DESC, id DESC
             LIMIT 100000",
        )
        .bind(bank_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("读取导出题目失败: {e}")))?;

        if rows.is_empty() {
            return Err(DomainError::validation(
                ErrorCode::EmptyExport,
                "题库中没有题目可导出",
            ));
        }

        let mut questions = Vec::with_capacity(rows.len());
        for row in &rows {
            questions.push(map_question_row(row)?);
        }
        Ok((bank_name, questions))
    }
}

// ── PracticePort ─────────────────────────────────────────────────────────────

#[async_trait]
impl PracticePort for SqliteStore {
    async fn save_record(&self, record: PracticeRecordInput) -> Result<(), DomainError> {
        if !bank_exists(&self.pool, record.bank_id).await? {
            return Err(DomainError::not_found(
                ErrorCode::BankNotFound,
                "题库不存在",
            ));
        }
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启保存练习记录事务失败: {e}")))?;

        let res = sqlx::query(
            "INSERT INTO practice_sessions
               (bank_id, mode, total, correct, wrong, accuracy, started_at, finished_at)
             VALUES (?1, 'practice', ?2, ?3, ?4, ?5, datetime('now'), datetime('now'))",
        )
        .bind(record.bank_id)
        .bind(record.total)
        .bind(record.correct)
        .bind(record.wrong)
        .bind(record.accuracy)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("保存练习记录失败: {e}")))?;

        add_operation_log_tx(
            &mut tx,
            "完成练习",
            &format!("正确率: {}%", record.accuracy),
        )
        .await?;
        let change = record_change_tx(
            &mut tx,
            "practice_sessions",
            res.last_insert_rowid(),
            "insert",
        )
        .await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交练习记录事务失败: {e}")))?;
        self.publish_changes(vec![change]);
        Ok(())
    }

    async fn finish_session(
        &self,
        input: &PracticeFinishInput,
        threshold: i64,
    ) -> Result<(), DomainError> {
        if input.results.is_empty() {
            return Ok(());
        }
        let safe_threshold = threshold.max(1);
        let safe_mode = match input.mode.trim() {
            "wrong_book" | "review" | "practice" => input.mode.trim(),
            _ => "practice",
        };
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启练习结算事务失败: {e}")))?;
        let now: String = sqlx::query_scalar("SELECT datetime('now')")
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;

        // 以数据库中真实归属的 bank_id 为准，按 question_id 去重并过滤无效或已删除题目，按题库分组以支持全库错题练习
        let mut by_bank: BTreeMap<i64, Vec<(i64, bool)>> = BTreeMap::new();
        let mut seen_question_ids: HashSet<i64> = HashSet::new();
        for item in &input.results {
            if item.question_id <= 0 || !seen_question_ids.insert(item.question_id) {
                continue;
            }
            let actual_bank_id: Option<i64> = sqlx::query_scalar(
                "SELECT bank_id FROM questions WHERE id = ?1 AND deleted_at IS NULL",
            )
            .bind(item.question_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
            let Some(bank_id) = actual_bank_id else {
                continue;
            };
            by_bank
                .entry(bank_id)
                .or_default()
                .push((item.question_id, item.is_correct));
        }

        if by_bank.is_empty() {
            return Ok(());
        }

        let mut changes = Vec::new();
        for (bank_id, items) in by_bank {
            let total = items.len() as i64;
            let correct = items.iter().filter(|(_, ok)| *ok).count() as i64;
            let wrong = total - correct;
            let accuracy = ((correct as f64 / total as f64) * 100.0).round() as i64;

            let session_res = sqlx::query(
                "INSERT INTO practice_sessions
                   (bank_id, mode, total, correct, wrong, accuracy, started_at, finished_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            )
            .bind(bank_id)
            .bind(safe_mode)
            .bind(total)
            .bind(correct)
            .bind(wrong)
            .bind(accuracy)
            .bind(&now)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("保存练习会话失败: {e}")))?;
            let session_id = session_res.last_insert_rowid();
            changes
                .push(record_change_tx(&mut tx, "practice_sessions", session_id, "insert").await?);
            let label = match safe_mode {
                "wrong_book" => "错题重练",
                "review" => "FSRS 复习",
                _ => "完成练习",
            };
            add_operation_log_tx(&mut tx, label, &format!("正确率: {accuracy}%")).await?;

            for (question_id, is_correct) in items {
                let item_changes = apply_practice_attempt_tx(
                    &mut tx,
                    Some(session_id),
                    question_id,
                    bank_id,
                    is_correct,
                    safe_threshold,
                    &now,
                )
                .await?;
                changes.extend(item_changes);
            }
        }

        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交练习结算事务失败: {e}")))?;
        self.publish_changes(changes);
        Ok(())
    }

    async fn get_records(
        &self,
        bank_id: i64,
        limit: Option<u32>,
    ) -> Result<Vec<PracticeRecord>, DomainError> {
        let safe_limit = i64::from(limit.unwrap_or(20).clamp(1, 1000));
        let rows = sqlx::query(
            "SELECT id, bank_id, total, correct, wrong, accuracy, finished_at AS created_at
             FROM practice_sessions
             WHERE bank_id = ?1
             ORDER BY finished_at DESC, id DESC
             LIMIT ?2",
        )
        .bind(bank_id)
        .bind(safe_limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("查询练习记录失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|row| PracticeRecord {
                id: row.get("id"),
                bank_id: row.get("bank_id"),
                total: row.get("total"),
                correct: row.get("correct"),
                wrong: row.get("wrong"),
                accuracy: row.get("accuracy"),
                created_at: row.get("created_at"),
            })
            .collect())
    }

    async fn get_all_stats(&self) -> Result<Vec<PracticeStats>, DomainError> {
        let rows = sqlx::query(
            "SELECT ps.bank_id,
                    b.name AS bank_name,
                    COUNT(*) AS practice_count,
                    CAST(ROUND(AVG(ps.accuracy)) AS INTEGER) AS avg_accuracy,
                    MAX(ps.finished_at) AS last_practice
             FROM practice_sessions ps
             INNER JOIN banks b ON ps.bank_id = b.id
             GROUP BY ps.bank_id
             ORDER BY last_practice DESC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("查询练习统计失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|row| PracticeStats {
                bank_id: row.get("bank_id"),
                bank_name: row.get("bank_name"),
                practice_count: row.get("practice_count"),
                avg_accuracy: row.get("avg_accuracy"),
                last_practice: row.get("last_practice"),
            })
            .collect())
    }
}

// ── WrongBookPort（基于 attempts 事件日志 + review_states 投影） ───────────────

#[async_trait]
impl WrongBookPort for SqliteStore {
    async fn get_counts_by_bank(&self) -> Result<Vec<WrongBookCount>, DomainError> {
        let rows = sqlx::query(
            "SELECT rs.bank_id, COUNT(*) AS count
             FROM review_states rs
             INNER JOIN questions q ON q.id = rs.question_id AND q.deleted_at IS NULL
             WHERE rs.in_wrong_book = 1
             GROUP BY rs.bank_id",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("查询错题统计失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| WrongBookCount {
                bank_id: r.get("bank_id"),
                count: r.get("count"),
            })
            .collect())
    }

    async fn get_items_paginated(
        &self,
        bank_id: Option<i64>,
        offset: u32,
        limit: u32,
    ) -> Result<(Vec<WrongBookItem>, i64), DomainError> {
        let safe_limit = i64::from(limit.clamp(1, 1000));
        let safe_offset = i64::from(offset);

        let (rows, total) = if let Some(bid) = bank_id.filter(|v| *v > 0) {
            let rows = sqlx::query(
                "SELECT rs.question_id, rs.bank_id, rs.lapses AS wrong_count,
                        rs.consecutive_correct AS correct_count,
                        rs.added_to_wrong_book_at AS added_at, rs.last_wrong_at,
                        q.id, q.kind, q.stem_md, q.payload, q.analysis_md, q.created_at, q.updated_at
                 FROM review_states rs
                 INNER JOIN questions q ON q.id = rs.question_id AND q.deleted_at IS NULL
                 WHERE rs.in_wrong_book = 1 AND rs.bank_id = ?1
                 ORDER BY rs.last_wrong_at DESC, rs.question_id DESC
                 LIMIT ?2 OFFSET ?3",
            )
            .bind(bid)
            .bind(safe_limit)
            .bind(safe_offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("查询错题列表失败: {e}")))?;

            let total: i64 = sqlx::query_scalar(
                "SELECT COUNT(*)
                 FROM review_states rs
                 INNER JOIN questions q ON q.id = rs.question_id AND q.deleted_at IS NULL
                 WHERE rs.in_wrong_book = 1 AND rs.bank_id = ?1",
            )
            .bind(bid)
            .fetch_one(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("统计错题数量失败: {e}")))?;
            (rows, total)
        } else {
            let rows = sqlx::query(
                "SELECT rs.question_id, rs.bank_id, rs.lapses AS wrong_count,
                        rs.consecutive_correct AS correct_count,
                        rs.added_to_wrong_book_at AS added_at, rs.last_wrong_at,
                        q.id, q.kind, q.stem_md, q.payload, q.analysis_md, q.created_at, q.updated_at
                 FROM review_states rs
                 INNER JOIN questions q ON q.id = rs.question_id AND q.deleted_at IS NULL
                 WHERE rs.in_wrong_book = 1
                 ORDER BY rs.last_wrong_at DESC, rs.question_id DESC
                 LIMIT ?1 OFFSET ?2",
            )
            .bind(safe_limit)
            .bind(safe_offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("查询错题列表失败: {e}")))?;

            let total: i64 = sqlx::query_scalar(
                "SELECT COUNT(*)
                 FROM review_states rs
                 INNER JOIN questions q ON q.id = rs.question_id AND q.deleted_at IS NULL
                 WHERE rs.in_wrong_book = 1",
            )
            .fetch_one(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("统计错题数量失败: {e}")))?;
            (rows, total)
        };

        let mut items = Vec::with_capacity(rows.len());
        for row in &rows {
            let question = map_question_row(row)?;
            items.push(WrongBookItem {
                question_id: row.get("question_id"),
                bank_id: row.get("bank_id"),
                wrong_count: row.get("wrong_count"),
                correct_count: row.get("correct_count"),
                added_at: row.get("added_at"),
                last_wrong_at: row.get("last_wrong_at"),
                question,
            });
        }
        Ok((items, total))
    }

    async fn get_random_questions(
        &self,
        bank_id: Option<i64>,
        limit: Option<u32>,
    ) -> Result<Vec<Question>, DomainError> {
        let safe_limit = i64::from(limit.unwrap_or(20).clamp(1, 1000));
        let rows = if let Some(bid) = bank_id.filter(|v| *v > 0) {
            sqlx::query(
                "SELECT q.id, q.bank_id, q.kind, q.stem_md, q.payload, q.analysis_md, q.created_at, q.updated_at
                 FROM review_states rs
                 INNER JOIN questions q ON q.id = rs.question_id AND q.deleted_at IS NULL
                 WHERE rs.in_wrong_book = 1 AND rs.bank_id = ?1
                 ORDER BY RANDOM()
                 LIMIT ?2",
            )
            .bind(bid)
            .bind(safe_limit)
            .fetch_all(&self.pool)
            .await
        } else {
            sqlx::query(
                "SELECT q.id, q.bank_id, q.kind, q.stem_md, q.payload, q.analysis_md, q.created_at, q.updated_at
                 FROM review_states rs
                 INNER JOIN questions q ON q.id = rs.question_id AND q.deleted_at IS NULL
                 WHERE rs.in_wrong_book = 1
                 ORDER BY RANDOM()
                 LIMIT ?1",
            )
            .bind(safe_limit)
            .fetch_all(&self.pool)
            .await
        }
        .map_err(|e| DomainError::Database(format!("随机抽取错题失败: {e}")))?;

        let mut questions = Vec::with_capacity(rows.len());
        for row in &rows {
            questions.push(map_question_row(row)?);
        }
        Ok(questions)
    }

    async fn update_from_practice(
        &self,
        results: &[WrongBookPracticeResult],
        threshold: i64,
    ) -> Result<(), DomainError> {
        let safe_threshold = threshold.max(1);
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启错题更新事务失败: {e}")))?;

        let now: String = sqlx::query_scalar("SELECT datetime('now')")
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        let mut changes = Vec::new();

        for result in results {
            if result.question_id <= 0 || result.bank_id <= 0 {
                continue;
            }
            let exists: i64 = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM questions WHERE id = ?1 AND deleted_at IS NULL)",
            )
            .bind(result.question_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
            if exists == 0 {
                continue;
            }

            let item_changes = apply_practice_attempt_tx(
                &mut tx,
                None,
                result.question_id,
                result.bank_id,
                result.is_correct,
                safe_threshold,
                &now,
            )
            .await?;
            changes.extend(item_changes);
        }

        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交错题更新事务失败: {e}")))?;
        self.publish_changes(changes);
        Ok(())
    }

    async fn remove_item(&self, question_id: i64) -> Result<(), DomainError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        sqlx::query("UPDATE review_states SET in_wrong_book = 0 WHERE question_id = ?1")
            .bind(question_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("移出错题失败: {e}")))?;
        let change = record_change_tx(&mut tx, "review_states", question_id, "update").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        self.publish_changes(vec![change]);
        Ok(())
    }

    async fn clear(&self, bank_id: Option<i64>) -> Result<(), DomainError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        let change = if let Some(bid) = bank_id.filter(|v| *v > 0) {
            sqlx::query("UPDATE review_states SET in_wrong_book = 0 WHERE bank_id = ?1")
                .bind(bid)
                .execute(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(format!("清空题库错题本失败: {e}")))?;
            record_change_tx(&mut tx, "review_states", bid, "update").await?
        } else {
            sqlx::query("UPDATE review_states SET in_wrong_book = 0")
                .execute(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(format!("清空全部错题本失败: {e}")))?;
            record_change_tx(&mut tx, "review_states", 0, "update").await?
        };
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        self.publish_changes(vec![change]);
        Ok(())
    }
}

// ── StatsPort ────────────────────────────────────────────────────────────────

#[async_trait]
impl StatsPort for SqliteStore {
    async fn get_dashboard(&self) -> Result<DashboardStats, DomainError> {
        let total_questions: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM questions WHERE deleted_at IS NULL")
                .fetch_one(&self.pool)
                .await
                .map_err(|e| DomainError::Database(format!("统计总题数失败: {e}")))?;
        let today_questions: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM questions WHERE deleted_at IS NULL AND created_at >= datetime('now', '-1 days')",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("统计今日新增失败: {e}")))?;
        let week_questions: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM questions WHERE deleted_at IS NULL AND created_at >= datetime('now', '-7 days')",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("统计本周新增失败: {e}")))?;
        let type_distribution = self.get_type_distribution(None).await?;

        Ok(DashboardStats {
            total_questions,
            today_questions,
            week_questions,
            type_distribution,
        })
    }

    async fn get_operation_logs(
        &self,
        limit: Option<u32>,
    ) -> Result<Vec<OperationLog>, DomainError> {
        let safe_limit = i64::from(limit.unwrap_or(10).clamp(1, 1000));
        let rows = sqlx::query(
            "SELECT id, action, COALESCE(detail, '') AS detail, created_at
             FROM operation_logs
             ORDER BY created_at DESC, id DESC
             LIMIT ?1",
        )
        .bind(safe_limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("查询操作日志失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|row| OperationLog {
                id: row.get("id"),
                action: row.get("action"),
                detail: row.get("detail"),
                created_at: row.get("created_at"),
            })
            .collect())
    }

    async fn get_type_distribution(
        &self,
        bank_id: Option<i64>,
    ) -> Result<Vec<TypeDistribution>, DomainError> {
        let rows = if let Some(bid) = bank_id.filter(|v| *v > 0) {
            sqlx::query(
                "SELECT kind AS qtype, COUNT(*) AS count
                 FROM questions
                 WHERE bank_id = ?1 AND deleted_at IS NULL
                 GROUP BY kind",
            )
            .bind(bid)
            .fetch_all(&self.pool)
            .await
        } else {
            sqlx::query(
                "SELECT kind AS qtype, COUNT(*) AS count
                 FROM questions
                 WHERE deleted_at IS NULL
                 GROUP BY kind",
            )
            .fetch_all(&self.pool)
            .await
        }
        .map_err(|e| DomainError::Database(format!("统计题型分布失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| TypeDistribution {
                r#type: r.get("qtype"),
                count: r.get("count"),
            })
            .collect())
    }

    async fn get_activity_heatmap(
        &self,
        days: u32,
    ) -> Result<Vec<DailyActivityPoint>, DomainError> {
        let safe_days = i64::from(days.clamp(7, 365));
        let modifier = format!("-{safe_days} days");

        let attempt_rows = sqlx::query(
            "SELECT substr(answered_at, 1, 10) AS day,
                    COUNT(*) AS attempt_count,
                    SUM(CASE WHEN grade = 'correct' THEN 1 ELSE 0 END) AS correct_count
             FROM attempts
             WHERE answered_at >= datetime('now', ?1)
             GROUP BY substr(answered_at, 1, 10)
             ORDER BY day ASC",
        )
        .bind(&modifier)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("查询作答活动热力图失败: {e}")))?;

        let mut daily: BTreeMap<String, (i64, i64)> = BTreeMap::new();
        for row in attempt_rows {
            let day: String = row.get("day");
            let attempt_count: i64 = row.get("attempt_count");
            let correct_count: i64 = row.get::<Option<i64>, _>("correct_count").unwrap_or(0);
            daily.insert(day, (attempt_count, correct_count));
        }

        // 兼容 v1.9 迁移来的历史练习会话：若某天无 attempts 明细，则用 practice_sessions 兜底
        let session_rows = sqlx::query(
            "SELECT substr(finished_at, 1, 10) AS day,
                    SUM(total) AS total_count,
                    SUM(correct) AS correct_count
             FROM practice_sessions
             WHERE finished_at >= datetime('now', ?1)
             GROUP BY substr(finished_at, 1, 10)
             ORDER BY day ASC",
        )
        .bind(&modifier)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("查询练习会话热力图失败: {e}")))?;

        for row in session_rows {
            let day: String = row.get("day");
            let total_count: i64 = row.get::<Option<i64>, _>("total_count").unwrap_or(0);
            let correct_count: i64 = row.get::<Option<i64>, _>("correct_count").unwrap_or(0);
            daily
                .entry(day)
                .and_modify(|existing| {
                    // 兼容 v1.9 迁移：若当天 practice_sessions 总题量高于迁移来的 attempts 错题明细，优先保留完整练习统计
                    if total_count > existing.0 {
                        *existing = (total_count, correct_count);
                    }
                })
                .or_insert((total_count, correct_count));
        }

        Ok(daily
            .into_iter()
            .map(
                |(date, (attempt_count, correct_count))| DailyActivityPoint {
                    date,
                    attempt_count,
                    correct_count,
                },
            )
            .collect())
    }
}

// ── SettingsPort / DraftPort / PromptPort / ChatHistoryPort / MaintenancePort ─

#[async_trait]
impl SettingsPort for SqliteStore {
    async fn get_setting(&self, key: &str) -> Result<Option<String>, DomainError> {
        sqlx::query_scalar("SELECT value FROM settings WHERE key = ?1")
            .bind(key)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("读取设置 {key} 失败: {e}")))
    }

    async fn set_setting(&self, key: &str, value: &str) -> Result<(), DomainError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启保存设置事务失败: {e}")))?;
        sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)")
            .bind(key)
            .bind(value)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("保存设置 {key} 失败: {e}")))?;
        let change = record_change_tx(&mut tx, "settings", 0, "update").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交保存设置事务失败: {e}")))?;
        self.publish_changes(vec![change]);
        Ok(())
    }

    async fn delete_setting(&self, key: &str) -> Result<(), DomainError> {
        sqlx::query("DELETE FROM settings WHERE key = ?1")
            .bind(key)
            .execute(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("删除设置 {key} 失败: {e}")))?;
        Ok(())
    }

    async fn add_operation_log(&self, action: &str, detail: &str) -> Result<(), DomainError> {
        sqlx::query(
            "INSERT INTO operation_logs (action, detail, created_at)
             VALUES (?1, ?2, datetime('now'))",
        )
        .bind(action)
        .bind(detail)
        .execute(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("写入操作日志失败: {e}")))?;
        Ok(())
    }
}

#[async_trait]
impl DraftPort for SqliteStore {
    async fn save(&self, data: Value) -> Result<(), DomainError> {
        sqlx::query(
            "INSERT OR REPLACE INTO drafts (id, data, saved_at) VALUES (1, ?1, datetime('now'))",
        )
        .bind(data.to_string())
        .execute(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("保存草稿失败: {e}")))?;
        Ok(())
    }

    async fn load(&self) -> Result<Option<Value>, DomainError> {
        let row = sqlx::query("SELECT data, saved_at FROM drafts WHERE id = 1")
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("读取草稿失败: {e}")))?;

        let Some(row) = row else {
            return Ok(None);
        };
        let raw: String = row.get("data");
        let saved_at: String = row.get("saved_at");
        let mut value = serde_json::from_str::<Value>(&raw)
            .map_err(|e| DomainError::Database(format!("解析草稿失败: {e}")))?;
        if let Some(obj) = value.as_object_mut() {
            obj.insert("savedAt".to_string(), Value::String(saved_at));
        }
        Ok(Some(value))
    }

    async fn clear(&self) -> Result<(), DomainError> {
        sqlx::query("DELETE FROM drafts WHERE id = 1")
            .execute(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("清除草稿失败: {e}")))?;
        Ok(())
    }
}

#[async_trait]
impl PromptPort for SqliteStore {
    async fn list_all(&self) -> Result<Vec<Prompt>, DomainError> {
        let rows = sqlx::query(
            "SELECT id, name, content, is_default, created_at, updated_at
             FROM ai_prompts
             ORDER BY is_default DESC, created_at DESC, id DESC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("查询 Prompt 列表失败: {e}")))?;
        Ok(rows.iter().map(map_prompt_row).collect())
    }

    async fn find_by_id(&self, id: i64) -> Result<Option<Prompt>, DomainError> {
        let row = sqlx::query(
            "SELECT id, name, content, is_default, created_at, updated_at
             FROM ai_prompts WHERE id = ?1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("读取 Prompt 失败: {e}")))?;
        Ok(row.as_ref().map(map_prompt_row))
    }

    async fn create(&self, name: &str, content: &str) -> Result<Prompt, DomainError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        let res = sqlx::query(
            "INSERT INTO ai_prompts (name, content, is_default, created_at, updated_at)
             VALUES (?1, ?2, 0, datetime('now'), datetime('now'))",
        )
        .bind(name)
        .bind(content)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("创建 Prompt 失败: {e}")))?;
        let id = res.last_insert_rowid();
        add_operation_log_tx(&mut tx, "创建 Prompt", &format!("创建 Prompt: {name}")).await?;
        let change = record_change_tx(&mut tx, "ai_prompts", id, "insert").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        self.publish_changes(vec![change]);
        PromptPort::find_by_id(self, id)
            .await?
            .ok_or_else(|| DomainError::Database("Prompt 创建后不存在".to_string()))
    }

    async fn update(
        &self,
        id: i64,
        name: &str,
        content: &str,
    ) -> Result<Option<Prompt>, DomainError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        let res = sqlx::query(
            "UPDATE ai_prompts SET name = ?1, content = ?2, updated_at = datetime('now') WHERE id = ?3",
        )
        .bind(name)
        .bind(content)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("更新 Prompt 失败: {e}")))?;
        let mut changes = Vec::new();
        if res.rows_affected() > 0 {
            add_operation_log_tx(&mut tx, "更新 Prompt", &format!("更新 Prompt: {name}")).await?;
            changes.push(record_change_tx(&mut tx, "ai_prompts", id, "update").await?);
        }
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        self.publish_changes(changes);
        PromptPort::find_by_id(self, id).await
    }

    async fn delete(&self, id: i64) -> Result<(), DomainError> {
        let Some(prompt) = PromptPort::find_by_id(self, id).await? else {
            return Ok(());
        };
        if prompt.is_default {
            return Err(DomainError::validation(
                ErrorCode::DefaultPromptProtected,
                "不能删除默认 Prompt",
            ));
        }
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        sqlx::query("DELETE FROM ai_prompts WHERE id = ?1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("删除 Prompt 失败: {e}")))?;
        add_operation_log_tx(&mut tx, "删除 Prompt", &format!("删除 Prompt ID: {id}")).await?;
        let change = record_change_tx(&mut tx, "ai_prompts", id, "delete").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        self.publish_changes(vec![change]);
        Ok(())
    }
}

#[async_trait]
impl ChatHistoryPort for SqliteStore {
    async fn save(
        &self,
        title: &str,
        messages: Value,
        prompt_id: Option<i64>,
    ) -> Result<ChatHistory, DomainError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        let (stripped, attachment_hashes) =
            crate::chat_attachments::externalize_chat_messages_tx(&mut tx, &messages).await?;
        let res = sqlx::query(
            "INSERT INTO chat_threads (title, messages, prompt_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, datetime('now'), datetime('now'))",
        )
        .bind(title)
        .bind(stripped.to_string())
        .bind(prompt_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("保存聊天记录失败: {e}")))?;
        let id = res.last_insert_rowid();
        if !attachment_hashes.is_empty() {
            crate::chat_attachments::replace_thread_attachment_links_tx(
                &mut tx,
                id,
                &attachment_hashes,
            )
            .await?;
        }
        let change = record_change_tx(&mut tx, "chat_threads", id, "insert").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        self.publish_changes(vec![change]);
        ChatHistoryPort::find_by_id(self, id)
            .await?
            .ok_or_else(|| DomainError::Database("聊天记录保存后不存在".to_string()))
    }

    async fn update(&self, id: i64, messages: Value) -> Result<Option<ChatHistory>, DomainError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        let exists: i64 =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM chat_threads WHERE id = ?1)")
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(format!("检查聊天记录是否存在失败: {e}")))?;
        let mut changes = Vec::new();
        if exists == 1 {
            let (stripped, attachment_hashes) =
                crate::chat_attachments::externalize_chat_messages_tx(&mut tx, &messages).await?;
            sqlx::query(
                "UPDATE chat_threads SET messages = ?1, updated_at = datetime('now') WHERE id = ?2",
            )
            .bind(stripped.to_string())
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("更新聊天记录失败: {e}")))?;
            crate::chat_attachments::replace_thread_attachment_links_tx(
                &mut tx,
                id,
                &attachment_hashes,
            )
            .await?;
            changes.push(record_change_tx(&mut tx, "chat_threads", id, "update").await?);
        }
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        self.publish_changes(changes);
        ChatHistoryPort::find_by_id(self, id).await
    }

    async fn list_all(&self, limit: Option<u32>) -> Result<Vec<ChatHistory>, DomainError> {
        let safe_limit = i64::from(limit.unwrap_or(50).clamp(1, 1000));
        let rows = sqlx::query(
            "SELECT id, title, NULL AS messages, prompt_id, created_at, updated_at
             FROM chat_threads
             ORDER BY updated_at DESC, id DESC
             LIMIT ?1",
        )
        .bind(safe_limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("查询聊天记录列表失败: {e}")))?;
        Ok(rows.iter().map(|r| map_chat_row(r, false)).collect())
    }

    async fn find_by_id(&self, id: i64) -> Result<Option<ChatHistory>, DomainError> {
        let row = sqlx::query(
            "SELECT id, title, messages, prompt_id, created_at, updated_at
             FROM chat_threads WHERE id = ?1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("读取聊天记录失败: {e}")))?;
        let Some(mut chat) = row.as_ref().map(|r| map_chat_row(r, true)) else {
            return Ok(None);
        };
        if let Some(messages) = chat.messages.take() {
            chat.messages =
                Some(crate::chat_attachments::hydrate_chat_messages(&self.pool, messages).await?);
        }
        Ok(Some(chat))
    }

    async fn delete(&self, id: i64) -> Result<(), DomainError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        sqlx::query("DELETE FROM chat_thread_attachments WHERE thread_id = ?1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("清理聊天附件关联失败: {e}")))?;
        let res = sqlx::query("DELETE FROM chat_threads WHERE id = ?1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("删除聊天记录失败: {e}")))?;
        if res.rows_affected() > 0 {
            crate::chat_attachments::cleanup_orphan_chat_attachments_tx(&mut tx).await?;
        }
        let change = record_change_tx(&mut tx, "chat_threads", id, "delete").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        self.publish_changes(vec![change]);
        Ok(())
    }
}

#[async_trait]
impl MaintenancePort for SqliteStore {
    async fn health_status(&self) -> Result<DbHealthStatus, DomainError> {
        Ok(self.health.clone())
    }

    async fn change_log_watermark(&self) -> Result<(i64, i64), DomainError> {
        let min_seq: i64 = sqlx::query_scalar(
            "SELECT COALESCE((SELECT min_seq FROM change_log_meta WHERE id = 1), 0)",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("读取变更日志水位失败: {e}")))?;
        let latest_seq: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(seq), 0) FROM change_log")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("读取最新变更序号失败: {e}")))?;
        Ok((min_seq, latest_seq.max(min_seq)))
    }

    async fn list_changes_since(
        &self,
        since_seq: i64,
        limit: u32,
    ) -> Result<Vec<ChangeEvent>, DomainError> {
        let safe_limit = i64::from(limit.clamp(1, 5000));
        let rows = sqlx::query(
            "SELECT seq, table_name, pk, op, created_at
             FROM change_log
             WHERE seq > ?1
             ORDER BY seq ASC
             LIMIT ?2",
        )
        .bind(since_seq)
        .bind(safe_limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("读取变更流失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| ChangeEvent {
                seq: r.get("seq"),
                table_name: r.get("table_name"),
                pk: r.get("pk"),
                op: r.get("op"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    async fn create_snapshot(&self, target_path: &str) -> Result<(), DomainError> {
        vacuum_snapshot(&self.pool, Path::new(target_path)).await
    }
}

// ── ReviewPort（M6 FSRS-5 间隔复习调度与预测） ─────────────────────────────────

#[async_trait]
impl ReviewPort for SqliteStore {
    async fn get_due_queue(
        &self,
        bank_id: Option<i64>,
        limit: u32,
    ) -> Result<Vec<DueReviewItem>, DomainError> {
        let safe_limit = i64::from(limit.clamp(1, 500));
        let now: String = sqlx::query_scalar("SELECT datetime('now')")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;

        let rows = if let Some(bid) = bank_id.filter(|v| *v > 0) {
            sqlx::query(
                "SELECT rs.question_id, rs.stability, rs.difficulty, rs.lapses, rs.reps,
                        rs.consecutive_correct, rs.state, rs.due_at, rs.last_review_at,
                        q.id, q.bank_id, q.kind, q.stem_md, q.payload, q.analysis_md,
                        q.created_at, q.updated_at
                 FROM review_states rs
                 INNER JOIN questions q ON q.id = rs.question_id AND q.deleted_at IS NULL
                 WHERE rs.bank_id = ?1 AND (rs.due_at <= ?2 OR rs.in_wrong_book = 1)
                 ORDER BY rs.due_at ASC, rs.lapses DESC, rs.question_id ASC
                 LIMIT ?3",
            )
            .bind(bid)
            .bind(&now)
            .bind(safe_limit)
            .fetch_all(&self.pool)
            .await
        } else {
            sqlx::query(
                "SELECT rs.question_id, rs.stability, rs.difficulty, rs.lapses, rs.reps,
                        rs.consecutive_correct, rs.state, rs.due_at, rs.last_review_at,
                        q.id, q.bank_id, q.kind, q.stem_md, q.payload, q.analysis_md,
                        q.created_at, q.updated_at
                 FROM review_states rs
                 INNER JOIN questions q ON q.id = rs.question_id AND q.deleted_at IS NULL
                 WHERE rs.due_at <= ?1 OR rs.in_wrong_book = 1
                 ORDER BY rs.due_at ASC, rs.lapses DESC, rs.question_id ASC
                 LIMIT ?2",
            )
            .bind(&now)
            .bind(safe_limit)
            .fetch_all(&self.pool)
            .await
        }
        .map_err(|e| DomainError::Database(format!("查询待复习队列失败: {e}")))?;

        let mut items = Vec::with_capacity(rows.len());
        for row in &rows {
            let question = map_question_row(row)?;
            let last_review_at: Option<String> = row.get("last_review_at");
            let stability: f64 = row.get("stability");
            let review_state = ReviewState {
                question_id: row.get("question_id"),
                stability,
                difficulty: row.get("difficulty"),
                lapses: row.get("lapses"),
                reps: row.get("reps"),
                consecutive_correct: row.get("consecutive_correct"),
                state: parse_card_state(&row.get::<String, _>("state")),
                due_at: row.get("due_at"),
                last_review_at: last_review_at.clone(),
            };
            let elapsed = last_review_at
                .as_deref()
                .map_or(0.0, |last| elapsed_days_between_utc(last, &now));
            let retrievability = fsrs_retrievability(elapsed, stability);
            items.push(DueReviewItem {
                question,
                review_state,
                retrievability,
            });
        }
        Ok(items)
    }

    async fn submit_review_rating(
        &self,
        question_id: i64,
        rating: FsrsRating,
        params: &FsrsParameters,
    ) -> Result<FsrsReviewOutcome, DomainError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启 FSRS 复习评分事务失败: {e}")))?;

        let bank_id: Option<i64> = sqlx::query_scalar(
            "SELECT bank_id FROM questions WHERE id = ?1 AND deleted_at IS NULL",
        )
        .bind(question_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("校验复习题目失败: {e}")))?;

        let Some(bank_id) = bank_id else {
            return Err(DomainError::not_found(
                ErrorCode::QuestionNotFound,
                "题目不存在或已在回收站中",
            ));
        };

        let now: String = sqlx::query_scalar("SELECT datetime('now')")
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;

        let threshold: i64 = sqlx::query_scalar("SELECT value FROM settings WHERE key = ?1")
            .bind(WRONG_BOOK_THRESHOLD_KEY)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?
            .and_then(|v: String| v.parse::<i64>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(3);

        let grade = match rating {
            FsrsRating::Again => "incorrect",
            FsrsRating::Hard => "partial",
            FsrsRating::Good | FsrsRating::Easy => "correct",
        };
        let answer_json = json!({ "fsrsRating": rating }).to_string();
        sqlx::query(
            "INSERT INTO attempts (session_id, question_id, bank_id, answer, grade, duration_ms, answered_at)
             VALUES (NULL, ?1, ?2, ?3, ?4, 0, ?5)",
        )
        .bind(question_id)
        .bind(bank_id)
        .bind(&answer_json)
        .bind(grade)
        .bind(&now)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("写入复习事件失败: {e}")))?;

        let prev_row = sqlx::query(
            "SELECT stability, difficulty, lapses, reps, consecutive_correct, state,
                    in_wrong_book, added_to_wrong_book_at, last_wrong_at, due_at, last_review_at
             FROM review_states WHERE question_id = ?1",
        )
        .bind(question_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(e.to_string()))?;

        let prev_in_wrong_book = prev_row
            .as_ref()
            .is_some_and(|r| r.get::<i64, _>("in_wrong_book") == 1);
        let prev_added_at = prev_row.as_ref().map_or_else(
            || now.clone(),
            |r| r.get::<String, _>("added_to_wrong_book_at"),
        );
        let prev_last_wrong = prev_row
            .as_ref()
            .map_or_else(|| now.clone(), |r| r.get::<String, _>("last_wrong_at"));

        let prev_state = prev_row.map(|r| ReviewState {
            question_id,
            stability: r.get("stability"),
            difficulty: r.get("difficulty"),
            lapses: r.get("lapses"),
            reps: r.get("reps"),
            consecutive_correct: r.get("consecutive_correct"),
            state: parse_card_state(&r.get::<String, _>("state")),
            due_at: r.get("due_at"),
            last_review_at: r.get("last_review_at"),
        });

        let outcome = schedule_fsrs_review(prev_state, question_id, rating, &now, None, params);
        let is_recall = rating.is_recall();
        let next_in_wrong_book = i64::from(
            !is_recall || (prev_in_wrong_book && outcome.state.consecutive_correct < threshold),
        );
        let next_added_at = if !is_recall && !prev_in_wrong_book {
            now.clone()
        } else {
            prev_added_at
        };
        let next_last_wrong = if !is_recall {
            now.clone()
        } else {
            prev_last_wrong
        };

        sqlx::query(
            "INSERT INTO review_states
               (question_id, bank_id, stability, difficulty, lapses, reps, consecutive_correct,
                state, in_wrong_book, added_to_wrong_book_at, last_wrong_at, due_at, last_review_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT(question_id) DO UPDATE SET
               bank_id = excluded.bank_id,
               stability = excluded.stability,
               difficulty = excluded.difficulty,
               lapses = excluded.lapses,
               reps = excluded.reps,
               consecutive_correct = excluded.consecutive_correct,
               state = excluded.state,
               in_wrong_book = excluded.in_wrong_book,
               added_to_wrong_book_at = excluded.added_to_wrong_book_at,
               last_wrong_at = excluded.last_wrong_at,
               due_at = excluded.due_at,
               last_review_at = excluded.last_review_at",
        )
        .bind(question_id)
        .bind(bank_id)
        .bind(outcome.state.stability)
        .bind(outcome.state.difficulty)
        .bind(outcome.state.lapses)
        .bind(outcome.state.reps)
        .bind(outcome.state.consecutive_correct)
        .bind(outcome.state.state.as_str())
        .bind(next_in_wrong_book)
        .bind(&next_added_at)
        .bind(&next_last_wrong)
        .bind(&outcome.state.due_at)
        .bind(&outcome.state.last_review_at)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("更新 FSRS 状态失败: {e}")))?;

        let mut changes =
            vec![record_change_tx(&mut tx, "review_states", question_id, "update").await?];
        let bkt_changes = update_bkt_for_question_tx(&mut tx, question_id, is_recall, &now).await?;
        changes.extend(bkt_changes);

        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交 FSRS 复习评分事务失败: {e}")))?;
        self.publish_changes(changes);
        Ok(outcome)
    }

    async fn get_forecast(
        &self,
        bank_id: Option<i64>,
        days: u32,
    ) -> Result<Vec<FsrsForecastDay>, DomainError> {
        let safe_days = days.clamp(1, 90);
        let now: String = sqlx::query_scalar("SELECT datetime('now')")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;

        let mut dates: Vec<String> = Vec::with_capacity(safe_days as usize);
        let mut counts: HashMap<String, i64> = HashMap::with_capacity(safe_days as usize);
        for offset in 0..safe_days {
            let shifted = add_days_to_sqlite_utc(&now, f64::from(offset));
            let day = shifted.chars().take(10).collect::<String>();
            counts.insert(day.clone(), 0);
            dates.push(day);
        }

        let today = dates.first().cloned().unwrap_or_default();
        // 与 get_due_queue 口径保持一致：仍在错题本中的卡片视为今日待复习
        let rows = if let Some(bid) = bank_id.filter(|v| *v > 0) {
            sqlx::query(
                "SELECT CASE WHEN rs.in_wrong_book = 1 THEN ?2 ELSE substr(rs.due_at, 1, 10) END AS due_day,
                        COUNT(*) AS cnt
                 FROM review_states rs
                 INNER JOIN questions q ON q.id = rs.question_id AND q.deleted_at IS NULL
                 WHERE rs.bank_id = ?1
                 GROUP BY due_day",
            )
            .bind(bid)
            .bind(&today)
            .fetch_all(&self.pool)
            .await
        } else {
            sqlx::query(
                "SELECT CASE WHEN rs.in_wrong_book = 1 THEN ?1 ELSE substr(rs.due_at, 1, 10) END AS due_day,
                        COUNT(*) AS cnt
                 FROM review_states rs
                 INNER JOIN questions q ON q.id = rs.question_id AND q.deleted_at IS NULL
                 GROUP BY due_day",
            )
            .bind(&today)
            .fetch_all(&self.pool)
            .await
        }
        .map_err(|e| DomainError::Database(format!("查询复习预测失败: {e}")))?;

        for row in rows {
            let due_day: String = row.get("due_day");
            let cnt: i64 = row.get("cnt");
            let bucket = if due_day <= today { &today } else { &due_day };
            if let Some(slot) = counts.get_mut(bucket) {
                *slot += cnt;
            }
        }

        Ok(dates
            .into_iter()
            .map(|date| {
                let due_count = counts.get(&date).copied().unwrap_or(0);
                FsrsForecastDay { date, due_count }
            })
            .collect())
    }

    async fn list_optimization_samples(
        &self,
        limit: u32,
    ) -> Result<Vec<FsrsOptimizationSample>, DomainError> {
        let safe_limit = i64::from(limit.clamp(10, 50_000));
        let rows = sqlx::query(
            "SELECT question_id, answer, grade, answered_at
             FROM attempts
             ORDER BY question_id ASC, answered_at ASC, id ASC
             LIMIT ?1",
        )
        .bind(safe_limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("读取 FSRS 优化样本失败: {e}")))?;

        let mut samples = Vec::with_capacity(rows.len());
        let mut prev_by_question: HashMap<i64, String> = HashMap::new();

        for row in rows {
            let qid: i64 = row.get("question_id");
            let answered_at: String = row.get("answered_at");
            let answer_raw: String = row.get("answer");
            let grade: String = row.get("grade");

            let rating = serde_json::from_str::<Value>(&answer_raw)
                .ok()
                .and_then(|v| v.get("fsrsRating").cloned())
                .and_then(|r| serde_json::from_value::<FsrsRating>(r).ok())
                .unwrap_or(match grade.as_str() {
                    "incorrect" => FsrsRating::Again,
                    "partial" => FsrsRating::Hard,
                    _ => FsrsRating::Good,
                });

            let elapsed_days = prev_by_question
                .get(&qid)
                .map_or(0.0, |prev| elapsed_days_between_utc(prev, &answered_at));
            prev_by_question.insert(qid, answered_at);

            samples.push(FsrsOptimizationSample {
                question_id: Some(qid),
                elapsed_days,
                rating,
            });
        }
        Ok(samples)
    }
}

// ── KnowledgePort（M6 知识点树与 BKT 掌握度追踪） ────────────────────────────

#[async_trait]
impl KnowledgePort for SqliteStore {
    async fn list_knowledge_points(
        &self,
        bank_id: i64,
    ) -> Result<Vec<KnowledgePoint>, DomainError> {
        let rows = sqlx::query(
            "SELECT id, bank_id, parent_id, name, source, created_at
             FROM knowledge_points
             WHERE bank_id = ?1
             ORDER BY COALESCE(parent_id, 0) ASC, id ASC",
        )
        .bind(bank_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("查询知识点列表失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| KnowledgePoint {
                id: r.get("id"),
                bank_id: r.get("bank_id"),
                parent_id: r.get("parent_id"),
                name: r.get("name"),
                source: r.get("source"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    async fn create_knowledge_point(
        &self,
        bank_id: i64,
        name: &str,
        parent_id: Option<i64>,
    ) -> Result<KnowledgePoint, DomainError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(DomainError::validation(
                ErrorCode::ValidationFailed,
                "知识点名称不能为空",
            ));
        }
        let normalized_parent_id = parent_id.filter(|v| *v > 0);
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启创建知识点事务失败: {e}")))?;

        let bank_ok: i64 = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM banks WHERE id = ?1)")
            .bind(bank_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("校验题库存在性失败: {e}")))?;
        if bank_ok == 0 {
            return Err(DomainError::not_found(
                ErrorCode::BankNotFound,
                "题库不存在",
            ));
        }

        if let Some(pid) = normalized_parent_id {
            let parent_bank_id: Option<i64> =
                sqlx::query_scalar("SELECT bank_id FROM knowledge_points WHERE id = ?1")
                    .bind(pid)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| DomainError::Database(format!("校验父知识点失败: {e}")))?;
            match parent_bank_id {
                None => {
                    return Err(DomainError::validation(
                        ErrorCode::ValidationFailed,
                        "指定的父知识点不存在",
                    ));
                }
                Some(pb) if pb != bank_id => {
                    return Err(DomainError::validation(
                        ErrorCode::ValidationFailed,
                        "父知识点必须属于同一题库",
                    ));
                }
                Some(_) => {}
            }
        }

        let res = sqlx::query(
            "INSERT INTO knowledge_points (bank_id, parent_id, name, source, created_at)
             VALUES (?1, ?2, ?3, 'manual', datetime('now'))",
        )
        .bind(bank_id)
        .bind(normalized_parent_id)
        .bind(trimmed)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("创建知识点失败: {e}")))?;

        let id = res.last_insert_rowid();
        sqlx::query(
            "INSERT OR IGNORE INTO mastery_states (kp_id, p_mastered, evidence_count, updated_at)
             VALUES (?1, 0.2, 0, datetime('now'))",
        )
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("初始化知识点掌握度失败: {e}")))?;

        let change = record_change_tx(&mut tx, "knowledge_points", id, "insert").await?;
        let created_at: String =
            sqlx::query_scalar("SELECT created_at FROM knowledge_points WHERE id = ?1")
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(e.to_string()))?;

        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交创建知识点事务失败: {e}")))?;
        self.publish_changes(vec![change]);

        Ok(KnowledgePoint {
            id,
            bank_id,
            parent_id: parent_id.filter(|v| *v > 0),
            name: trimmed.to_string(),
            source: "manual".to_string(),
            created_at,
        })
    }

    async fn delete_knowledge_point(&self, id: i64) -> Result<(), DomainError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        sqlx::query("DELETE FROM knowledge_points WHERE id = ?1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("删除知识点失败: {e}")))?;
        let change = record_change_tx(&mut tx, "knowledge_points", id, "delete").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        self.publish_changes(vec![change]);
        Ok(())
    }

    async fn link_question_knowledge_points(
        &self,
        question_id: i64,
        kp_ids: &[i64],
    ) -> Result<(), DomainError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启知识点关联事务失败: {e}")))?;

        let question_bank_id: Option<i64> = sqlx::query_scalar(
            "SELECT bank_id FROM questions WHERE id = ?1 AND deleted_at IS NULL",
        )
        .bind(question_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(e.to_string()))?;
        let Some(question_bank_id) = question_bank_id else {
            return Err(DomainError::not_found(
                ErrorCode::QuestionNotFound,
                "题目不存在",
            ));
        };

        let unique_ids: HashSet<i64> = kp_ids.iter().copied().filter(|id| *id > 0).collect();
        for &kp_id in &unique_ids {
            let kp_bank_id: Option<i64> =
                sqlx::query_scalar("SELECT bank_id FROM knowledge_points WHERE id = ?1")
                    .bind(kp_id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|e| DomainError::Database(format!("校验知识点归属失败: {e}")))?;
            match kp_bank_id {
                None => {
                    return Err(DomainError::validation(
                        ErrorCode::ValidationFailed,
                        format!("知识点 ID {kp_id} 不存在"),
                    ));
                }
                Some(kb) if kb != question_bank_id => {
                    return Err(DomainError::validation(
                        ErrorCode::ValidationFailed,
                        "禁止将题目关联到其他题库的知识点",
                    ));
                }
                Some(_) => {}
            }
        }

        sqlx::query("DELETE FROM question_knowledge_points WHERE question_id = ?1")
            .bind(question_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("清理旧知识点关联失败: {e}")))?;

        for kp_id in unique_ids {
            sqlx::query(
                "INSERT INTO question_knowledge_points (question_id, kp_id, source)
                 VALUES (?1, ?2, 'manual')",
            )
            .bind(question_id)
            .bind(kp_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("绑定知识点关联失败: {e}")))?;
        }

        crate::knowledge_auto::replay_bank_bkt_mastery_tx(&mut tx, question_bank_id).await?;

        let change = record_change_tx(&mut tx, "knowledge_points", question_id, "update").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交知识点关联事务失败: {e}")))?;
        self.publish_changes(vec![change]);
        Ok(())
    }

    async fn get_knowledge_mastery(
        &self,
        bank_id: Option<i64>,
    ) -> Result<Vec<KnowledgeMastery>, DomainError> {
        let rows = if let Some(bid) = bank_id.filter(|v| *v > 0) {
            sqlx::query(
                "SELECT kp.id AS kp_id, kp.bank_id, kp.name, kp.source,
                        COALESCE(ms.p_mastered, 0.2) AS p_mastered,
                        COALESCE(ms.evidence_count, 0) AS evidence_count,
                        COALESCE(ms.updated_at, kp.created_at) AS updated_at,
                        COUNT(q.id) AS question_count
                 FROM knowledge_points kp
                 LEFT JOIN mastery_states ms ON ms.kp_id = kp.id
                 LEFT JOIN question_knowledge_points qkp ON qkp.kp_id = kp.id
                 LEFT JOIN questions q ON q.id = qkp.question_id AND q.deleted_at IS NULL
                 WHERE kp.bank_id = ?1
                 GROUP BY kp.id
                 ORDER BY
                   CASE WHEN COALESCE(ms.evidence_count, 0) > 0 THEN 0 ELSE 1 END ASC,
                   COALESCE(ms.p_mastered, 0.2) ASC,
                   COALESCE(ms.evidence_count, 0) DESC,
                   kp.id ASC",
            )
            .bind(bid)
            .fetch_all(&self.pool)
            .await
        } else {
            sqlx::query(
                "SELECT kp.id AS kp_id, kp.bank_id, kp.name, kp.source,
                        COALESCE(ms.p_mastered, 0.2) AS p_mastered,
                        COALESCE(ms.evidence_count, 0) AS evidence_count,
                        COALESCE(ms.updated_at, kp.created_at) AS updated_at,
                        COUNT(q.id) AS question_count
                 FROM knowledge_points kp
                 LEFT JOIN mastery_states ms ON ms.kp_id = kp.id
                 LEFT JOIN question_knowledge_points qkp ON qkp.kp_id = kp.id
                 LEFT JOIN questions q ON q.id = qkp.question_id AND q.deleted_at IS NULL
                 GROUP BY kp.id
                 ORDER BY
                   CASE WHEN COALESCE(ms.evidence_count, 0) > 0 THEN 0 ELSE 1 END ASC,
                   COALESCE(ms.p_mastered, 0.2) ASC,
                   COALESCE(ms.evidence_count, 0) DESC,
                   kp.id ASC",
            )
            .fetch_all(&self.pool)
            .await
        }
        .map_err(|e| DomainError::Database(format!("查询知识点掌握度失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| KnowledgeMastery {
                kp_id: r.get("kp_id"),
                bank_id: r.get("bank_id"),
                name: r.get("name"),
                source: r.get("source"),
                p_mastered: r.get("p_mastered"),
                evidence_count: r.get("evidence_count"),
                question_count: r.get("question_count"),
                updated_at: r.get("updated_at"),
            })
            .collect())
    }

    async fn rename_knowledge_point(
        &self,
        id: i64,
        name: &str,
    ) -> Result<KnowledgePoint, DomainError> {
        self.rename_knowledge_point_impl(id, name).await
    }

    async fn merge_knowledge_points(
        &self,
        source_id: i64,
        target_id: i64,
    ) -> Result<KnowledgePoint, DomainError> {
        self.merge_knowledge_points_impl(source_id, target_id).await
    }

    async fn list_bank_question_knowledge_links(
        &self,
        bank_id: i64,
    ) -> Result<Vec<QuestionKnowledgeLink>, DomainError> {
        self.list_bank_question_knowledge_links_impl(bank_id).await
    }

    async fn get_bank_knowledge_overview(
        &self,
        bank_id: i64,
    ) -> Result<BankKnowledgeOverview, DomainError> {
        self.get_bank_knowledge_overview_impl(bank_id).await
    }

    async fn auto_classify_bank_local(
        &self,
        bank_id: i64,
        force_rebuild: bool,
    ) -> Result<AutoKnowledgeResult, DomainError> {
        self.auto_classify_bank_local_impl(bank_id, force_rebuild)
            .await
    }

    async fn apply_ai_knowledge_taxonomy(
        &self,
        bank_id: i64,
        assignments: &[AutoKnowledgeAssignment],
        replace_auto: bool,
    ) -> Result<AutoKnowledgeResult, DomainError> {
        self.apply_ai_knowledge_taxonomy_impl(bank_id, assignments, replace_auto)
            .await
    }
}

// ── SemanticPort（M6 本地向量缓存、语义查重与相似题检索） ──────────────────────

const EMBEDDING_INDEX_VERSION: &str = "v3";
const EMBEDDING_UPSERT_CHUNK_SIZE: usize = 128;

/// 从强类型题目载荷中提取选项与文本答案，确保向量索引与混合检索覆盖选项关键词（如「双边滤波」）。
fn extract_searchable_payload_text(payload_json: &str) -> String {
    let Ok(kind) = serde_json::from_str::<QuestionKind>(payload_json) else {
        return String::new();
    };
    let mut parts: Vec<String> = Vec::new();
    match kind {
        QuestionKind::Single { options, .. } | QuestionKind::Multiple { options, .. } => {
            for opt in options {
                let text = opt.text.trim();
                if !text.is_empty() {
                    parts.push(text.to_string());
                }
            }
        }
        QuestionKind::Fill { blanks } => {
            for blank in blanks {
                for ans in blank.acceptable_answers {
                    let text = ans.trim();
                    if !text.is_empty() {
                        parts.push(text.to_string());
                    }
                }
            }
        }
        QuestionKind::Short {
            reference_answer,
            rubric,
        } => {
            let ans = reference_answer.trim();
            if !ans.is_empty() {
                parts.push(ans.to_string());
            }
            if let Some(r) = rubric.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                parts.push(r.to_string());
            }
        }
        QuestionKind::Boolean { .. } => {}
    }
    parts.join(" ")
}

fn build_question_embedding_text(
    stem_md: &str,
    payload_json: &str,
    analysis_md: Option<&str>,
) -> String {
    let mut sections = Vec::with_capacity(3);
    let stem = qp_domain::strip_media_tokens(stem_md.trim());
    if !stem.is_empty() {
        sections.push(stem);
    }
    let payload_text =
        qp_domain::strip_media_tokens(&extract_searchable_payload_text(payload_json));
    if !payload_text.is_empty() {
        sections.push(payload_text);
    }
    if let Some(analysis) = analysis_md.map(str::trim).filter(|s| !s.is_empty()) {
        sections.push(qp_domain::strip_media_tokens(analysis));
    }
    sections.join("\n")
}

/// 解析用户提问中显式指定的题号（如 `#388`、`题目#325`、`题号 42`、`第12题`、`ID:388`）。
/// 避免把「这 14 道题」「近 30 天」等普通数量词误判为题号。
pub fn extract_explicit_question_ids(query: &str) -> Vec<i64> {
    let chars: Vec<char> = query.chars().collect();
    let n = chars.len();
    let mut ids = Vec::new();
    let mut seen = HashSet::new();

    let mut push_id = |digits: &str| {
        if let Ok(id) = digits.parse::<i64>()
            && id > 0
            && seen.insert(id)
            && ids.len() < 12
        {
            ids.push(id);
        }
    };

    let read_digits = |start: usize| -> (String, usize) {
        let mut idx = start;
        while idx < n
            && (chars[idx].is_whitespace() || matches!(chars[idx], ':' | '：' | '=' | '#' | '＃'))
        {
            idx += 1;
        }
        let digit_start = idx;
        while idx < n && chars[idx].is_ascii_digit() {
            idx += 1;
        }
        (chars[digit_start..idx].iter().collect(), idx)
    };

    let mut i = 0;
    while i < n {
        let ch = chars[i];
        // 1. #388 / ＃388
        if ch == '#' || ch == '＃' {
            let (digits, next) = read_digits(i + 1);
            if !digits.is_empty() {
                push_id(&digits);
                i = next;
                continue;
            }
        }
        // 2. 题目388 / 题目#388 / 题号388 / 题#388
        if ch == '题' {
            let prefix_len = if i + 1 < n && matches!(chars[i + 1], '目' | '号') {
                2
            } else if i + 1 < n && matches!(chars[i + 1], '#' | '＃') {
                1
            } else {
                0
            };
            if prefix_len > 0 {
                let (digits, next) = read_digits(i + prefix_len);
                if !digits.is_empty() {
                    push_id(&digits);
                    i = next;
                    continue;
                }
            }
        }
        // 3. 第388题
        if ch == '第' {
            let (digits, next) = read_digits(i + 1);
            if !digits.is_empty() {
                let mut tail = next;
                while tail < n && chars[tail].is_whitespace() {
                    tail += 1;
                }
                if tail < n && chars[tail] == '题' {
                    push_id(&digits);
                    i = tail + 1;
                    continue;
                }
            }
        }
        // 4. id:388 / id=388 / ID#388
        if (ch == 'i' || ch == 'I')
            && i + 1 < n
            && (chars[i + 1] == 'd' || chars[i + 1] == 'D')
            && (i == 0 || !chars[i - 1].is_ascii_alphanumeric())
            && i + 2 < n
            && matches!(chars[i + 2], ':' | '：' | '=' | '#' | '＃')
        {
            let (digits, next) = read_digits(i + 3);
            if !digits.is_empty() {
                push_id(&digits);
                i = next;
                continue;
            }
        }
        i += 1;
    }

    ids
}

fn is_hybrid_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF)
}

fn is_hybrid_cjk_stop(ch: char) -> bool {
    matches!(
        ch,
        '的' | '了'
            | '在'
            | '是'
            | '有'
            | '没'
            | '不'
            | '能'
            | '可'
            | '会'
            | '要'
            | '就'
            | '都'
            | '也'
            | '还'
            | '很'
            | '最'
            | '更'
            | '请'
            | '帮'
            | '我'
            | '你'
            | '他'
            | '她'
            | '它'
            | '这'
            | '那'
            | '哪'
            | '什'
            | '么'
            | '为'
            | '怎'
            | '样'
            | '吗'
            | '呢'
            | '啊'
            | '吧'
            | '里'
            | '中'
            | '上'
            | '下'
            | '与'
            | '和'
            | '及'
            | '或'
            | '但'
            | '而'
            | '并'
            | '把'
            | '被'
            | '对'
            | '给'
            | '让'
            | '向'
            | '从'
            | '到'
            | '题'
            | '库'
            | '目'
            | '解'
            | '析'
            | '答'
            | '案'
            | '编'
            | '号'
            | '问'
            | '看'
            | '一'
            | '个'
            | '些'
            | '所'
            | '关'
            | '于'
            | '否'
            | '好'
            | '做'
    )
}

const ASCII_QUERY_STOPWORDS: &[&str] = &[
    "id", "is", "of", "in", "to", "on", "at", "by", "as", "or", "an", "be", "do", "it", "the",
    "and", "for", "are", "was", "not", "can", "you", "how", "why", "what", "when", "with", "from",
    "this", "that", "have", "about",
];

const CJK_META_STOPWORDS: &[&str] = &[
    "你好", "您好", "谢谢", "详细", "讲解", "说明", "介绍", "总结", "梳理", "分析", "评估", "检查",
    "查找", "找出", "搜索", "检索", "查询", "浏览", "列出", "导入", "导出", "合理", "正常", "完整",
    "获取", "信息", "子集", "全部", "所有", "考点", "重点", "内容", "情况", "记录", "表现",
];

struct HybridQueryTerms {
    ascii: Vec<String>,
    cjk_chunks: Vec<String>,
}

fn extract_hybrid_query_terms(query: &str) -> HybridQueryTerms {
    let mut ascii = Vec::new();
    let mut ascii_seen = HashSet::new();
    let mut cur_ascii = String::new();

    for ch in query.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' || ch == '-' {
            cur_ascii.push(ch.to_ascii_lowercase());
        } else if !cur_ascii.is_empty() {
            let tok = cur_ascii.trim_matches(|c| c == '.' || c == '-' || c == '_');
            if tok.len() >= 2
                && !tok.chars().all(|c| c.is_ascii_digit())
                && !ASCII_QUERY_STOPWORDS.contains(&tok)
                && ascii_seen.insert(tok.to_string())
            {
                ascii.push(tok.to_string());
            }
            cur_ascii.clear();
        }
    }
    if !cur_ascii.is_empty() {
        let tok = cur_ascii.trim_matches(|c| c == '.' || c == '-' || c == '_');
        if tok.len() >= 2
            && !tok.chars().all(|c| c.is_ascii_digit())
            && !ASCII_QUERY_STOPWORDS.contains(&tok)
            && ascii_seen.insert(tok.to_string())
        {
            ascii.push(tok.to_string());
        }
    }

    let mut cjk_chunks = Vec::new();
    let mut cjk_seen = HashSet::new();
    let mut cur_cjk = String::new();
    for ch in query.chars() {
        if is_hybrid_cjk(ch) && !is_hybrid_cjk_stop(ch) {
            cur_cjk.push(ch);
        } else if !cur_cjk.is_empty() {
            let char_len = cur_cjk.chars().count();
            if char_len >= 2
                && !CJK_META_STOPWORDS.contains(&cur_cjk.as_str())
                && cjk_seen.insert(cur_cjk.clone())
            {
                cjk_chunks.push(cur_cjk.clone());
            }
            cur_cjk.clear();
        }
    }
    if !cur_cjk.is_empty() {
        let char_len = cur_cjk.chars().count();
        if char_len >= 2
            && !CJK_META_STOPWORDS.contains(&cur_cjk.as_str())
            && cjk_seen.insert(cur_cjk.clone())
        {
            cjk_chunks.push(cur_cjk);
        }
    }

    HybridQueryTerms { ascii, cjk_chunks }
}

fn score_hybrid_lexical(terms: &HybridQueryTerms, haystack_lower: &str) -> f64 {
    if terms.ascii.is_empty() && terms.cjk_chunks.is_empty() {
        return 0.0;
    }

    let mut total_weight = 0.0_f64;
    let mut matched_weight = 0.0_f64;

    for tok in &terms.ascii {
        total_weight += 3.0;
        if haystack_lower.contains(tok.as_str()) {
            matched_weight += 3.0;
        }
    }

    for chunk in &terms.cjk_chunks {
        let chars: Vec<char> = chunk.chars().collect();
        let w = if chars.len() >= 4 { 3.0 } else { 2.5 };
        total_weight += w;
        if haystack_lower.contains(chunk.as_str()) {
            matched_weight += w;
        } else if chars.len() >= 4 {
            // 长中文连续短语（如「防止模型」「训练集表现」）拆出 2-gram 子词匹配，避免因未分词漏命中
            let mut sub_hits = 0usize;
            let mut sub_total = 0usize;
            for win in chars.windows(2) {
                let gram: String = win.iter().collect();
                if CJK_META_STOPWORDS.contains(&gram.as_str()) {
                    continue;
                }
                sub_total += 1;
                if haystack_lower.contains(&gram) {
                    sub_hits += 1;
                }
            }
            if sub_hits > 0 && sub_total > 0 {
                matched_weight += w * ((sub_hits as f64 / sub_total as f64) * 0.85).min(0.85);
            }
        }
    }

    if total_weight <= 1e-9 || matched_weight < 1.2 {
        return 0.0;
    }
    (matched_weight / total_weight).clamp(0.0, 1.0)
}

impl SqliteStore {
    /// 懒加载并同步指定范围内的题目本地向量缓存（支持切换模型、维度或索引版本升级时自动批量重建）。
    /// 返回 `(question_id, stem_md, full_searchable_text, vector)`。
    pub(crate) async fn ensure_embeddings(
        &self,
        bank_id: Option<i64>,
        include_searchable_text: bool,
    ) -> Result<Vec<(i64, String, String, Vec<f32>)>, DomainError> {
        let embedder = self.current_embedder();
        let model_id = embedder.model_id().to_string();
        let expected_dim = embedder.dimension();
        let expected_blob_len = expected_dim * 4;

        let rows = if let Some(bid) = bank_id.filter(|v| *v > 0) {
            sqlx::query(
                "SELECT q.id, q.stem_md, q.payload, q.analysis_md,
                        qe.model_id AS emb_model, qe.dim AS emb_dim,
                        qe.content_hash AS emb_hash, qe.vector
                 FROM questions q
                 LEFT JOIN question_embeddings qe ON qe.question_id = q.id
                 WHERE q.bank_id = ?1 AND q.deleted_at IS NULL
                 ORDER BY q.created_at ASC, q.id ASC",
            )
            .bind(bid)
            .fetch_all(&self.pool)
            .await
        } else {
            sqlx::query(
                "SELECT q.id, q.stem_md, q.payload, q.analysis_md,
                        qe.model_id AS emb_model, qe.dim AS emb_dim,
                        qe.content_hash AS emb_hash, qe.vector
                 FROM questions q
                 LEFT JOIN question_embeddings qe ON qe.question_id = q.id
                 WHERE q.deleted_at IS NULL
                 ORDER BY q.created_at ASC, q.id ASC",
            )
            .fetch_all(&self.pool)
            .await
        }
        .map_err(|e| DomainError::Database(format!("读取题目向量缓存失败: {e}")))?;

        let mut results: Vec<(i64, String, String, Option<Vec<f32>>)> =
            Vec::with_capacity(rows.len());
        let mut stale_inputs: Vec<(usize, i64, String, String)> = Vec::new();

        for (idx, row) in rows.into_iter().enumerate() {
            let id: i64 = row.get("id");
            let stem_md: String = row.get("stem_md");
            let payload_json: String = row.get("payload");
            let analysis_md: Option<String> = row.get("analysis_md");
            let emb_model: Option<String> = row.get("emb_model");
            let emb_dim: Option<i64> = row.get("emb_dim");
            let emb_hash: Option<String> = row.get("emb_hash");
            let raw_blob: Option<Vec<u8>> = row.get("vector");

            // 索引缓存哈希直接基于实际送入 embedding 模型的全文计算，确保修改解析/评分标准/多可接受答案也会触发重算
            let searchable_text =
                build_question_embedding_text(&stem_md, &payload_json, analysis_md.as_deref());
            let versioned_hash = format!(
                "{EMBEDDING_INDEX_VERSION}:{}",
                compute_text_hash(&searchable_text)
            );

            let cache_valid = emb_model.as_deref() == Some(model_id.as_str())
                && emb_dim == Some(expected_dim as i64)
                && emb_hash.as_deref() == Some(versioned_hash.as_str())
                && raw_blob
                    .as_ref()
                    .is_some_and(|blob| blob.len() == expected_blob_len);

            let stored_text = if include_searchable_text {
                searchable_text.clone()
            } else {
                String::new()
            };

            if cache_valid && let Some(blob) = raw_blob {
                results.push((id, stem_md, stored_text, Some(decode_vector_blob(&blob))));
            } else {
                stale_inputs.push((idx, id, versioned_hash, searchable_text));
                results.push((id, stem_md, stored_text, None));
            }
        }

        if !stale_inputs.is_empty() {
            let texts: Vec<String> = stale_inputs
                .iter()
                .map(|(_, _, _, text)| text.clone())
                .collect();
            let embedder_bg = embedder.clone();
            let computed = tokio::task::spawn_blocking(move || {
                let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
                embedder_bg.embed_batch(&refs)
            })
            .await
            .map_err(|e| DomainError::Database(format!("后台计算题目向量失败: {e}")))?;

            let dim = expected_dim as i64;
            let pairs: Vec<_> = stale_inputs.into_iter().zip(computed).collect();
            for chunk in pairs.chunks(EMBEDDING_UPSERT_CHUNK_SIZE) {
                let mut tx =
                    self.pool.begin_with("BEGIN IMMEDIATE").await.map_err(|e| {
                        DomainError::Database(format!("开启向量缓存写入事务失败: {e}"))
                    })?;

                for ((slot_idx, qid, hash, _), vec) in chunk {
                    let blob = encode_vector_blob(vec);
                    sqlx::query(
                        "INSERT INTO question_embeddings (question_id, model_id, dim, vector, content_hash, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, datetime('now'))
                         ON CONFLICT(question_id) DO UPDATE SET
                           model_id = excluded.model_id,
                           dim = excluded.dim,
                           vector = excluded.vector,
                           content_hash = excluded.content_hash,
                           updated_at = excluded.updated_at",
                    )
                    .bind(*qid)
                    .bind(&model_id)
                    .bind(dim)
                    .bind(blob)
                    .bind(hash)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| DomainError::Database(format!("写入题目向量缓存失败: {e}")))?;
                    results[*slot_idx].3 = Some(vec.clone());
                }

                tx.commit()
                    .await
                    .map_err(|e| DomainError::Database(format!("提交向量缓存事务失败: {e}")))?;
            }
        }

        Ok(results
            .into_iter()
            .map(|(id, stem, searchable, vec)| {
                (
                    id,
                    stem,
                    searchable,
                    vec.unwrap_or_else(|| vec![0.0; expected_dim]),
                )
            })
            .collect())
    }

    async fn load_similar_questions(
        &self,
        ranked: Vec<(i64, f64)>,
    ) -> Result<Vec<SimilarQuestion>, DomainError> {
        let ids: Vec<i64> = ranked.iter().map(|(qid, _)| *qid).collect();
        let questions = QuestionPort::find_by_ids(self, &ids).await?;
        let mut by_id: HashMap<i64, Question> = questions.into_iter().map(|q| (q.id, q)).collect();
        let mut out = Vec::with_capacity(ranked.len());
        for (qid, similarity) in ranked {
            if let Some(question) = by_id.remove(&qid) {
                out.push(SimilarQuestion {
                    question,
                    similarity: (similarity * 1000.0).round() / 1000.0,
                });
            }
        }
        Ok(out)
    }
}

#[async_trait]
impl SemanticPort for SqliteStore {
    async fn find_semantic_duplicates(
        &self,
        bank_id: i64,
        threshold: f64,
    ) -> Result<SemanticDedupResult, DomainError> {
        let embedded = self.ensure_embeddings(Some(bank_id), false).await?;
        let items: Vec<EmbeddingItem> = embedded
            .into_iter()
            .map(|(id, content, _, vector)| EmbeddingItem {
                id,
                content,
                vector,
            })
            .collect();
        Ok(cluster_semantic_duplicates(&items, threshold))
    }

    async fn find_similar_questions(
        &self,
        question_id: i64,
        limit: u32,
    ) -> Result<Vec<SimilarQuestion>, DomainError> {
        let Some(target) = QuestionPort::find_by_id(self, question_id).await? else {
            return Err(DomainError::not_found(
                ErrorCode::QuestionNotFound,
                "题目不存在",
            ));
        };
        let safe_limit = limit.clamp(1, 50) as usize;
        let embedded = self.ensure_embeddings(Some(target.bank_id), false).await?;

        let target_vec = match embedded
            .iter()
            .find(|(id, _, _, _)| *id == question_id)
            .map(|(_, _, _, v)| v.clone())
        {
            Some(v) => v,
            None => {
                let embedder_bg = self.current_embedder();
                let content = target.content.clone();
                tokio::task::spawn_blocking(move || embedder_bg.embed(&content))
                    .await
                    .map_err(|e| DomainError::Database(format!("计算目标题目向量失败: {e}")))?
            }
        };

        let candidates: Vec<(i64, Vec<f32>)> = embedded
            .into_iter()
            .map(|(id, _, _, vec)| (id, vec))
            .collect();
        let ranked = rank_similar_ids(
            &target_vec,
            &candidates,
            Some(question_id),
            safe_limit,
            0.15,
        );
        self.load_similar_questions(ranked).await
    }

    async fn search_questions_semantic(
        &self,
        bank_id: Option<i64>,
        query: &str,
        limit: u32,
    ) -> Result<Vec<SimilarQuestion>, DomainError> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let safe_limit = limit.clamp(1, 50) as usize;
        let embedder_bg = self.current_embedder();
        let query_owned = trimmed.to_string();
        let query_vec = tokio::task::spawn_blocking(move || embedder_bg.embed(&query_owned))
            .await
            .map_err(|e| DomainError::Database(format!("计算查询向量失败: {e}")))?;
        let embedded = self.ensure_embeddings(bank_id, false).await?;
        let candidates: Vec<(i64, Vec<f32>)> = embedded
            .into_iter()
            .map(|(id, _, _, vec)| (id, vec))
            .collect();
        let ranked = rank_similar_ids(&query_vec, &candidates, None, safe_limit, 0.1);
        self.load_similar_questions(ranked).await
    }

    async fn search_questions_hybrid(
        &self,
        bank_id: Option<i64>,
        query: &str,
        limit: u32,
    ) -> Result<Vec<SimilarQuestion>, DomainError> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let safe_limit = limit.clamp(1, 50) as usize;

        let mut ranked: Vec<(i64, f64)> = Vec::new();
        let mut seen_ids: HashSet<i64> = HashSet::new();

        // 1. 显式题号精确直查（如 `#388`、`题目#325`、`第12题`）
        let explicit_ids = extract_explicit_question_ids(trimmed);
        if !explicit_ids.is_empty() {
            let exact_questions = QuestionPort::find_by_ids(self, &explicit_ids).await?;
            for q in exact_questions {
                if bank_id.filter(|b| *b > 0).is_none_or(|b| q.bank_id == b)
                    && seen_ids.insert(q.id)
                {
                    ranked.push((q.id, 1.0));
                }
            }
            if ranked.len() >= safe_limit {
                ranked.truncate(safe_limit);
                return self.load_similar_questions(ranked).await;
            }
        }

        // 2. 题干 + 选项 + 答案 + 解析 混合检索（精确关键词 + 自适应噪声门槛向量语义）
        let embedder = self.current_embedder();
        let is_dense_bert = embedder.dimension() >= 384;
        let vec_floor = if is_dense_bert { 0.42 } else { 0.28 };

        let query_owned = trimmed.to_string();
        let embedder_bg = embedder.clone();
        let query_vec = tokio::task::spawn_blocking(move || embedder_bg.embed(&query_owned))
            .await
            .map_err(|e| DomainError::Database(format!("计算混合检索查询向量失败: {e}")))?;

        let terms = extract_hybrid_query_terms(trimmed);
        let embedded = self.ensure_embeddings(bank_id, true).await?;

        let mut scored: Vec<(i64, f64)> = Vec::new();
        for (id, _, searchable, vec) in &embedded {
            if seen_ids.contains(id) {
                continue;
            }
            let vec_sim = cosine_similarity(&query_vec, vec);
            let haystack_lower = searchable.to_lowercase();
            let lex_score = score_hybrid_lexical(&terms, &haystack_lower);

            let combined = if lex_score > 0.0 && vec_sim >= vec_floor * 0.65 {
                (0.55 * lex_score + 0.45 * vec_sim).clamp(0.0, 0.99)
            } else if lex_score >= 0.30 {
                (0.48 + 0.46 * lex_score).min(0.95)
            } else if vec_sim >= vec_floor {
                vec_sim
            } else {
                0.0
            };

            if combined > 0.0 {
                scored.push((*id, combined));
            }
        }

        scored.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let remaining = safe_limit.saturating_sub(ranked.len());
        for (qid, score) in scored.into_iter().take(remaining) {
            if seen_ids.insert(qid) {
                ranked.push((qid, score));
            }
        }

        self.load_similar_questions(ranked).await
    }

    fn active_embedder_id(&self) -> String {
        self.current_embedder().model_id().to_string()
    }
}
