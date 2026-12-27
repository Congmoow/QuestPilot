use async_trait::async_trait;
use qp_app::WrongBookPort;
use qp_domain::{
    DbChangedBatch, DomainError, Question, WrongBookCount, WrongBookItem, WrongBookPolicy,
    WrongBookPracticeResult,
};
use sqlx::{Row, SqlitePool};
use tokio::sync::broadcast;

use crate::change_log::{publish_changes, record_change_tx};
use crate::practice_tx::apply_practice_attempt_tx;
use crate::rows::map_question_row;

pub struct WrongBookRepo {
    pool: SqlitePool,
    change_tx: broadcast::Sender<DbChangedBatch>,
}

impl WrongBookRepo {
    pub(crate) fn new(pool: SqlitePool, change_tx: broadcast::Sender<DbChangedBatch>) -> Self {
        Self { pool, change_tx }
    }
}

#[async_trait]
impl WrongBookPort for WrongBookRepo {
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
        let safe_threshold = WrongBookPolicy::normalize_threshold(threshold.max(0) as u32);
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
        publish_changes(&self.change_tx, changes);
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
        publish_changes(&self.change_tx, vec![change]);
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
        publish_changes(&self.change_tx, vec![change]);
        Ok(())
    }
}
