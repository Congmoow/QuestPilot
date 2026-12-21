use async_trait::async_trait;
use qp_app::SettingsPort;
use qp_domain::{DbChangedBatch, DomainError};
use sqlx::SqlitePool;
use tokio::sync::broadcast;

use crate::tx::{publish_changes, record_change_tx};

pub struct SettingsRepo {
    pool: SqlitePool,
    change_tx: broadcast::Sender<DbChangedBatch>,
}

impl SettingsRepo {
    pub(crate) fn new(pool: SqlitePool, change_tx: broadcast::Sender<DbChangedBatch>) -> Self {
        Self { pool, change_tx }
    }
}

#[async_trait]
impl SettingsPort for SettingsRepo {
    async fn get_setting(&self, key: &str) -> Result<Option<String>, DomainError> {
        sqlx::query_scalar("SELECT value FROM settings WHERE key = ?1")
            .bind(key)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("读取设置 {key} 失败: {e}")))
    }

    async fn set_setting(&self, key: &str, value: &str) -> Result<(), DomainError> {
        self.apply_settings_batch(&[(key, value)], &[]).await
    }

    async fn delete_setting(&self, key: &str) -> Result<(), DomainError> {
        sqlx::query("DELETE FROM settings WHERE key = ?1")
            .bind(key)
            .execute(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("删除设置 {key} 失败: {e}")))?;
        Ok(())
    }

    async fn apply_settings_batch(
        &self,
        upserts: &[(&str, &str)],
        deletes: &[&str],
    ) -> Result<(), DomainError> {
        if upserts.is_empty() && deletes.is_empty() {
            return Ok(());
        }
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启批量保存设置事务失败: {e}")))?;

        for &(key, value) in upserts {
            sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)")
                .bind(key)
                .bind(value)
                .execute(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(format!("保存设置 {key} 失败: {e}")))?;
        }

        for &key in deletes {
            sqlx::query("DELETE FROM settings WHERE key = ?1")
                .bind(key)
                .execute(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(format!("删除设置 {key} 失败: {e}")))?;
        }

        let change = record_change_tx(&mut tx, "settings", 0, "update").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交批量保存设置事务失败: {e}")))?;
        publish_changes(&self.change_tx, vec![change]);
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
