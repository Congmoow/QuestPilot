use qp_domain::{
    AppError, ChangeEvent, DashboardStats, DbChangedBatch, DbHealthStatus, OperationLog,
    TypeDistribution,
};
use tauri::{State, ipc::Channel};

use crate::state::AppState;

use super::SnapshotResult;

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn stats_get_dashboard(state: State<'_, AppState>) -> Result<DashboardStats, AppError> {
    state.services().await.get_dashboard().await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn stats_get_operation_logs(
    state: State<'_, AppState>,
    limit: Option<u32>,
) -> Result<Vec<OperationLog>, AppError> {
    state.services().await.get_operation_logs(limit).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn stats_get_type_distribution(
    state: State<'_, AppState>,
    bank_id: Option<i64>,
) -> Result<Vec<TypeDistribution>, AppError> {
    state.services().await.get_type_distribution(bank_id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn db_health_status(state: State<'_, AppState>) -> Result<DbHealthStatus, AppError> {
    state.services().await.db_health().await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn db_list_changes_since(
    state: State<'_, AppState>,
    since_seq: i64,
    limit: Option<u32>,
) -> Result<Vec<ChangeEvent>, AppError> {
    state
        .services()
        .await
        .list_changes_since(since_seq, limit.unwrap_or(200))
        .await
}

/// 建立 SQLite 实时变更流订阅（先补齐 `sinceSeq` 之后的增量，再推送每次提交后的实时批次）。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, on_change), err)]
pub async fn db_subscribe_changes(
    state: State<'_, AppState>,
    since_seq: Option<i64>,
    on_change: Channel<DbChangedBatch>,
) -> Result<(), AppError> {
    let mut rx = state.subscribe_changes();
    let store_slot = state.store_slot();
    let secrets = state.secrets_handle();
    let initial_services =
        qp_app::AppServices::new(store_slot.read().await.clone(), secrets.clone());
    let mut last_sent_seq = since_seq.unwrap_or(0);

    if let Some(cursor) = since_seq {
        let missed = initial_services.list_changes_since(cursor, 500).await?;
        if let Some(latest_seq) = missed.last().map(|event| event.seq) {
            last_sent_seq = latest_seq;
            let _ = on_change.send(DbChangedBatch {
                latest_seq,
                events: missed,
            });
        }
    }

    tauri::async_runtime::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(batch) => {
                    let events: Vec<ChangeEvent> = batch
                        .events
                        .into_iter()
                        .filter(|event| event.seq > last_sent_seq)
                        .collect();
                    if let Some(latest_seq) = events.last().map(|event| event.seq) {
                        last_sent_seq = latest_seq;
                        if on_change
                            .send(DbChangedBatch { latest_seq, events })
                            .is_err()
                        {
                            break;
                        }
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    tracing::warn!(skipped, "实时变更流滞后，执行增量补齐");
                    let live_services =
                        qp_app::AppServices::new(store_slot.read().await.clone(), secrets.clone());
                    match live_services.list_changes_since(last_sent_seq, 500).await {
                        Ok(events) => {
                            if let Some(latest_seq) = events.last().map(|event| event.seq) {
                                last_sent_seq = latest_seq;
                                if on_change
                                    .send(DbChangedBatch { latest_seq, events })
                                    .is_err()
                                {
                                    break;
                                }
                            }
                        }
                        Err(err) => {
                            tracing::warn!(error = %err, "变更流增量补齐失败，结束订阅");
                            break;
                        }
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    Ok(())
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn db_create_snapshot(
    state: State<'_, AppState>,
    target_path: String,
) -> Result<SnapshotResult, AppError> {
    let authorized = state.verify_snapshot_target(&target_path)?;
    let path_str = authorized.to_string_lossy().to_string();
    state.services().await.create_snapshot(&path_str).await?;
    Ok(SnapshotResult {
        success: true,
        path: path_str,
    })
}
