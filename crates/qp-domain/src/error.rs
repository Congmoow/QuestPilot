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

    pub fn conflict(code: ErrorCode, message: impl Into<String>) -> Self {
        Self::Conflict {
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

    pub fn validation(code: ErrorCode, message: impl Into<String>) -> Self {
        Self::new(code, "Validation", message)
    }

    pub fn not_found(code: ErrorCode, message: impl Into<String>) -> Self {
        Self::new(code, "NotFound", message)
    }

    pub fn conflict(code: ErrorCode, message: impl Into<String>) -> Self {
        Self::new(code, "Conflict", message)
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

    pub fn io(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::IoError, "Io", message)
    }

    pub fn network(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InternalError, "Network", message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InternalError, "Internal", message)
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
            DomainError::Validation { .. } => "Validation",
            DomainError::NotFound { .. } => "NotFound",
            DomainError::Conflict { .. } => "Conflict",
            DomainError::Database(_) | DomainError::Corrupted(_) | DomainError::Migration(_) => {
                "Database"
            }
            DomainError::SecretStore(_) | DomainError::Config(_) => "Config",
            DomainError::Ai(_) => "Ai",
        };
        Self {
            code,
            kind: kind.to_string(),
            message: err.to_string(),
            details,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_domain_error_maps_all_variants_to_accurate_kind_and_code() {
        let cases: Vec<(DomainError, ErrorCode, &str)> = vec![
            (
                DomainError::validation(ErrorCode::InvalidBankName, "bad name"),
                ErrorCode::InvalidBankName,
                "Validation",
            ),
            (
                DomainError::validation_with_details(
                    ErrorCode::BlankCountMismatch,
                    "mismatch",
                    serde_json::json!({ "expected": 2 }),
                ),
                ErrorCode::BlankCountMismatch,
                "Validation",
            ),
            (
                DomainError::not_found(ErrorCode::BankNotFound, "missing"),
                ErrorCode::BankNotFound,
                "NotFound",
            ),
            (
                DomainError::conflict(ErrorCode::DefaultPromptProtected, "protected"),
                ErrorCode::DefaultPromptProtected,
                "Conflict",
            ),
            (
                DomainError::Database("locked".into()),
                ErrorCode::DatabaseError,
                "Database",
            ),
            (
                DomainError::Corrupted("checksum".into()),
                ErrorCode::DatabaseCorrupted,
                "Database",
            ),
            (
                DomainError::Migration("v6 failed".into()),
                ErrorCode::MigrationFailed,
                "Database",
            ),
            (
                DomainError::SecretStore("keyring unavailable".into()),
                ErrorCode::SecretStoreUnavailable,
                "Config",
            ),
            (
                DomainError::Config("bad path".into()),
                ErrorCode::IoError,
                "Config",
            ),
            (
                DomainError::Ai("upstream 500".into()),
                ErrorCode::AiError,
                "Ai",
            ),
        ];

        for (domain_err, expected_code, expected_kind) in cases {
            let expected_has_details = matches!(
                domain_err,
                DomainError::Validation {
                    details: Some(_),
                    ..
                }
            );
            let app_err = AppError::from(domain_err);
            assert_eq!(app_err.code, expected_code);
            assert_eq!(app_err.kind, expected_kind);
            assert_eq!(app_err.details.is_some(), expected_has_details);
        }
    }
}
