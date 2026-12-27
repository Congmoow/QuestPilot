use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

pub mod ports;
pub mod services;
pub mod study_context;

pub use ports::*;
pub use services::{
    AiImportResult, AiParseChunkError, AppServices, PublicApiConfig, PublicApiProfile,
    SEMANTIC_EMBED_BACKEND_KEY, SaveApiProfileInput, mask_api_key,
};
pub use study_context::{AiChatContextOptions, AiStudyContextSummary, BuiltAiStudyContext};

/// 应用服务的异步提供者，由宿主在数据库运行时切换时返回当前服务实例。
pub type ServicesProvider =
    Arc<dyn Fn() -> Pin<Box<dyn Future<Output = AppServices> + Send>> + Send + Sync>;
