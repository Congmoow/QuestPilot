//! SQLite 变更日志与提交广播。

use qp_domain::{ChangeEvent, DbChangedBatch, DomainError};
use sqlx::Row;
use tokio::sync::broadcast;

pub(crate) fn publish_changes(
    change_tx: &broadcast::Sender<DbChangedBatch>,
    events: Vec<ChangeEvent>,
) {
    if let Some(latest_seq) = events.last().map(|event| event.seq) {
        let _ = change_tx.send(DbChangedBatch {
            latest_seq,
            events,
            full_refresh: None,
        });
    }
}
pub(crate) async fn record_change_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    table_name: &str,
    pk: i64,
    op: &str,
) -> Result<ChangeEvent, DomainError> {
    let row = sqlx::query(
        "INSERT INTO change_log (table_name, pk, op, created_at)
         VALUES (?1, ?2, ?3, datetime('now'))
         RETURNING seq, table_name, pk, op, created_at",
    )
    .bind(table_name)
    .bind(pk)
    .bind(op)
    .fetch_one(&mut **tx)
    .await
    .map_err(|e| DomainError::Database(format!("写入变更日志失败: {e}")))?;

    Ok(ChangeEvent {
        seq: row.get("seq"),
        table_name: row.get("table_name"),
        pk: row.get("pk"),
        op: row.get("op"),
        created_at: row.get("created_at"),
    })
}

pub(crate) async fn add_operation_log_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    action: &str,
    detail: &str,
) -> Result<(), DomainError> {
    sqlx::query(
        "INSERT INTO operation_logs (action, detail, created_at)
         VALUES (?1, ?2, datetime('now'))",
    )
    .bind(action)
    .bind(detail)
    .execute(&mut **tx)
    .await
    .map_err(|e| DomainError::Database(format!("写入操作日志失败: {e}")))?;
    Ok(())
}
