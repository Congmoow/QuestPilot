use serde::{Deserialize, Serialize};
use thiserror::Error;

/// 跨语言统一错误码，供前端 i18n 映射到对应语言文案。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    ValidationFailed,
    InvalidBankName,
    InvalidQuestionType,
    EmptyQuestionContent,
    InvalidOptions,
    InvalidAnswer,
    BlankCountMismatch,
    InvalidTheme,
    InvalidDraft,
    EmptyMessages,
    DefaultPromptProtected,
    NotFound,
    BankNotFound,
    QuestionNotFound,
    PromptNotFound,
    ChatNotFound,
    EmptyExport,
    DatabaseError,
    DatabaseCorrupted,
    MigrationFailed,
    LegacyMigrationRejected,
    SecretStoreUnavailable,
    UnauthorizedPath,
    AiError,
    IoError,
    InternalError,
}

/// 领域层强类型错误（无 IO 依赖）。
#[derive(Debug, Error)]
pub enum DomainError {
    #[error("{message}")]
    Validation {
        code: ErrorCode,
        message: String,
        details: Option<serde_json::Value>,
    },

    #[error("{message}")]
    NotFound { code: ErrorCode, message: String },

    #[error("{message}")]
    Conflict { code: ErrorCode, message: String },

    #[error("数据库错误: {0}")]
    Database(String),

    #[error("数据库损坏: {0}")]
    Corrupted(String),

    #[error("迁移失败: {0}")]
    Migration(String),

    #[error("密钥库错误: {0}")]
    SecretStore(String),

    #[error("AI 错误: {0}")]
    Ai(String),

    #[error("配置/路径错误: {0}")]
    Config(String),
}

impl DomainError {
    pub fn validation(code: ErrorCode, message: impl Into<String>) -> Self {
        Self::Validation {
            code,
            message: message.into(),
            details: None,
        }
    }

    pub fn validation_with_details(
        code: ErrorCode,
        message: impl Into<String>,
        details: serde_json::Value,
    ) -> Self {
        Self::Validation {
            code,
            message: message.into(),
            details: Some(details),
        }
    }

    pub fn not_found(code: ErrorCode, message: impl Into<String>) -> Self {
        Self::NotFound {
            code,
            message: message.into(),
        }
    }

    pub fn code(&self) -> ErrorCode {
        match self {
            Self::Validation { code, .. }
            | Self::NotFound { code, .. }
            | Self::Conflict { code, .. } => *code,
            Self::Database(_) => ErrorCode::DatabaseError,
            Self::Corrupted(_) => ErrorCode::DatabaseCorrupted,
            Self::Migration(_) => ErrorCode::MigrationFailed,
            Self::SecretStore(_) => ErrorCode::SecretStoreUnavailable,
            Self::Ai(_) => ErrorCode::AiError,
            Self::Config(_) => ErrorCode::IoError,
        }
    }

    pub fn details(&self) -> Option<serde_json::Value> {
        match self {
            Self::Validation { details, .. } => details.clone(),
            _ => None,
        }
    }
}

/// IPC 边界统一序列化错误对象。
///
/// 兼顾 v3 结构化错误码（`code`/`details`）与现有前端展示所需的 `kind`/`message`。
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: ErrorCode,
    pub kind: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub details: Option<serde_json::Value>,
}

impl AppError {
    pub fn new(code: ErrorCode, kind: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code,
            kind: kind.into(),
            message: message.into(),
            details: None,
        }
    }

    pub fn database(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::DatabaseError, "Database", message)
    }

    pub fn ai(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::AiError, "Ai", message)
    }

    pub fn config(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::IoError, "Config", message)
    }

    pub fn unauthorized_path(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::UnauthorizedPath, "Security", message)
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for AppError {}

impl From<DomainError> for AppError {
    fn from(err: DomainError) -> Self {
        let code = err.code();
        let details = err.details();
        let kind = match &err {
            DomainError::Ai(_) => "Ai",
            DomainError::Config(_) | DomainError::SecretStore(_) => "Config",
            _ => "Database",
        };
        Self {
            code,
            kind: kind.to_string(),
            message: err.to_string(),
            details,
        }
    }
}

impl From<String> for AppError {
    fn from(message: String) -> Self {
        Self::database(message)
    }
}

impl From<&str> for AppError {
    fn from(message: &str) -> Self {
        Self::database(message)
    }
}
