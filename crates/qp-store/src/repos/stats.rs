use std::collections::BTreeMap;

use async_trait::async_trait;
use qp_app::StatsPort;
use qp_domain::{DailyActivityPoint, DashboardStats, DomainError, OperationLog, TypeDistribution};
use sqlx::{Row, SqlitePool};

pub struct StatsRepo {
    pool: SqlitePool,
}

impl StatsRepo {
    pub(crate) fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl StatsPort for StatsRepo {
    async fn get_dashboard(&self) -> Result<DashboardStats, DomainError> {
        let total_questions: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM questions WHERE deleted_at IS NULL")
                .fetch_one(&self.pool)
                .await
                .map_err(|e| DomainError::Database(format!("统计总题数失败: {e}")))?;
        let today_questions: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM questions WHERE deleted_at IS NULL AND created_at >= datetime('now', '-1 days')",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("统计今日新增失败: {e}")))?;
        let week_questions: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM questions WHERE deleted_at IS NULL AND created_at >= datetime('now', '-7 days')",
        )
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("统计本周新增失败: {e}")))?;
        let type_distribution = self.get_type_distribution(None).await?;

        Ok(DashboardStats {
            total_questions,
            today_questions,
            week_questions,
            type_distribution,
        })
    }

    async fn get_operation_logs(
        &self,
        limit: Option<u32>,
    ) -> Result<Vec<OperationLog>, DomainError> {
        let safe_limit = i64::from(limit.unwrap_or(10).clamp(1, 1000));
        let rows = sqlx::query(
            "SELECT id, action, COALESCE(detail, '') AS detail, created_at
             FROM operation_logs
             ORDER BY created_at DESC, id DESC
             LIMIT ?1",
        )
        .bind(safe_limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("查询操作日志失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|row| OperationLog {
                id: row.get("id"),
                action: row.get("action"),
                detail: row.get("detail"),
                created_at: row.get("created_at"),
            })
            .collect())
    }

    async fn get_type_distribution(
        &self,
        bank_id: Option<i64>,
    ) -> Result<Vec<TypeDistribution>, DomainError> {
        let rows = if let Some(bid) = bank_id.filter(|v| *v > 0) {
            sqlx::query(
                "SELECT kind AS qtype, COUNT(*) AS count
                 FROM questions
                 WHERE bank_id = ?1 AND deleted_at IS NULL
                 GROUP BY kind",
            )
            .bind(bid)
            .fetch_all(&self.pool)
            .await
        } else {
            sqlx::query(
                "SELECT kind AS qtype, COUNT(*) AS count
                 FROM questions
                 WHERE deleted_at IS NULL
                 GROUP BY kind",
            )
            .fetch_all(&self.pool)
            .await
        }
        .map_err(|e| DomainError::Database(format!("统计题型分布失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| TypeDistribution {
                r#type: r.get("qtype"),
                count: r.get("count"),
            })
            .collect())
    }

    async fn get_activity_heatmap(
        &self,
        days: u32,
    ) -> Result<Vec<DailyActivityPoint>, DomainError> {
        let safe_days = i64::from(days.clamp(7, 365));
        let modifier = format!("-{safe_days} days");

        let attempt_rows = sqlx::query(
            "SELECT substr(answered_at, 1, 10) AS day,
                    COUNT(*) AS attempt_count,
                    SUM(CASE WHEN grade = 'correct' THEN 1 ELSE 0 END) AS correct_count
             FROM attempts
             WHERE answered_at >= datetime('now', ?1)
             GROUP BY substr(answered_at, 1, 10)
             ORDER BY day ASC",
        )
        .bind(&modifier)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("查询作答活动热力图失败: {e}")))?;

        let mut daily: BTreeMap<String, (i64, i64)> = BTreeMap::new();
        for row in attempt_rows {
            let day: String = row.get("day");
            let attempt_count: i64 = row.get("attempt_count");
            let correct_count: i64 = row.get::<Option<i64>, _>("correct_count").unwrap_or(0);
            daily.insert(day, (attempt_count, correct_count));
        }

        let session_rows = sqlx::query(
            "SELECT substr(finished_at, 1, 10) AS day,
                    SUM(total) AS total_count,
                    SUM(correct) AS correct_count
             FROM practice_sessions
             WHERE finished_at >= datetime('now', ?1)
             GROUP BY substr(finished_at, 1, 10)
             ORDER BY day ASC",
        )
        .bind(&modifier)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("查询练习会话热力图失败: {e}")))?;

        for row in session_rows {
            let day: String = row.get("day");
            let total_count: i64 = row.get::<Option<i64>, _>("total_count").unwrap_or(0);
            let correct_count: i64 = row.get::<Option<i64>, _>("correct_count").unwrap_or(0);
            daily
                .entry(day)
                .and_modify(|existing| {
                    if total_count > existing.0 {
                        *existing = (total_count, correct_count);
                    }
                })
                .or_insert((total_count, correct_count));
        }

        Ok(daily
            .into_iter()
            .map(
                |(date, (attempt_count, correct_count))| DailyActivityPoint {
                    date,
                    attempt_count,
                    correct_count,
                },
            )
            .collect())
    }
}
