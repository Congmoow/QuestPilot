//! 共享的 SQLite 事务、变更日志、行映射与向量缓存同步辅助函数。

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock as StdRwLock};

use qp_domain::{
    BKT_INITIAL_MASTERY, ChangeEvent, ChatHistory, DbChangedBatch, DomainError, Prompt, Question,
    QuestionBank, QuestionKind, ReviewCardState, ReviewState, WrongBookPolicy,
    apply_practice_outcome, compute_text_hash, strip_media_tokens, update_bkt_mastery,
};
use qp_embed::{EmbeddingProvider, LocalNgramEmbedder, decode_vector_blob, encode_vector_blob};
use serde_json::Value;
use sqlx::{Row, SqlitePool};
use tokio::sync::broadcast;

const EMBEDDING_INDEX_VERSION: &str = "v3";
const EMBEDDING_UPSERT_CHUNK_SIZE: usize = 128;

pub(crate) fn publish_changes(
    change_tx: &broadcast::Sender<DbChangedBatch>,
    events: Vec<ChangeEvent>,
) {
    if let Some(latest_seq) = events.last().map(|event| event.seq) {
        let _ = change_tx.send(DbChangedBatch {
            latest_seq,
            events,
            full_refresh: None,
        });
    }
}

pub(crate) fn current_embedder_from(
    embedder: &Arc<StdRwLock<Arc<dyn EmbeddingProvider>>>,
) -> Arc<dyn EmbeddingProvider> {
    embedder
        .read()
        .map(|guard| guard.clone())
        .unwrap_or_else(|_| Arc::new(LocalNgramEmbedder::default()))
}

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

pub(crate) async fn add_operation_log_tx(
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

pub(crate) async fn bank_exists(pool: &SqlitePool, bank_id: i64) -> Result<bool, DomainError> {
    let exists: i64 = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM banks WHERE id = ?1)")
        .bind(bank_id)
        .fetch_one(pool)
        .await
        .map_err(|e| DomainError::Database(format!("检查题库存在性失败: {e}")))?;
    Ok(exists == 1)
}

pub(crate) async fn touch_bank_tx(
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

pub(crate) fn map_question_row(row: &sqlx::sqlite::SqliteRow) -> Result<Question, DomainError> {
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

pub(crate) fn map_bank_row(row: &sqlx::sqlite::SqliteRow) -> QuestionBank {
    QuestionBank {
        id: row.get("id"),
        name: row.get("name"),
        description: row.get("description"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
        question_count: row.get("question_count"),
    }
}

pub(crate) fn map_prompt_row(row: &sqlx::sqlite::SqliteRow) -> Prompt {
    Prompt {
        id: row.get("id"),
        name: row.get("name"),
        content: row.get("content"),
        is_default: row.get::<i64, _>("is_default") == 1,
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }
}

pub(crate) fn map_chat_row(row: &sqlx::sqlite::SqliteRow, include_messages: bool) -> ChatHistory {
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

pub(crate) fn parse_card_state(raw: &str) -> ReviewCardState {
    match raw {
        "learning" => ReviewCardState::Learning,
        "review" => ReviewCardState::Review,
        "relearning" => ReviewCardState::Relearning,
        _ => ReviewCardState::New,
    }
}

pub(crate) async fn find_question_by_id(
    pool: &SqlitePool,
    id: i64,
) -> Result<Option<Question>, DomainError> {
    let row = sqlx::query(
        "SELECT id, bank_id, kind, stem_md, payload, analysis_md, created_at, updated_at
         FROM questions
         WHERE id = ?1 AND deleted_at IS NULL",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .map_err(|e| DomainError::Database(format!("读取题目失败: {e}")))?;
    row.as_ref().map(map_question_row).transpose()
}

pub(crate) async fn find_questions_by_ids(
    pool: &SqlitePool,
    ids: &[i64],
) -> Result<Vec<Question>, DomainError> {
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
        .fetch_all(pool)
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

pub(crate) async fn update_bkt_for_question_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    question_id: i64,
    is_correct: bool,
    now: &str,
) -> Result<Vec<ChangeEvent>, DomainError> {
    let kp_rows = sqlx::query(
        "SELECT qkp.kp_id, COALESCE(ms.p_mastered, ?2) AS p_mastered,
                COALESCE(ms.evidence_count, 0) AS evidence_count
         FROM question_knowledge_points qkp
         LEFT JOIN mastery_states ms ON ms.kp_id = qkp.kp_id
         WHERE qkp.question_id = ?1",
    )
    .bind(question_id)
    .bind(BKT_INITIAL_MASTERY)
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

/// 在同一事务内写入单题作答事件、更新 FSRS `review_states` 与 BKT 知识点掌握度。
pub(crate) async fn apply_practice_attempt_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    session_id: Option<i64>,
    question_id: i64,
    bank_id: i64,
    is_correct: bool,
    safe_threshold: u32,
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
    let next_in_wrong_book = i64::from(WrongBookPolicy::next_in_wrong_book(
        prev_in_wrong_book,
        is_correct,
        next.consecutive_correct.max(0) as u32,
        safe_threshold,
    ));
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

/// 按历史 `attempts` 顺序重放题库内所有知识点的 BKT 掌握度（`mastery_states`）。
pub(crate) async fn replay_bank_bkt_mastery_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    bank_id: i64,
) -> Result<i64, DomainError> {
    let kp_ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM knowledge_points WHERE bank_id = ?1 ORDER BY id ASC")
            .bind(bank_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(|e| DomainError::Database(format!("读取题库知识点列表失败: {e}")))?;

    if kp_ids.is_empty() {
        return Ok(0);
    }

    let rows = sqlx::query(
        "SELECT qkp.kp_id, a.grade
         FROM question_knowledge_points qkp
         INNER JOIN knowledge_points kp ON kp.id = qkp.kp_id
         INNER JOIN questions q ON q.id = qkp.question_id AND q.deleted_at IS NULL
         INNER JOIN attempts a ON a.question_id = qkp.question_id
         WHERE kp.bank_id = ?1
           AND a.grade IN ('correct', 'partial', 'incorrect')
         ORDER BY a.answered_at ASC, a.id ASC",
    )
    .bind(bank_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(|e| DomainError::Database(format!("读取知识点历史作答失败: {e}")))?;

    let mut state_by_kp: HashMap<i64, (f64, i64)> = HashMap::with_capacity(kp_ids.len());
    for &kp_id in &kp_ids {
        state_by_kp.insert(kp_id, (BKT_INITIAL_MASTERY, 0));
    }

    for row in rows {
        let kp_id: i64 = row.get("kp_id");
        let grade: String = row.get("grade");
        let is_correct = grade == "correct";
        if let Some((p_mastered, evidence_count)) = state_by_kp.get_mut(&kp_id) {
            *p_mastered = update_bkt_mastery(*p_mastered, is_correct);
            *evidence_count += 1;
        }
    }

    for &kp_id in &kp_ids {
        let (p_mastered, evidence_count) = state_by_kp
            .get(&kp_id)
            .copied()
            .unwrap_or((BKT_INITIAL_MASTERY, 0));
        sqlx::query(
            "INSERT INTO mastery_states (kp_id, p_mastered, evidence_count, updated_at)
             VALUES (?1, ?2, ?3, datetime('now'))
             ON CONFLICT(kp_id) DO UPDATE SET
               p_mastered = excluded.p_mastered,
               evidence_count = excluded.evidence_count,
               updated_at = datetime('now')",
        )
        .bind(kp_id)
        .bind(p_mastered)
        .bind(evidence_count)
        .execute(&mut **tx)
        .await
        .map_err(|e| DomainError::Database(format!("回算知识点 BKT 掌握度失败: {e}")))?;
    }

    Ok(kp_ids.len() as i64)
}

/// 从强类型题目载荷中提取选项与文本答案，确保向量索引与混合检索覆盖选项关键词。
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
    let stem = strip_media_tokens(stem_md.trim());
    if !stem.is_empty() {
        sections.push(stem);
    }
    let payload_text = strip_media_tokens(&extract_searchable_payload_text(payload_json));
    if !payload_text.is_empty() {
        sections.push(payload_text);
    }
    if let Some(analysis) = analysis_md.map(str::trim).filter(|s| !s.is_empty()) {
        sections.push(strip_media_tokens(analysis));
    }
    sections.join("\n")
}

/// 懒加载并同步指定范围内的题目本地向量缓存（支持切换模型、维度或索引版本升级时自动批量重建）。
/// 返回 `(question_id, stem_md, full_searchable_text, vector)`。
pub(crate) async fn ensure_embeddings_with_pool(
    pool: &SqlitePool,
    embedder: &Arc<StdRwLock<Arc<dyn EmbeddingProvider>>>,
    bank_id: Option<i64>,
    include_searchable_text: bool,
) -> Result<Vec<(i64, String, String, Vec<f32>)>, DomainError> {
    let active_embedder = current_embedder_from(embedder);
    let model_id = active_embedder.model_id().to_string();
    let expected_dim = active_embedder.dimension();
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
        .fetch_all(pool)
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
        .fetch_all(pool)
        .await
    }
    .map_err(|e| DomainError::Database(format!("读取题目向量缓存失败: {e}")))?;

    let mut results: Vec<(i64, String, String, Option<Vec<f32>>)> = Vec::with_capacity(rows.len());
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
        let embedder_bg = active_embedder.clone();
        let computed = tokio::task::spawn_blocking(move || {
            let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
            embedder_bg.embed_batch(&refs)
        })
        .await
        .map_err(|e| DomainError::Database(format!("后台计算题目向量失败: {e}")))?;

        let dim = expected_dim as i64;
        let pairs: Vec<_> = stale_inputs.into_iter().zip(computed).collect();
        for chunk in pairs.chunks(EMBEDDING_UPSERT_CHUNK_SIZE) {
            let mut tx = pool
                .begin_with("BEGIN IMMEDIATE")
                .await
                .map_err(|e| DomainError::Database(format!("开启向量缓存写入事务失败: {e}")))?;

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
