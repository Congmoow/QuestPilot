use async_trait::async_trait;
use qp_app::BankPort;
use qp_domain::{DbChangedBatch, DomainError, QuestionBank};
use sqlx::SqlitePool;
use tokio::sync::broadcast;

use crate::change_log::{add_operation_log_tx, publish_changes, record_change_tx};
use crate::rows::map_bank_row;

pub struct BankRepo {
    pool: SqlitePool,
    change_tx: broadcast::Sender<DbChangedBatch>,
}

impl BankRepo {
    pub(crate) fn new(pool: SqlitePool, change_tx: broadcast::Sender<DbChangedBatch>) -> Self {
        Self { pool, change_tx }
    }
}

#[async_trait]
impl BankPort for BankRepo {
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
        publish_changes(&self.change_tx, vec![change]);

        self.find_by_id(id)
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
        publish_changes(&self.change_tx, changes);

        self.find_by_id(id).await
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
        publish_changes(&self.change_tx, vec![change]);
        Ok(())
    }
}
