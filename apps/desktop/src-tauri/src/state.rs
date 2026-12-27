use std::path::{Path, PathBuf};
use std::sync::Arc;

use qp_app::{AppServices, SecretStore, ServicesProvider};
use qp_domain::{AppError, DbChangedBatch};
use qp_embed::EmbeddingProvider;
use qp_mcp::{LocalMcpManager, McpServerStatus};
#[cfg(not(test))]
use qp_store::KeyringSecretStore;
use qp_store::{
    LegacyDatabaseReplaceResult, SqliteStore, replace_target_with_legacy_candidate,
    validate_legacy_replace_candidate,
};
use tokio::sync::{RwLock, broadcast, oneshot};

use crate::host_services::{
    ProxyAbortRegistry, SemanticDownloadController, UpdateSession, VerifiedUpdateRelease,
};
use crate::security::AuthorizedPathRegistry;

const CHANGE_BROADCAST_CAPACITY: usize = 256;

/// 全局 Tauri 应用状态：启动时初始化一次 `SqlitePool`，通过 `tauri::State` 共享给所有异步命令。
pub struct AppState {
    db_path: PathBuf,
    runtime: Arc<RwLock<RuntimeServices>>,
    secrets: Arc<dyn SecretStore>,
    profile_lock: Arc<tokio::sync::Mutex<()>>,
    change_tx: broadcast::Sender<DbChangedBatch>,
    paths: AuthorizedPathRegistry,
    mcp: LocalMcpManager,
    ai_proxy_aborts: ProxyAbortRegistry,
    semantic_download: SemanticDownloadController,
    update_session: UpdateSession,
}

/// SQLite store 与应用服务作为同一代运行时一起切换，避免旧库替换期间
/// 命令拿到已关闭连接池对应的端口。
struct RuntimeServices {
    store: Arc<SqliteStore>,
    services: AppServices,
}

impl RuntimeServices {
    fn from_store(
        store: Arc<SqliteStore>,
        secrets: Arc<dyn SecretStore>,
        profile_lock: Arc<tokio::sync::Mutex<()>>,
    ) -> Self {
        let services =
            AppServices::from_ports(store.ports(), secrets).with_profile_lock(profile_lock);
        Self { store, services }
    }
}

impl AppState {
    #[cfg(not(test))]
    pub async fn initialize(
        db_path: PathBuf,
        legacy_candidates: &[PathBuf],
    ) -> Result<Self, AppError> {
        Self::initialize_with_secrets(db_path, legacy_candidates, Arc::new(KeyringSecretStore))
            .await
    }

    #[cfg(test)]
    pub async fn initialize(
        db_path: PathBuf,
        legacy_candidates: &[PathBuf],
    ) -> Result<Self, AppError> {
        Self::initialize_with_secrets(
            db_path,
            legacy_candidates,
            Arc::new(qp_store::InMemorySecretStore::default()),
        )
        .await
    }

    async fn initialize_with_secrets(
        db_path: PathBuf,
        legacy_candidates: &[PathBuf],
        secrets: Arc<dyn SecretStore>,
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
        let profile_lock = Arc::new(tokio::sync::Mutex::new(()));
        let state = Self {
            db_path,
            runtime: Arc::new(RwLock::new(RuntimeServices::from_store(
                store_arc.clone(),
                secrets.clone(),
                profile_lock.clone(),
            ))),
            secrets,
            profile_lock,
            change_tx,
            paths: AuthorizedPathRegistry::new(snapshot_dir),
            mcp: LocalMcpManager::new(),
            ai_proxy_aborts: ProxyAbortRegistry::new(),
            semantic_download: SemanticDownloadController::new(),
            update_session: UpdateSession::new(),
        };

        // 启动时显式执行历史明文密钥与单套配置迁移，保证后续纯读路径无副作用
        if let Err(err) = state
            .services()
            .await
            .migrate_legacy_api_config_if_needed()
            .await
        {
            tracing::warn!(error = %err, "启动时迁移历史 API 配置失败，将在后续写入时重试");
        }

        // 若用户曾按需下载并启用了本地 BGE 语义模型，则在后台懒加载以免拖慢窗口冷启动
        let desired_backend = state
            .services()
            .await
            .get_semantic_embed_backend()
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
                let controller = state.semantic_download.clone();
                let services = state.services().await;
                tokio::spawn(async move {
                    let _writer = controller.exclusive().await;
                    // 用户可能在后台任务排队时已经切换后端或移除模型。
                    if !matches!(services.get_semantic_embed_backend().await, Ok(Some(key)) if key == qp_embed::BGE_SMALL_ZH_BACKEND_KEY)
                    {
                        return;
                    }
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
        self.runtime.read().await.services.clone()
    }

    /// 返回可在异步后台任务（如 MCP 服务器、实时变更流补齐）中动态获取最新 `AppServices` 的提供者闭包。
    pub fn services_provider(&self) -> ServicesProvider {
        let runtime_ref = self.runtime.clone();
        Arc::new(move || {
            let runtime_lock = runtime_ref.clone();
            Box::pin(async move { runtime_lock.read().await.services.clone() })
        })
    }

    /// 读取当前激活的语义向量引擎 `(model_id, dimension)`（不向命令层暴露 `SqliteStore`）。
    pub async fn semantic_embedder_info(&self) -> (String, usize) {
        let embedder = self.runtime.read().await.store.current_embedder();
        (embedder.model_id().to_string(), embedder.dimension())
    }

    /// 在同一代运行时上先持久化再切换，写设置失败时继续使用原模型。
    pub(crate) async fn activate_semantic_backend(
        &self,
        backend: &str,
        embedder: Arc<dyn EmbeddingProvider>,
    ) -> Result<(), AppError> {
        let runtime = self.runtime.read().await;
        runtime.services.set_semantic_embed_backend(backend).await?;
        runtime.store.set_embedder(embedder);
        Ok(())
    }

    pub fn set_last_checked_update(&self, verified: Option<VerifiedUpdateRelease>) {
        self.update_session.set(verified);
    }

    pub fn last_checked_update(&self) -> Option<VerifiedUpdateRelease> {
        self.update_session.get()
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

    pub(crate) fn semantic_downloads(&self) -> &SemanticDownloadController {
        &self.semantic_download
    }

    pub fn abort_semantic_download(&self) -> bool {
        self.semantic_download.abort()
    }

    pub async fn mcp_status(&self) -> McpServerStatus {
        self.mcp.status().await
    }

    pub async fn mcp_start(&self, port: Option<u16>) -> Result<McpServerStatus, AppError> {
        let provider = self.services_provider();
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
        self.ai_proxy_aborts.register(request_id)
    }

    /// 注销已结束的 AI 流式代理请求，释放取消句柄。
    pub fn unregister_ai_proxy_abort(&self, request_id: &str) {
        self.ai_proxy_aborts.unregister(request_id);
    }

    /// 主动取消指定的 AI 流式代理请求，返回是否存在并已触发取消。
    pub fn abort_ai_proxy_request(&self, request_id: &str) -> bool {
        self.ai_proxy_aborts.abort(request_id)
    }

    /// 原子替换旧库：先在关闭连接池前完成候选库预校验，再持写锁切换并保留原向量模型；
    /// 若重开失败则记录错误并返回明确“需要重启应用”提示，避免静默留下损坏状态。
    pub async fn replace_from_legacy(
        &self,
        legacy_path: &Path,
        candidates: &[PathBuf],
        confirmation: &str,
    ) -> Result<LegacyDatabaseReplaceResult, AppError> {
        validate_legacy_replace_candidate(legacy_path, candidates, confirmation).await?;

        let _profile_guard = self.profile_lock.lock().await;
        let mut runtime = self.runtime.write().await;
        let previous_embedder = runtime.store.current_embedder();
        runtime.store.close().await;

        let result = replace_target_with_legacy_candidate(
            &self.db_path,
            legacy_path,
            candidates,
            confirmation,
        )
        .await;

        match result {
            Ok(replace_result) => match SqliteStore::open(&self.db_path).await {
                Ok(reloaded) => {
                    let reloaded = Arc::new(
                        reloaded
                            .with_change_sender(self.change_tx.clone())
                            .with_embedder(previous_embedder),
                    );
                    *runtime = RuntimeServices::from_store(
                        reloaded,
                        self.secrets.clone(),
                        self.profile_lock.clone(),
                    );
                    let refreshed_services = runtime.services.clone();
                    drop(runtime);
                    self.publish_full_refresh(&refreshed_services).await;
                    Ok(replace_result)
                }
                Err(reopen_err) => {
                    tracing::error!(
                        error = %reopen_err,
                        path = %self.db_path.display(),
                        "数据库替换完成但重新打开连接池失败，需要重启应用"
                    );
                    Err(AppError::config(format!(
                        "数据库已替换，但重新打开连接池失败，请重启应用：{reopen_err}"
                    )))
                }
            },
            Err(err) => match SqliteStore::open(&self.db_path).await {
                Ok(reopened) => {
                    let reopened = Arc::new(
                        reopened
                            .with_change_sender(self.change_tx.clone())
                            .with_embedder(previous_embedder),
                    );
                    *runtime = RuntimeServices::from_store(
                        reopened,
                        self.secrets.clone(),
                        self.profile_lock.clone(),
                    );
                    Err(err.into())
                }
                Err(reopen_err) => {
                    tracing::error!(
                        replace_error = %err,
                        reopen_error = %reopen_err,
                        path = %self.db_path.display(),
                        "数据库替换失败且原库重开失败，需要重启应用"
                    );
                    Err(AppError::config(format!(
                        "数据库替换失败（{err}），且恢复原连接失败，请重启应用：{reopen_err}"
                    )))
                }
            },
        }
    }

    /// 旧库替换成功后通知订阅者完整刷新，避免旧库的 change_log 序号回退
    /// 让前端继续使用旧游标而漏掉新库事件。
    async fn publish_full_refresh(&self, services: &AppServices) {
        let latest_seq = match services.change_log_watermark().await {
            Ok((_, latest_seq)) => latest_seq,
            Err(err) => {
                tracing::warn!(error = %err, "读取新库变更日志水位失败，将以 0 通知完整刷新");
                0
            }
        };
        let _ = self.change_tx.send(DbChangedBatch {
            latest_seq,
            events: Vec::new(),
            full_refresh: Some(true),
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use qp_app::SaveApiProfileInput;
    use qp_store::{InMemorySecretStore, SqliteStore};

    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn cached_services_and_provider_serialize_profile_writes_without_losing_rows() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::initialize(dir.path().join("concurrent.db"), &[])
            .await
            .unwrap();
        let cached = state.services().await;
        let provider = state.services_provider();
        let mut tasks = Vec::new();

        for index in 0..8 {
            let app = if index % 2 == 0 {
                cached.clone()
            } else {
                provider().await
            };
            tasks.push(tokio::spawn(async move {
                app.save_api_profile(SaveApiProfileInput {
                    id: None,
                    name: format!("并发配置 {index}"),
                    provider: "openai".into(),
                    api_url: format!("https://example-{index}.com"),
                    model_id: format!("model-{index}"),
                    api_key: format!("sk-concurrent-{index}"),
                    copy_key_from_profile_id: None,
                    activate: Some(false),
                })
                .await
            }));
        }

        for task in tasks {
            task.await.unwrap().unwrap();
        }

        let profiles = cached.list_api_profiles().await.unwrap();
        assert_eq!(profiles.len(), 8);
    }

    #[tokio::test]
    async fn failed_backend_persistence_keeps_the_previous_embedder() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::initialize(dir.path().join("backend.db"), &[])
            .await
            .unwrap();
        let store = state.runtime.read().await.store.clone();
        store.set_embedder(Arc::new(qp_embed::LocalNgramEmbedder::new(48)));
        store.close().await;
        let result =
            crate::commands::semantic_model::set_backend_with_state(&state, "ngram".into()).await;
        assert!(result.is_err());
        assert_eq!(state.semantic_embedder_info().await.1, 48);
    }

    #[tokio::test]
    async fn provider_created_before_database_replace_reads_the_new_runtime_generation() {
        let dir = tempfile::tempdir().unwrap();
        let target_path = dir.path().join("target.db");
        let legacy_path = dir.path().join("legacy.db");
        let state = AppState::initialize(target_path, &[]).await.unwrap();

        let legacy_store = Arc::new(SqliteStore::open(&legacy_path).await.unwrap());
        let legacy_runtime = RuntimeServices::from_store(
            legacy_store.clone(),
            Arc::new(InMemorySecretStore::default()),
            Arc::new(tokio::sync::Mutex::new(())),
        );
        legacy_runtime
            .services
            .set_semantic_embed_backend("legacy-marker")
            .await
            .unwrap();
        assert_eq!(
            legacy_runtime
                .services
                .get_semantic_embed_backend()
                .await
                .unwrap()
                .as_deref(),
            Some("legacy-marker")
        );
        legacy_store.close().await;

        let provider = state.services_provider();
        let mut changes = state.subscribe_changes();
        state
            .replace_from_legacy(
                &legacy_path,
                std::slice::from_ref(&legacy_path),
                "BACKUP_AND_REPLACE",
            )
            .await
            .unwrap();

        let refreshed = provider().await;
        assert_eq!(
            refreshed
                .get_semantic_embed_backend()
                .await
                .unwrap()
                .as_deref(),
            Some("legacy-marker")
        );
        let batch = changes.recv().await.unwrap();
        assert_eq!(batch.full_refresh, Some(true));
    }
}
