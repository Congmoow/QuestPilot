//! Tauri 事件、IPC 订阅通道和浏览器 SSE 共用的数据库变更分发。

use qp_app::{AppServices, ServicesProvider};
use qp_domain::{AppError, DbChangedBatch};
use tokio::sync::broadcast;

use crate::state::AppState;

const PAGE_SIZE: u32 = 500;

fn full_refresh(latest_seq: i64) -> DbChangedBatch {
    DbChangedBatch {
        latest_seq,
        events: Vec::new(),
        full_refresh: Some(true),
    }
}

/// 固定本轮回放的终点，避免持续写入时无法切回已订阅的实时广播。
pub(crate) async fn replay<F: Future<Output = bool>>(
    services: &AppServices,
    mut cursor: i64,
    mut send: impl FnMut(DbChangedBatch) -> F,
) -> Result<(i64, bool), AppError> {
    let (min_seq, latest) = services.change_log_watermark().await?;
    if cursor < min_seq || cursor > latest {
        return Ok((latest, send(full_refresh(latest)).await));
    }
    while cursor < latest {
        let mut events = services.list_changes_since(cursor, PAGE_SIZE).await?;
        events.retain(|event| event.seq <= latest);
        // 读取水位后可能恰逢日志裁剪。缺页时不能把后面的序号误当成已送达。
        let Some(last) = events
            .last()
            .filter(|event| event.seq - cursor == events.len() as i64)
        else {
            let (_, current) = services.change_log_watermark().await?;
            return Ok((current, send(full_refresh(current)).await));
        };
        cursor = last.seq;
        if !send(DbChangedBatch {
            latest_seq: cursor,
            events,
            full_refresh: None,
        })
        .await
        {
            return Ok((cursor, false));
        }
    }
    Ok((cursor, true))
}

pub(crate) struct ChangeFeed {
    receiver: broadcast::Receiver<DbChangedBatch>,
    services: ServicesProvider,
}

impl ChangeFeed {
    pub(crate) fn subscribe(state: &AppState) -> Self {
        Self {
            receiver: state.subscribe_changes(),
            services: state.services_provider(),
        }
    }

    /// SSE 已建立后异步补发，再切换到实时接收，以免回放超过有界队列容量时互相等待。
    #[cfg(feature = "dev-bridge")]
    pub(crate) async fn resume<F: Future<Output = bool>>(
        self,
        mut cursor: Option<i64>,
        mut send: impl FnMut(DbChangedBatch) -> F,
    ) {
        if cursor.is_some() && !self.recover(&mut cursor, &mut send).await {
            return;
        }
        self.forward(cursor, send).await;
    }

    /// 带游标的订阅按日志序号补齐和去重。只监听实时事件的窗口在积压时整体失效缓存。
    pub(crate) async fn forward<F: Future<Output = bool>>(
        mut self,
        mut cursor: Option<i64>,
        mut send: impl FnMut(DbChangedBatch) -> F,
    ) {
        loop {
            match self.receiver.recv().await {
                Ok(batch) if batch.full_refresh == Some(true) => {
                    // 换库后序号可能回退，此时不能沿用旧库的最大值。
                    cursor = cursor.map(|_| batch.latest_seq);
                    if !send(batch).await {
                        return;
                    }
                    continue;
                }
                Ok(mut batch) => {
                    if let Some(position) = cursor {
                        batch.events.retain(|event| event.seq > position);
                        let Some(first) = batch.events.first() else {
                            continue;
                        };
                        if first.seq == position.saturating_add(1) {
                            cursor = Some(batch.latest_seq);
                        } else {
                            // 不同事务提交后的广播可能乱序，按日志恢复完整顺序。
                            if !self.recover(&mut cursor, &mut send).await {
                                return;
                            }
                            continue;
                        }
                    }
                    if !send(batch).await {
                        return;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                    tracing::warn!(skipped, "实时变更流积压，恢复订阅");
                    if !self.recover(&mut cursor, &mut send).await {
                        return;
                    }
                }
                Err(broadcast::error::RecvError::Closed) => return,
            }
        }
    }

    async fn recover<F: Future<Output = bool>>(
        &self,
        cursor: &mut Option<i64>,
        send: &mut impl FnMut(DbChangedBatch) -> F,
    ) -> bool {
        let services = (self.services)().await;
        if let Some(position) = *cursor {
            match replay(&services, position, &mut *send).await {
                Ok((next, alive)) => {
                    *cursor = Some(next);
                    return alive;
                }
                Err(err) => tracing::warn!(error = %err, "增量回放失败，通知全量刷新"),
            }
        }
        let latest = match services.change_log_watermark().await {
            Ok((_, latest)) => latest,
            Err(err) => {
                tracing::warn!(error = %err, "读取变更日志水位失败，重置订阅游标");
                0
            }
        };
        *cursor = cursor.map(|_| latest);
        send(full_refresh(latest)).await
    }
}

#[cfg(test)]
mod tests {
    use std::future::ready;

    use super::*;

    #[tokio::test]
    async fn lag_replays_known_cursors_and_invalidates_event_only_clients() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::initialize(dir.path().join("lag.db"), &[])
            .await
            .unwrap();
        let services = state.services().await;
        let (_, start) = services.change_log_watermark().await.unwrap();
        let mut source = state.subscribe_changes();
        services.set_theme("light".into()).await.unwrap();
        services.set_theme("dark".into()).await.unwrap();
        let first = source.recv().await.unwrap();
        let second = source.recv().await.unwrap();
        let latest = second.latest_seq;
        let (tx, receiver) = broadcast::channel(1);
        let live = ChangeFeed {
            receiver: tx.subscribe(),
            services: state.services_provider(),
        };
        let resumed = ChangeFeed {
            receiver,
            services: state.services_provider(),
        };
        tx.send(first).unwrap();
        tx.send(second).unwrap();
        drop(tx);

        let mut batches = Vec::new();
        live.forward(None, |batch| {
            batches.push(batch);
            ready(false)
        })
        .await;
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].full_refresh, Some(true));
        assert_eq!(batches[0].latest_seq, latest);

        let mut seqs = Vec::new();
        resumed
            .forward(Some(start), |batch| {
                assert!(batch.full_refresh.is_none());
                seqs.extend(batch.events.into_iter().map(|event| event.seq));
                ready(true)
            })
            .await;
        assert_eq!(seqs, [start + 1, start + 2]);
    }

    #[tokio::test]
    async fn a_lower_refresh_watermark_resets_an_existing_subscription() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::initialize(dir.path().join("refresh.db"), &[])
            .await
            .unwrap();
        let (_, start) = state.services().await.change_log_watermark().await.unwrap();
        let mut source = state.subscribe_changes();
        state
            .services()
            .await
            .set_theme("dark".into())
            .await
            .unwrap();
        let (tx, receiver) = broadcast::channel(4);
        tx.send(full_refresh(start)).unwrap();
        tx.send(source.recv().await.unwrap()).unwrap();
        drop(tx);
        let feed = ChangeFeed {
            receiver,
            services: state.services_provider(),
        };
        let mut delivered = Vec::new();
        feed.forward(Some(start + 99), |batch| {
            delivered.push((batch.latest_seq, batch.full_refresh));
            ready(true)
        })
        .await;
        assert_eq!(delivered, [(start, Some(true)), (start + 1, None)]);
    }
}
