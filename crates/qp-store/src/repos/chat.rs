use async_trait::async_trait;
use qp_app::ChatHistoryPort;
use qp_domain::{ChatHistory, DbChangedBatch, DomainError};
use serde_json::Value;
use sqlx::SqlitePool;
use tokio::sync::broadcast;

use crate::change_log::{publish_changes, record_change_tx};
use crate::rows::map_chat_row;

pub struct ChatRepo {
    pool: SqlitePool,
    change_tx: broadcast::Sender<DbChangedBatch>,
}

impl ChatRepo {
    pub(crate) fn new(pool: SqlitePool, change_tx: broadcast::Sender<DbChangedBatch>) -> Self {
        Self { pool, change_tx }
    }
}

#[async_trait]
impl ChatHistoryPort for ChatRepo {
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
        publish_changes(&self.change_tx, vec![change]);
        self.find_by_id(id)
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
        publish_changes(&self.change_tx, changes);
        self.find_by_id(id).await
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
        publish_changes(&self.change_tx, vec![change]);
        Ok(())
    }
}
