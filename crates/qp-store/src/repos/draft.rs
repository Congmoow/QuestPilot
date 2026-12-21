use async_trait::async_trait;
use qp_app::DraftPort;
use qp_domain::DomainError;
use serde_json::Value;
use sqlx::{Row, SqlitePool};

pub struct DraftRepo {
    pool: SqlitePool,
}

impl DraftRepo {
    pub(crate) fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl DraftPort for DraftRepo {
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
