use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock as StdRwLock};

use qp_app::AppPorts;
use qp_domain::{DbChangedBatch, DbHealthStatus, DomainError};
use qp_embed::{EmbeddingProvider, LocalNgramEmbedder};
use sqlx::SqlitePool;
use tokio::sync::broadcast;

use crate::embeddings::current_embedder_from;
use crate::legacy_electron::migrate_legacy_database;
use crate::repos::{
    bank::BankRepo, chat::ChatRepo, draft::DraftRepo, knowledge::KnowledgeRepo,
    maintenance::MaintenanceRepo, practice::PracticeRepo, prompt::PromptRepo,
    question::QuestionRepo, review::ReviewRepo, semantic::SemanticRepo, settings::SettingsRepo,
    stats::StatsRepo, wrong_book::WrongBookRepo,
};
use crate::upgrade::{open_and_initialize_pool, open_in_memory_pool};

const CHANGE_BROADCAST_CAPACITY: usize = 256;

/// 线程安全、支持异步连接池的 SQLite 仓储门面。
///
/// 在应用启动时打开一次并通过 `ports()` 将 13 个窄仓储端口注入 `AppServices`。
#[derive(Clone)]
pub struct SqliteStore {
    pub(crate) pool: SqlitePool,
    health: DbHealthStatus,
    change_tx: broadcast::Sender<DbChangedBatch>,
    embedder: Arc<StdRwLock<Arc<dyn EmbeddingProvider>>>,
}

impl SqliteStore {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self, DomainError> {
        let (pool, health) = open_and_initialize_pool(path.as_ref()).await?;
        let (change_tx, _) = broadcast::channel(CHANGE_BROADCAST_CAPACITY);
        Ok(Self {
            pool,
            health,
            change_tx,
            embedder: Arc::new(StdRwLock::new(Arc::new(LocalNgramEmbedder::default()))),
        })
    }

    pub async fn open_with_legacy_candidates(
        target_path: impl AsRef<Path>,
        legacy_candidates: &[PathBuf],
    ) -> Result<Self, DomainError> {
        let target_path = target_path.as_ref();
        migrate_legacy_database(target_path, legacy_candidates).await?;
        Self::open(target_path).await
    }

    pub async fn open_in_memory() -> Result<Self, DomainError> {
        let (pool, health) = open_in_memory_pool().await?;
        let (change_tx, _) = broadcast::channel(CHANGE_BROADCAST_CAPACITY);
        Ok(Self {
            pool,
            health,
            change_tx,
            embedder: Arc::new(StdRwLock::new(Arc::new(LocalNgramEmbedder::default()))),
        })
    }

    /// 构造并返回一个注入 `AppServices` 的 13 端口聚合句柄。
    pub fn ports(&self) -> AppPorts {
        AppPorts {
            banks: Arc::new(BankRepo::new(self.pool.clone(), self.change_tx.clone())),
            questions: Arc::new(QuestionRepo::new(self.pool.clone(), self.change_tx.clone())),
            practice: Arc::new(PracticeRepo::new(self.pool.clone(), self.change_tx.clone())),
            wrong_book: Arc::new(WrongBookRepo::new(
                self.pool.clone(),
                self.change_tx.clone(),
            )),
            stats: Arc::new(StatsRepo::new(self.pool.clone())),
            settings: Arc::new(SettingsRepo::new(self.pool.clone(), self.change_tx.clone())),
            draft: Arc::new(DraftRepo::new(self.pool.clone())),
            prompts: Arc::new(PromptRepo::new(self.pool.clone(), self.change_tx.clone())),
            chat_history: Arc::new(ChatRepo::new(self.pool.clone(), self.change_tx.clone())),
            maintenance: Arc::new(MaintenanceRepo::new(self.pool.clone(), self.health.clone())),
            review: Arc::new(ReviewRepo::new(self.pool.clone(), self.change_tx.clone())),
            knowledge: Arc::new(KnowledgeRepo::new(
                self.pool.clone(),
                self.change_tx.clone(),
                self.embedder.clone(),
            )),
            semantic: Arc::new(SemanticRepo::new(self.pool.clone(), self.embedder.clone())),
        }
    }

    /// 构造时替换语义向量提供者（便于单测与初始化注入）。
    pub fn with_embedder(self, embedder: Arc<dyn EmbeddingProvider>) -> Self {
        self.set_embedder(embedder);
        self
    }

    /// 运行时热切换语义向量提供者（模型或维度变化时将在下次检索/查重自动批量迁移缓存，并释放旧模型内存）。
    pub fn set_embedder(&self, embedder: Arc<dyn EmbeddingProvider>) {
        if let Ok(mut guard) = self.embedder.write() {
            *guard = embedder;
        }
    }

    /// 获取当前活跃的语义向量提供者句柄。
    pub fn current_embedder(&self) -> Arc<dyn EmbeddingProvider> {
        current_embedder_from(&self.embedder)
    }

    pub fn embedding_model_id(&self) -> String {
        self.current_embedder().model_id().to_string()
    }

    /// 绑定外部共享的变更广播发送器（便于热重载数据库时保持已有订阅不断流）。
    pub fn with_change_sender(mut self, change_tx: broadcast::Sender<DbChangedBatch>) -> Self {
        self.change_tx = change_tx;
        self
    }

    /// 订阅提交后的实时 SQLite 变更批次流。
    pub fn subscribe_changes(&self) -> broadcast::Receiver<DbChangedBatch> {
        self.change_tx.subscribe()
    }

    pub fn change_sender(&self) -> broadcast::Sender<DbChangedBatch> {
        self.change_tx.clone()
    }

    #[doc(hidden)]
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    pub fn health(&self) -> &DbHealthStatus {
        &self.health
    }

    pub async fn close(&self) {
        self.pool.close().await;
    }

    /// 按保留上限裁剪 `change_log` 并推进 `min_seq` 水位（供维护任务与回归测试调用）。
    pub async fn prune_change_log(&self, max_rows: i64) -> Result<i64, DomainError> {
        crate::upgrade::prune_change_log_with_cap(&self.pool, max_rows).await
    }
}
