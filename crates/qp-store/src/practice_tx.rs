//! 练习作答事务与知识点掌握度持久化。

use std::collections::HashMap;

use qp_domain::{
    BKT_INITIAL_MASTERY, ChangeEvent, DomainError, ReviewState, WrongBookPolicy,
    apply_practice_outcome, attempt_is_recall, update_bkt_mastery,
};
use sqlx::Row;

use crate::change_log::record_change_tx;
use crate::rows::parse_card_state;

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

pub(crate) struct ReviewPersistence<'a> {
    pub question_id: i64,
    pub bank_id: i64,
    pub state: &'a ReviewState,
    pub in_wrong_book: bool,
    pub added_at: &'a str,
    pub last_wrong_at: &'a str,
    pub is_correct: bool,
    pub now: &'a str,
}

pub(crate) struct ReviewSnapshot {
    pub in_wrong_book: bool,
    pub added_at: String,
    pub last_wrong_at: String,
    pub state: Option<ReviewState>,
}

/// 读取复习行并统一投影为领域状态，供练习结算与 FSRS 评分共用。
pub(crate) async fn load_review_snapshot_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    question_id: i64,
    now: &str,
) -> Result<ReviewSnapshot, DomainError> {
    let row = sqlx::query(
        "SELECT stability, difficulty, lapses, reps, consecutive_correct, state,
                in_wrong_book, added_to_wrong_book_at, last_wrong_at, due_at, last_review_at
         FROM review_states WHERE question_id = ?1",
    )
    .bind(question_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|e| DomainError::Database(e.to_string()))?;

    let in_wrong_book = row
        .as_ref()
        .is_some_and(|item| item.get::<i64, _>("in_wrong_book") == 1);
    let added_at = row.as_ref().map_or_else(
        || now.to_string(),
        |item| item.get::<String, _>("added_to_wrong_book_at"),
    );
    let last_wrong_at = row.as_ref().map_or_else(
        || now.to_string(),
        |item| item.get::<String, _>("last_wrong_at"),
    );
    let state = row.map(|item| ReviewState {
        question_id,
        stability: item.get("stability"),
        difficulty: item.get("difficulty"),
        lapses: item.get("lapses"),
        reps: item.get("reps"),
        consecutive_correct: item.get("consecutive_correct"),
        state: parse_card_state(&item.get::<String, _>("state")),
        due_at: item.get("due_at"),
        last_review_at: item.get("last_review_at"),
    });
    Ok(ReviewSnapshot {
        in_wrong_book,
        added_at,
        last_wrong_at,
        state,
    })
}

/// 统一写入 FSRS/错题本行，避免练习结算与复习评分维护两套 SQL。
pub(crate) async fn persist_review_state_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    input: ReviewPersistence<'_>,
) -> Result<Vec<ChangeEvent>, DomainError> {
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
    .bind(input.question_id)
    .bind(input.bank_id)
    .bind(input.state.stability)
    .bind(input.state.difficulty)
    .bind(input.state.lapses)
    .bind(input.state.reps)
    .bind(input.state.consecutive_correct)
    .bind(input.state.state.as_str())
    .bind(i64::from(input.in_wrong_book))
    .bind(input.added_at)
    .bind(input.last_wrong_at)
    .bind(&input.state.due_at)
    .bind(&input.state.last_review_at)
    .execute(&mut **tx)
    .await
    .map_err(|e| DomainError::Database(format!("更新复习状态失败: {e}")))?;

    let mut changes =
        vec![record_change_tx(tx, "review_states", input.question_id, "update").await?];
    changes.extend(
        update_bkt_for_question_tx(tx, input.question_id, input.is_correct, input.now).await?,
    );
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

    let previous = load_review_snapshot_tx(tx, question_id, now).await?;

    let next = apply_practice_outcome(previous.state, question_id, is_correct, now);
    let next_in_wrong_book = WrongBookPolicy::next_in_wrong_book(
        previous.in_wrong_book,
        is_correct,
        next.consecutive_correct.max(0) as u32,
        safe_threshold,
    );
    let timestamps = WrongBookPolicy::next_timestamps(
        previous.in_wrong_book,
        &previous.added_at,
        &previous.last_wrong_at,
        is_correct,
        now,
    );

    persist_review_state_tx(
        tx,
        ReviewPersistence {
            question_id,
            bank_id,
            state: &next,
            in_wrong_book: next_in_wrong_book,
            added_at: &timestamps.added_at,
            last_wrong_at: &timestamps.last_wrong_at,
            is_correct,
            now,
        },
    )
    .await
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
        "SELECT qkp.kp_id, a.grade, a.answer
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
        let answer: String = row.get("answer");
        let is_correct = attempt_is_recall(&grade, &answer);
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
