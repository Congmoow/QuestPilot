use std::path::Path;

use async_trait::async_trait;
use qp_app::MaintenancePort;
use qp_domain::{ChangeEvent, DbHealthStatus, DomainError};
use sqlx::{Row, SqlitePool};

use crate::upgrade::vacuum_snapshot;

pub struct MaintenanceRepo {
    pool: SqlitePool,
    health: DbHealthStatus,
}

impl MaintenanceRepo {
    pub(crate) fn new(pool: SqlitePool, health: DbHealthStatus) -> Self {
        Self { pool, health }
    }
}

#[async_trait]
impl MaintenancePort for MaintenanceRepo {
    async fn health_status(&self) -> Result<DbHealthStatus, DomainError> {
        Ok(self.health.clone())
    }

    async fn change_log_watermark(&self) -> Result<(i64, i64), DomainError> {
        let min_seq: i64 = sqlx::query_scalar(
            "SELECT COALESCE((SELECT min_seq FROM change_log_meta WHERE id = 1), 0)",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("读取变更日志水位失败: {e}")))?;
        let latest_seq: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(seq), 0) FROM change_log")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("读取最新变更序号失败: {e}")))?;
        Ok((min_seq, latest_seq.max(min_seq)))
    }

    async fn list_changes_since(
        &self,
        since_seq: i64,
        limit: u32,
    ) -> Result<Vec<ChangeEvent>, DomainError> {
        let safe_limit = i64::from(limit.clamp(1, 5000));
        let rows = sqlx::query(
            "SELECT seq, table_name, pk, op, created_at
             FROM change_log
             WHERE seq > ?1
             ORDER BY seq ASC
             LIMIT ?2",
        )
        .bind(since_seq)
        .bind(safe_limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("读取变更流失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| ChangeEvent {
                seq: r.get("seq"),
                table_name: r.get("table_name"),
                pk: r.get("pk"),
                op: r.get("op"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    async fn create_snapshot(&self, target_path: &str) -> Result<(), DomainError> {
        vacuum_snapshot(&self.pool, Path::new(target_path)).await
    }
}
