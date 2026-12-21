use qp_domain::{
    AppError, ChangeEvent, DashboardStats, DbChangedBatch, DbHealthStatus, OperationLog,
    TypeDistribution,
};
use tauri::{State, ipc::Channel};

use crate::state::AppState;

use super::SnapshotResult;

pub(crate) async fn get_dashboard_with_state(state: &AppState) -> Result<DashboardStats, AppError> {
    state.services().await.get_dashboard().await
}

pub(crate) async fn get_operation_logs_with_state(
    state: &AppState,
    limit: Option<u32>,
) -> Result<Vec<OperationLog>, AppError> {
    state.services().await.get_operation_logs(limit).await
}

pub(crate) async fn get_type_distribution_with_state(
    state: &AppState,
    bank_id: Option<i64>,
) -> Result<Vec<TypeDistribution>, AppError> {
    state.services().await.get_type_distribution(bank_id).await
}

pub(crate) async fn db_health_status_with_state(
    state: &AppState,
) -> Result<DbHealthStatus, AppError> {
    state.services().await.db_health().await
}

pub(crate) async fn db_list_changes_since_with_state(
    state: &AppState,
    since_seq: i64,
    limit: Option<u32>,
) -> Result<Vec<ChangeEvent>, AppError> {
    state
        .services()
        .await
        .list_changes_since(since_seq, limit.unwrap_or(200))
        .await
}

pub(crate) async fn db_create_snapshot_with_state(
    state: &AppState,
    target_path: String,
) -> Result<SnapshotResult, AppError> {
    let safe_target = state.verify_snapshot_target(&target_path)?;
    let safe_str = safe_target.to_string_lossy().into_owned();
    state.services().await.create_snapshot(&safe_str).await?;
    Ok(SnapshotResult {
        success: true,
        path: safe_str,
    })
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn stats_get_dashboard(state: State<'_, AppState>) -> Result<DashboardStats, AppError> {
    get_dashboard_with_state(state.inner()).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn stats_get_operation_logs(
    state: State<'_, AppState>,
    limit: Option<u32>,
) -> Result<Vec<OperationLog>, AppError> {
    get_operation_logs_with_state(state.inner(), limit).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn stats_get_type_distribution(
    state: State<'_, AppState>,
    bank_id: Option<i64>,
) -> Result<Vec<TypeDistribution>, AppError> {
    get_type_distribution_with_state(state.inner(), bank_id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn db_health_status(state: State<'_, AppState>) -> Result<DbHealthStatus, AppError> {
    db_health_status_with_state(state.inner()).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn db_list_changes_since(
    state: State<'_, AppState>,
    since_seq: i64,
    limit: Option<u32>,
) -> Result<Vec<ChangeEvent>, AppError> {
    db_list_changes_since_with_state(state.inner(), since_seq, limit).await
}

async fn sync_changes_since(
    services: &qp_app::AppServices,
    cursor: i64,
    on_change: &Channel<DbChangedBatch>,
) -> Result<(i64, bool), AppError> {
    let (min_seq, latest_seq) = services.change_log_watermark().await?;
    if min_seq > 0 && cursor < min_seq {
        let ok = on_change
            .send(DbChangedBatch {
                latest_seq,
                events: Vec::new(),
                full_refresh: Some(true),
            })
            .is_ok();
        return Ok((latest_seq, ok));
    }

    let missed = services.list_changes_since(cursor, 500).await?;
    if let Some(batch_latest_seq) = missed.last().map(|event| event.seq) {
        let ok = on_change
            .send(DbChangedBatch {
                latest_seq: batch_latest_seq,
                events: missed,
                full_refresh: None,
            })
            .is_ok();
        return Ok((batch_latest_seq, ok));
    }

    Ok((cursor, true))
}

/// 建立 SQLite 实时变更流订阅（先补齐 `sinceSeq` 之后的增量，若游标早于裁剪水位则通知全量刷新，再推送每次提交后的实时批次）。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, on_change), err)]
pub async fn db_subscribe_changes(
    state: State<'_, AppState>,
    since_seq: Option<i64>,
    on_change: Channel<DbChangedBatch>,
) -> Result<(), AppError> {
    let mut rx = state.subscribe_changes();
    let services_provider = state.services_provider();
    let initial_services = services_provider().await;
    let mut last_sent_seq = since_seq.unwrap_or(0);

    if let Some(cursor) = since_seq {
        let (next_seq, alive) = sync_changes_since(&initial_services, cursor, &on_change).await?;
        last_sent_seq = next_seq;
        if !alive {
            return Ok(());
        }
    }

    tauri::async_runtime::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(batch) => {
                    if batch.full_refresh == Some(true) {
                        last_sent_seq = last_sent_seq.max(batch.latest_seq);
                        if on_change.send(batch).is_err() {
                            break;
                        }
                        continue;
                    }
                    let events: Vec<ChangeEvent> = batch
                        .events
                        .into_iter()
                        .filter(|event| event.seq > last_sent_seq)
                        .collect();
                    if let Some(latest_seq) = events.last().map(|event| event.seq) {
                        last_sent_seq = latest_seq;
                        if on_change
                            .send(DbChangedBatch {
                                latest_seq,
                                events,
                                full_refresh: None,
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    tracing::warn!(skipped, "实时变更流滞后，执行增量补齐");
                    let live_services = services_provider().await;
                    match sync_changes_since(&live_services, last_sent_seq, &on_change).await {
                        Ok((next_seq, alive)) => {
                            last_sent_seq = next_seq;
                            if !alive {
                                break;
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
    db_create_snapshot_with_state(state.inner(), target_path).await
}
