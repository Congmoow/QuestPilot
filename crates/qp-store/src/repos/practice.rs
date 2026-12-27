use std::collections::{BTreeMap, HashSet};

use async_trait::async_trait;
use qp_app::PracticePort;
use qp_domain::{
    DbChangedBatch, DomainError, ErrorCode, PracticeFinishInput, PracticeRecord,
    PracticeRecordInput, PracticeStats, WrongBookPolicy,
};
use sqlx::{Row, SqlitePool};
use tokio::sync::broadcast;

use crate::change_log::{add_operation_log_tx, publish_changes, record_change_tx};
use crate::practice_tx::apply_practice_attempt_tx;
use crate::rows::bank_exists;

pub struct PracticeRepo {
    pool: SqlitePool,
    change_tx: broadcast::Sender<DbChangedBatch>,
}

impl PracticeRepo {
    pub(crate) fn new(pool: SqlitePool, change_tx: broadcast::Sender<DbChangedBatch>) -> Self {
        Self { pool, change_tx }
    }
}

#[async_trait]
impl PracticePort for PracticeRepo {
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
        publish_changes(&self.change_tx, vec![change]);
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
        let safe_threshold = WrongBookPolicy::normalize_threshold(threshold.max(0) as u32);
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
        publish_changes(&self.change_tx, changes);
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
