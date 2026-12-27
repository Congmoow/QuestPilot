//! 宿主级运行时协作服务（更新会话、AI 代理取消表、语义模型下载取消控制器）。
//!
//! 从 `AppState` 与 `commands::updater` 中抽离出来，消除 `state.rs -> commands/updater.rs`
//! 的反向依赖并保持 `AppState` 聚焦于数据库与端口生命周期。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::oneshot;

/// 经过 GitHub API 与 SHA-256 校验后的待安装更新版本元数据。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedUpdateRelease {
    pub version: String,
    pub asset_url: String,
    pub asset_name: String,
    pub asset_size: Option<u64>,
    pub expected_sha256: String,
}

/// 更新检查会话状态：仅允许安装最近一次已校验通过的更新包元数据。
#[derive(Clone, Default)]
pub struct UpdateSession {
    inner: Arc<Mutex<Option<VerifiedUpdateRelease>>>,
}

impl UpdateSession {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&self, verified: Option<VerifiedUpdateRelease>) {
        if let Ok(mut slot) = self.inner.lock() {
            *slot = verified;
        }
    }

    pub fn get(&self) -> Option<VerifiedUpdateRelease> {
        self.inner.lock().ok().and_then(|slot| slot.clone())
    }
}

/// 正在进行中的 AI 流式代理请求取消句柄注册表。
#[derive(Clone, Default)]
pub struct ProxyAbortRegistry {
    inner: Arc<Mutex<HashMap<String, oneshot::Sender<()>>>>,
}

impl ProxyAbortRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&self, request_id: String) -> oneshot::Receiver<()> {
        let (tx, rx) = oneshot::channel();
        if let Ok(mut map) = self.inner.lock()
            && let Some(prev) = map.insert(request_id, tx)
        {
            let _ = prev.send(());
        }
        rx
    }

    pub fn unregister(&self, request_id: &str) {
        // 接收端由请求持有并先于清理守卫释放。同名的新请求仍持有接收端，不能被旧请求误删。
        if let Ok(mut map) = self.inner.lock()
            && map.get(request_id).is_some_and(oneshot::Sender::is_closed)
        {
            map.remove(request_id);
        }
    }

    pub fn abort(&self, request_id: &str) -> bool {
        let sender = self
            .inner
            .lock()
            .ok()
            .and_then(|mut map| map.remove(request_id));
        if let Some(tx) = sender {
            let _ = tx.send(());
            true
        } else {
            false
        }
    }
}

/// 本地按需语义模型下载任务取消控制器（单任务槽位，后启动自动取消前者）。
#[derive(Clone, Default)]
pub struct SemanticDownloadController {
    inner: Arc<Mutex<Option<oneshot::Sender<()>>>>,
    writer: Arc<tokio::sync::Mutex<()>>,
}

/// 每个下载独占模型目录，作用域退出时释放自己的取消句柄。
pub(crate) struct ModelDownload<'a> {
    controller: &'a SemanticDownloadController,
    pub(crate) abort: oneshot::Receiver<()>,
    _writer: tokio::sync::MutexGuard<'a, ()>,
}

impl ModelDownload<'_> {
    pub(crate) fn cancelled(&mut self) -> bool {
        !matches!(
            self.abort.try_recv(),
            Err(oneshot::error::TryRecvError::Empty)
        )
    }
}

impl Drop for ModelDownload<'_> {
    fn drop(&mut self) {
        self.abort.close();
        self.controller.clear();
    }
}

impl SemanticDownloadController {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) async fn begin(&self) -> ModelDownload<'_> {
        // 先通知上一个下载停止，再等待其释放 .part 文件。
        let abort = self.register();
        ModelDownload {
            controller: self,
            abort,
            _writer: self.exclusive().await,
        }
    }

    pub(crate) async fn exclusive(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.writer.lock().await
    }

    fn register(&self) -> oneshot::Receiver<()> {
        let (tx, rx) = oneshot::channel();
        if let Ok(mut slot) = self.inner.lock()
            && let Some(prev) = slot.replace(tx)
        {
            let _ = prev.send(());
        }
        rx
    }

    fn clear(&self) {
        // 旧任务退出时，槽位可能已经被后续下载占用。仅清理接收端已释放的任务。
        if let Ok(mut slot) = self.inner.lock()
            && slot.as_ref().is_some_and(oneshot::Sender::is_closed)
        {
            slot.take();
        }
    }

    pub fn abort(&self) -> bool {
        let sender = self.inner.lock().ok().and_then(|mut slot| slot.take());
        sender.is_some_and(|tx| tx.send(()).is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn finishing_an_old_stream_does_not_remove_its_replacement() {
        let registry = ProxyAbortRegistry::new();
        let previous = registry.register("same-id".into());
        let replacement = registry.register("same-id".into());
        previous.await.unwrap();
        registry.unregister("same-id");
        assert!(registry.abort("same-id"));
        replacement.await.unwrap();
        assert!(!registry.abort("same-id"));
    }

    #[test]
    fn completed_stream_leaves_no_abort_handle() {
        let registry = ProxyAbortRegistry::new();
        drop(registry.register("done".into()));
        registry.unregister("done");
        assert!(!registry.abort("done"));
    }

    #[tokio::test]
    async fn replacement_waits_for_the_previous_writer_before_reusing_artifacts() {
        let downloads = SemanticDownloadController::new();
        let mut first = downloads.begin().await;
        let next = downloads.clone();
        let second = tokio::spawn(async move {
            let mut job = next.begin().await;
            assert!(!job.cancelled());
        });
        (&mut first.abort).await.unwrap();
        assert!(!second.is_finished());
        drop(first);
        second.await.unwrap();
        assert!(!downloads.abort());
    }

    #[tokio::test]
    async fn previous_download_cleanup_cannot_cancel_its_successor() {
        let downloads = SemanticDownloadController::new();
        let old = downloads.register();
        let current = downloads.register();
        old.await.unwrap();
        downloads.clear();
        assert!(downloads.abort());
        current.await.unwrap();
        assert!(!downloads.abort());
        drop(downloads.register());
        downloads.clear();
        assert!(!downloads.abort());
    }
}
