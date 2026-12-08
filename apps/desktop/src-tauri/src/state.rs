use std::path::{Path, PathBuf};
use std::sync::Arc;

use qp_app::{AppServices, SecretStore};
use qp_domain::{AppError, DbChangedBatch};
use qp_mcp::{LocalMcpManager, McpServerStatus, ServicesProvider};
use qp_store::{
    KeyringSecretStore, LegacyDatabaseReplaceResult, SqliteStore,
    replace_target_with_legacy_candidate,
};
use tokio::sync::{RwLock, broadcast};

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
        let snapshot_dir = db_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("backups");
        Ok(Self {
            db_path,
            store: Arc::new(RwLock::new(Arc::new(store))),
            secrets: Arc::new(KeyringSecretStore),
            change_tx,
            paths: AuthorizedPathRegistry::new(snapshot_dir),
            mcp: LocalMcpManager::new(),
        })
    }

    pub async fn services(&self) -> AppServices {
        let store = self.store.read().await.clone();
        AppServices::new(store, self.secrets.clone())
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
