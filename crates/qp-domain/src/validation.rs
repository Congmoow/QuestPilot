use serde_json::Value;

use crate::error::{DomainError, ErrorCode};
use crate::models::PracticeRecordInput;

pub fn default_if_blank(value: &str, default_value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        default_value.to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn validate_non_blank(
    value: &str,
    code: ErrorCode,
    message: &str,
) -> Result<String, DomainError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        Err(DomainError::validation(code, message))
    } else {
        Ok(trimmed.to_string())
    }
}

pub fn normalize_description(description: Option<String>) -> Option<String> {
    description.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

pub fn validate_bank_name(name: &str) -> Result<String, DomainError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(DomainError::validation(
            ErrorCode::InvalidBankName,
            "题库名称不能为空",
        ));
    }
    if trimmed.chars().count() > 50 {
        return Err(DomainError::validation(
            ErrorCode::InvalidBankName,
            "题库名称长度不能超过50字符",
        ));
    }
    Ok(trimmed.to_string())
}

pub fn validate_messages(messages: &Value) -> Result<(), DomainError> {
    let Some(items) = messages.as_array() else {
        return Err(DomainError::validation(
            ErrorCode::EmptyMessages,
            "聊天记录不能为空",
        ));
    };
    if items.is_empty() {
        return Err(DomainError::validation(
            ErrorCode::EmptyMessages,
            "聊天记录不能为空",
        ));
    }
    Ok(())
}

pub fn validate_theme(theme: &str) -> Result<(), DomainError> {
    if matches!(theme, "light" | "dark" | "system") {
        Ok(())
    } else {
        Err(DomainError::validation(
            ErrorCode::InvalidTheme,
            "无效的主题设置",
        ))
    }
}

pub fn validate_practice_counts(record: &PracticeRecordInput) -> Result<(), DomainError> {
    if record.bank_id <= 0 {
        return Err(DomainError::not_found(
            ErrorCode::BankNotFound,
            "题库不存在",
        ));
    }
    if record.total <= 0 {
        return Err(DomainError::validation(
            ErrorCode::ValidationFailed,
            "练习题数必须大于0",
        ));
    }
    if record.correct < 0 || record.wrong < 0 {
        return Err(DomainError::validation(
            ErrorCode::ValidationFailed,
            "练习结果数量不能为负数",
        ));
    }
    if record.correct + record.wrong != record.total {
        return Err(DomainError::validation(
            ErrorCode::ValidationFailed,
            "正确数与错误数之和必须等于总题数",
        ));
    }
    if !(0..=100).contains(&record.accuracy) {
        return Err(DomainError::validation(
            ErrorCode::ValidationFailed,
            "正确率必须在0到100之间",
        ));
    }
    Ok(())
}
