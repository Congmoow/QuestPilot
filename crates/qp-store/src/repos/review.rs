use std::collections::HashMap;

use async_trait::async_trait;
use qp_app::ReviewPort;
use qp_domain::{
    DbChangedBatch, DomainError, DueReviewItem, ErrorCode, FsrsForecastDay, FsrsOptimizationSample,
    FsrsParameters, FsrsRating, FsrsReviewOutcome, ReviewState, WrongBookPolicy,
    add_days_to_sqlite_utc, elapsed_days_between_utc, fsrs_retrievability, schedule_fsrs_review,
};
use serde_json::{Value, json};
use sqlx::{Row, SqlitePool};
use tokio::sync::broadcast;

use crate::tx::{
    map_question_row, parse_card_state, publish_changes, record_change_tx,
    update_bkt_for_question_tx,
};

pub struct ReviewRepo {
    pool: SqlitePool,
    change_tx: broadcast::Sender<DbChangedBatch>,
}

impl ReviewRepo {
    pub(crate) fn new(pool: SqlitePool, change_tx: broadcast::Sender<DbChangedBatch>) -> Self {
        Self { pool, change_tx }
    }
}

#[async_trait]
impl ReviewPort for ReviewRepo {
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
        wrong_book_threshold: u32,
    ) -> Result<FsrsReviewOutcome, DomainError> {
        let threshold = WrongBookPolicy::normalize_threshold(wrong_book_threshold);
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
        let next_in_wrong_book = i64::from(WrongBookPolicy::next_in_wrong_book(
            prev_in_wrong_book,
            is_recall,
            outcome.state.consecutive_correct.max(0) as u32,
            threshold,
        ));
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
        publish_changes(&self.change_tx, changes);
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
