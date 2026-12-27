use qp_domain::{
    AppError, ChangeEvent, DailyActivityPoint, DashboardStats, DbChangedBatch, DbHealthStatus,
    OperationLog, TypeDistribution,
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
    crate::change_feed::replay(services, cursor, |batch| {
        std::future::ready(on_change.send(batch).is_ok())
    })
    .await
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
    // 在读取日志水位之前先订阅，回放期间到达的提交由实时通道去重接续。
    let feed = crate::change_feed::ChangeFeed::subscribe(&state);
    let cursor = if let Some(cursor) = since_seq {
        let (next, alive) = sync_changes_since(&state.services().await, cursor, &on_change).await?;
        if !alive {
            return Ok(());
        }
        Some(next)
    } else {
        None
    };
    tauri::async_runtime::spawn(async move {
        feed.forward(cursor, |batch| {
            std::future::ready(on_change.send(batch).is_ok())
        })
        .await;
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

pub(crate) async fn get_activity_heatmap_with_state(
    state: &AppState,
    days: Option<u32>,
) -> Result<Vec<DailyActivityPoint>, AppError> {
    state.services().await.get_activity_heatmap(days).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn stats_get_activity_heatmap(
    state: State<'_, AppState>,
    days: Option<u32>,
) -> Result<Vec<DailyActivityPoint>, AppError> {
    get_activity_heatmap_with_state(state.inner(), days).await
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use qp_domain::{CreateQuestionBankInput, CreateQuestionInput};
    use tauri::ipc::InvokeResponseBody;

    use super::*;

    fn capture_batches() -> (Channel<DbChangedBatch>, Arc<Mutex<Vec<DbChangedBatch>>>) {
        let batches = Arc::new(Mutex::new(Vec::new()));
        let sink = batches.clone();
        let channel = Channel::new(move |body| {
            let InvokeResponseBody::Json(json) = body else {
                panic!("变更通道必须输出 JSON");
            };
            sink.lock()
                .unwrap()
                .push(serde_json::from_str(&json).unwrap());
            Ok(())
        });
        (channel, batches)
    }

    #[tokio::test]
    async fn replay_reaches_the_watermark_across_multiple_pages() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::initialize(dir.path().join("replay.db"), &[])
            .await
            .unwrap();
        let services = state.services().await;
        let bank = services
            .create_bank(CreateQuestionBankInput {
                name: "变更回放测试".into(),
                description: None,
            })
            .await
            .unwrap();
        let (_, start) = services.change_log_watermark().await.unwrap();
        let questions = (0..507)
            .map(|i| CreateQuestionInput {
                r#type: "boolean".into(),
                content: format!("判断题 {i}"),
                options: None,
                answer: "正确".into(),
                analysis: None,
            })
            .collect();
        let imported = services.import_questions(bank.id, questions).await.unwrap();
        assert_eq!(imported.success, 507);
        let (_, latest) = services.change_log_watermark().await.unwrap();
        let (channel, batches) = capture_batches();
        let result = sync_changes_since(&services, start, &channel)
            .await
            .unwrap();
        assert_eq!(result, (latest, true));
        let batches = batches.lock().unwrap();
        let seqs: Vec<_> = batches
            .iter()
            .flat_map(|batch| batch.events.iter().map(|e| e.seq))
            .collect();
        assert_eq!(seqs, (start + 1..=latest).collect::<Vec<_>>());
        assert!(
            batches
                .iter()
                .all(|batch| batch.events.len() <= 500 && batch.full_refresh.is_none())
        );
    }

    #[tokio::test]
    async fn cursor_ahead_of_replaced_database_requests_a_full_refresh() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::initialize(dir.path().join("new.db"), &[])
            .await
            .unwrap();
        let services = state.services().await;
        let (_, latest) = services.change_log_watermark().await.unwrap();
        let (channel, batches) = capture_batches();
        let result = sync_changes_since(&services, latest + 10, &channel)
            .await
            .unwrap();
        assert_eq!(result, (latest, true));
        let batches = batches.lock().unwrap();
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].full_refresh, Some(true));
        assert_eq!(batches[0].latest_seq, latest);
        assert!(batches[0].events.is_empty());
    }
}
