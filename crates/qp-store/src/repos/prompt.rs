use async_trait::async_trait;
use qp_app::PromptPort;
use qp_domain::{DbChangedBatch, DomainError, ErrorCode, Prompt};
use sqlx::SqlitePool;
use tokio::sync::broadcast;

use crate::change_log::{add_operation_log_tx, publish_changes, record_change_tx};
use crate::rows::map_prompt_row;

pub struct PromptRepo {
    pool: SqlitePool,
    change_tx: broadcast::Sender<DbChangedBatch>,
}

impl PromptRepo {
    pub(crate) fn new(pool: SqlitePool, change_tx: broadcast::Sender<DbChangedBatch>) -> Self {
        Self { pool, change_tx }
    }
}

#[async_trait]
impl PromptPort for PromptRepo {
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
        publish_changes(&self.change_tx, vec![change]);
        self.find_by_id(id)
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
        publish_changes(&self.change_tx, changes);
        self.find_by_id(id).await
    }

    async fn delete(&self, id: i64) -> Result<(), DomainError> {
        let Some(prompt) = self.find_by_id(id).await? else {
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
        publish_changes(&self.change_tx, vec![change]);
        Ok(())
    }
}
