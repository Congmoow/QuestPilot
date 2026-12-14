use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use qp_app::{AppServices, SecretStore};
use qp_domain::{AppError, DbChangedBatch};
use qp_mcp::{LocalMcpManager, McpServerStatus, ServicesProvider};
use qp_store::{
    KeyringSecretStore, LegacyDatabaseReplaceResult, SqliteStore,
    replace_target_with_legacy_candidate,
};
use tokio::sync::{RwLock, broadcast, oneshot};

use crate::security::AuthorizedPathRegistry;

const CHANGE_BROADCAST_CAPACITY: usize = 256;

/// 全局 Tauri 应用状态：启动时初始化一次 `SqlitePool`，通过 `tauri::State` 共享给所有异步命令。
pub struct AppState {
    db_path: PathBuf,
    store: Arc<RwLock<Arc<SqliteStore>>>,
    secrets: Arc<dyn SecretStore>,
    change_tx: broadcast::Sender<DbChangedBatch>,
    paths: AuthorizedPathRegistry,
    mcp: LocalMcpManager,
    ai_proxy_aborts: Arc<Mutex<HashMap<String, oneshot::Sender<()>>>>,
    semantic_download_abort: Arc<Mutex<Option<oneshot::Sender<()>>>>,
}

impl AppState {
    pub async fn initialize(
        db_path: PathBuf,
        legacy_candidates: &[PathBuf],
    ) -> Result<Self, AppError> {
        let (change_tx, _) = broadcast::channel(CHANGE_BROADCAST_CAPACITY);
        let store = SqliteStore::open_with_legacy_candidates(&db_path, legacy_candidates)
            .await?
            .with_change_sender(change_tx.clone());
        let health = store.health();
        tracing::info!(
            path = %db_path.display(),
            migrated_from_v1 = health.migrated_from_v1,
            backup_path = ?health.backup_path,
            "SQLite 连接池初始化完成并通过完整性体检"
        );
        let base_dir = db_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let snapshot_dir = base_dir.join("backups");
        let store_arc = Arc::new(store);
        let state = Self {
            db_path,
            store: Arc::new(RwLock::new(store_arc.clone())),
            secrets: Arc::new(KeyringSecretStore),
            change_tx,
            paths: AuthorizedPathRegistry::new(snapshot_dir),
            mcp: LocalMcpManager::new(),
            ai_proxy_aborts: Arc::new(Mutex::new(HashMap::new())),
            semantic_download_abort: Arc::new(Mutex::new(None)),
        };

        // 若用户曾按需下载并启用了本地 BGE 语义模型，则在后台懒加载以免拖慢窗口冷启动
        let desired_backend =
            qp_app::SettingsPort::get_setting(store_arc.as_ref(), "semantic_embed_backend")
                .await
                .ok()
                .flatten();
        #[cfg(feature = "local-bert")]
        {
            let model_dir = state.semantic_model_dir();
            if desired_backend.as_deref() == Some(qp_embed::BGE_SMALL_ZH_BACKEND_KEY)
                && model_dir.join("model.safetensors").is_file()
                && model_dir.join("config.json").is_file()
                && model_dir.join("tokenizer.json").is_file()
            {
                let store_bg = store_arc.clone();
                tokio::spawn(async move {
                    let loaded = tokio::task::spawn_blocking(move || {
                        qp_embed::local_bert::LocalBertEmbedder::from_dir(
                            &model_dir,
                            qp_embed::BGE_SMALL_ZH_MODEL_ID,
                        )
                    })
                    .await;
                    match loaded {
                        Ok(Ok(embedder)) => {
                            store_bg.set_embedder(Arc::new(embedder));
                            tracing::info!(
                                model_id = qp_embed::BGE_SMALL_ZH_MODEL_ID,
                                "后台加载本地按需语义模型完成"
                            );
                        }
                        Ok(Err(err)) => {
                            tracing::warn!(error = %err, "后台加载本地语义模型失败，继续使用 n-gram 基线");
                        }
                        Err(err) => {
                            tracing::warn!(error = %err, "后台加载本地语义模型任务中断，继续使用 n-gram 基线");
                        }
                    }
                });
            }
        }
        #[cfg(not(feature = "local-bert"))]
        {
            if desired_backend.as_deref() == Some(qp_embed::BGE_SMALL_ZH_BACKEND_KEY) {
                tracing::info!(
                    "当前为轻量开发构建（dev-lite，未启用 local-bert），启动时使用内置 n-gram 语义检索"
                );
            }
        }

        Ok(state)
    }

    pub async fn services(&self) -> AppServices {
        let store = self.store.read().await.clone();
        AppServices::new(store, self.secrets.clone())
    }

    pub async fn current_store(&self) -> Arc<SqliteStore> {
        self.store.read().await.clone()
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    /// 本地按需下载的语义模型存放目录（与 `questpilot.db` 同级的 `models/bge-small-zh-v1.5`）。
    pub fn semantic_model_dir(&self) -> PathBuf {
        self.db_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("models")
            .join(qp_embed::BGE_SMALL_ZH_BACKEND_KEY)
    }

    /// 题目本地内容寻址图片存放目录（与 `questpilot.db` 同级的 `media/`）。
    pub fn media_dir(&self) -> PathBuf {
        self.db_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("media")
    }

    pub fn register_semantic_download_abort(&self) -> oneshot::Receiver<()> {
        let (tx, rx) = oneshot::channel();
        if let Ok(mut slot) = self.semantic_download_abort.lock()
            && let Some(prev) = slot.replace(tx)
        {
            let _ = prev.send(());
        }
        rx
    }

    pub fn clear_semantic_download_abort(&self) {
        if let Ok(mut slot) = self.semantic_download_abort.lock() {
            slot.take();
        }
    }

    pub fn abort_semantic_download(&self) -> bool {
        let sender = self
            .semantic_download_abort
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        if let Some(tx) = sender {
            let _ = tx.send(());
            true
        } else {
            false
        }
    }

    pub async fn mcp_status(&self) -> McpServerStatus {
        self.mcp.status().await
    }

    pub async fn mcp_start(&self, port: Option<u16>) -> Result<McpServerStatus, AppError> {
        let store_ref = self.store.clone();
        let secrets_ref = self.secrets.clone();
        let provider: ServicesProvider = Arc::new(move || {
            let store_lock = store_ref.clone();
            let secrets = secrets_ref.clone();
            Box::pin(async move {
                let store = store_lock.read().await.clone();
                AppServices::new(store, secrets)
            })
        });
        self.mcp
            .start(port, provider)
            .await
            .map_err(AppError::config)
    }

    pub async fn mcp_stop(&self) -> McpServerStatus {
        self.mcp.stop().await
    }

    pub async fn mcp_rotate_token(&self) -> McpServerStatus {
        self.mcp.rotate_token().await
    }

    pub fn subscribe_changes(&self) -> broadcast::Receiver<DbChangedBatch> {
        self.change_tx.subscribe()
    }

    pub fn authorize_readable_path(&self, path: impl AsRef<Path>) -> bool {
        self.paths.authorize_readable_path(path)
    }

    pub fn authorize_dropped_paths(&self, paths: &[PathBuf]) {
        self.paths.authorize_readable_paths(paths);
    }

    pub fn verify_authorized_path(&self, raw_path: &str) -> Result<PathBuf, AppError> {
        self.paths.verify_authorized_path(raw_path)
    }

    pub fn verify_readable_file(&self, raw_path: &str) -> Result<PathBuf, AppError> {
        self.paths.verify_readable_file(raw_path)
    }

    pub fn verify_snapshot_target(&self, raw_path: &str) -> Result<PathBuf, AppError> {
        self.paths.verify_snapshot_target(raw_path)
    }

    /// 注册一个正在进行的 AI 流式代理请求，返回用于监听取消信号的 `oneshot::Receiver`。
    pub fn register_ai_proxy_abort(&self, request_id: String) -> oneshot::Receiver<()> {
        let (tx, rx) = oneshot::channel();
        if let Ok(mut map) = self.ai_proxy_aborts.lock()
            && let Some(prev) = map.insert(request_id, tx)
        {
            let _ = prev.send(());
        }
        rx
    }

    /// 注销已结束的 AI 流式代理请求，释放取消句柄。
    pub fn unregister_ai_proxy_abort(&self, request_id: &str) {
        if let Ok(mut map) = self.ai_proxy_aborts.lock() {
            map.remove(request_id);
        }
    }

    /// 主动取消指定的 AI 流式代理请求，返回是否存在并已触发取消。
    pub fn abort_ai_proxy_request(&self, request_id: &str) -> bool {
        let sender = self
            .ai_proxy_aborts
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

    /// 原子替换旧库：先持写锁关闭现有连接池释放 Windows 文件锁，再替换文件并热重载新连接池。
    pub async fn replace_from_legacy(
        &self,
        legacy_path: &Path,
        candidates: &[PathBuf],
        confirmation: &str,
    ) -> Result<LegacyDatabaseReplaceResult, AppError> {
        let mut guard = self.store.write().await;
        guard.pool().close().await;

        let result = replace_target_with_legacy_candidate(
            &self.db_path,
            legacy_path,
            candidates,
            confirmation,
        )
        .await;

        match result {
            Ok(replace_result) => {
                let reloaded = SqliteStore::open(&self.db_path)
                    .await?
                    .with_change_sender(self.change_tx.clone());
                *guard = Arc::new(reloaded);
                Ok(replace_result)
            }
            Err(err) => {
                // 替换未成功时重新打开原库保持应用可用
                if let Ok(reopened) = SqliteStore::open(&self.db_path).await {
                    *guard = Arc::new(reopened.with_change_sender(self.change_tx.clone()));
                }
                Err(err.into())
            }
        }
    }
}
