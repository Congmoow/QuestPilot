use std::path::Path;

use tauri::AppHandle;

use crate::database;
use crate::error::AppError;

use crate::services::settings_service::SettingsService;

use super::{ai_config_from_database, database_path, legacy_candidates, open_store};

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicApiConfig {
    pub api_key: String,
    pub api_key_preview: String,
    pub has_api_key: bool,
    pub api_url: String,
    pub model_id: String,
    pub provider: String,
}

pub fn public_api_config_from_database(config: database::ApiConfig) -> PublicApiConfig {
    let api_key = config.api_key.trim().to_string();
    PublicApiConfig {
        api_key: String::new(),
        api_key_preview: mask_api_key(api_key.as_str()),
        has_api_key: !api_key.is_empty(),
        api_url: config.api_url,
        model_id: config.model_id,
        provider: config.provider,
    }
}

pub fn mask_api_key(api_key: &str) -> String {
    let value = api_key.trim();
    if value.is_empty() {
        return String::new();
    }
    if value.chars().count() <= 8 {
        return "••••".to_string();
    }

    let prefix: String = value.chars().take(4).collect();
    let suffix: String = value
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{prefix}••••{suffix}")
}

#[tauri::command(rename_all = "camelCase")]
#[tracing::instrument(skip(app), err)]
pub fn settings_get_theme(app: AppHandle) -> Result<String, AppError> {
    SettingsService::new(open_store(&app)?).get_theme()
}

#[tauri::command(rename_all = "camelCase")]
#[tracing::instrument(skip(app), err)]
pub fn settings_set_theme(app: AppHandle, theme: String) -> Result<(), AppError> {
    SettingsService::new(open_store(&app)?).set_theme(theme)
}

#[tauri::command(rename_all = "camelCase")]
#[tracing::instrument(skip(app), err)]
pub fn settings_get_wrong_book_threshold(app: AppHandle) -> Result<i64, AppError> {
    SettingsService::new(open_store(&app)?).get_wrong_book_threshold()
}

#[tauri::command(rename_all = "camelCase")]
#[tracing::instrument(skip(app), err)]
pub fn settings_set_wrong_book_threshold(app: AppHandle, threshold: i64) -> Result<(), AppError> {
    SettingsService::new(open_store(&app)?).set_wrong_book_threshold(threshold)
}

#[tauri::command(rename_all = "camelCase")]
#[tracing::instrument(skip(app), err)]
pub fn settings_get_api_config(app: AppHandle) -> Result<PublicApiConfig, AppError> {
    SettingsService::new(open_store(&app)?)
        .get_api_config()
        .map(public_api_config_from_database)
}

#[tauri::command(rename_all = "camelCase")]
#[tracing::instrument(skip(app, config), err)]
pub fn settings_set_api_config(
    app: AppHandle,
    config: database::ApiConfig,
) -> Result<serde_json::Value, AppError> {
    SettingsService::new(open_store(&app)?).set_api_config(config)?;
    Ok(serde_json::json!({ "success": true }))
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TestApiConfigInput {
    pub api_key: String,
    pub api_url: String,
    pub model_id: String,
    pub provider: String,
}

pub fn merge_test_api_config(
    saved: database::ApiConfig,
    override_cfg: Option<TestApiConfigInput>,
) -> database::ApiConfig {
    let Some(override_cfg) = override_cfg else {
        return saved;
    };
    let pick = |override_val: String, fallback: String| {
        let trimmed = override_val.trim();
        if trimmed.is_empty() {
            fallback
        } else {
            trimmed.to_string()
        }
    };
    database::ApiConfig {
        api_key: pick(override_cfg.api_key, saved.api_key),
        api_url: pick(override_cfg.api_url, saved.api_url),
        model_id: pick(override_cfg.model_id, saved.model_id),
        provider: pick(override_cfg.provider, saved.provider),
    }
}

#[tauri::command(rename_all = "camelCase")]
#[tracing::instrument(skip(app, config), err)]
pub async fn settings_test_api_connection(
    app: AppHandle,
    config: Option<TestApiConfigInput>,
) -> Result<serde_json::Value, AppError> {
    // SettingsService 临时值在语句末析构，确保 !Send 类型不跨越 .await；
    // 测试连接不落库、不修改已有密钥，仅基于已保存配置与表单临时覆盖值发起探测。
    let saved = SettingsService::new(open_store(&app)?).get_api_config()?;
    let effective = merge_test_api_config(saved, config);
    crate::ai::test_connection(&ai_config_from_database(effective))
        .await
        .map_err(AppError::Ai)
}

#[tauri::command(rename_all = "camelCase")]
#[tracing::instrument(skip(app), err)]
pub fn migration_get_legacy_status(
    app: AppHandle,
) -> Result<database::LegacyDatabaseStatus, AppError> {
    let target_path = database_path(&app)?;
    let candidates = legacy_candidates(&app)?;
    database::legacy_database_status(&target_path, &candidates).map_err(AppError::from)
}

#[tauri::command(rename_all = "camelCase")]
#[tracing::instrument(skip(app), err)]
pub fn migration_backup_and_replace_from_legacy(
    app: AppHandle,
    legacy_path: String,
    confirmation: String,
) -> Result<database::LegacyDatabaseReplaceResult, AppError> {
    let target_path = database_path(&app)?;
    let candidates = legacy_candidates(&app)?;
    database::replace_target_with_legacy_candidate(
        &target_path,
        Path::new(legacy_path.as_str()),
        &candidates,
        confirmation.as_str(),
    )
    .map_err(AppError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_api_config_does_not_expose_full_api_key() {
        let raw_key = "token-test-1234567890abcdef".to_string();
        let public_config = public_api_config_from_database(database::ApiConfig {
            api_key: raw_key.clone(),
            api_url: "https://api.example.com".to_string(),
            model_id: "model-x".to_string(),
            provider: "openai".to_string(),
        });

        assert_eq!(public_config.api_key, "");
        assert!(public_config.has_api_key);
        assert_eq!(public_config.api_url, "https://api.example.com");
        assert_eq!(public_config.model_id, "model-x");
        assert_eq!(public_config.provider, "openai");
        assert_ne!(public_config.api_key_preview, raw_key);
        assert!(!public_config.api_key_preview.contains(raw_key.as_str()));
        assert!(public_config.api_key_preview.starts_with("toke"));
        assert!(public_config.api_key_preview.ends_with("cdef"));
    }

    #[test]
    fn merge_test_api_config_keeps_saved_key_when_override_key_is_blank() {
        let saved = database::ApiConfig {
            api_key: "saved-secret-key".to_string(),
            api_url: "https://api.openai.com".to_string(),
            model_id: "gpt-4o-mini".to_string(),
            provider: "openai".to_string(),
        };

        let merged = merge_test_api_config(
            saved.clone(),
            Some(TestApiConfigInput {
                api_key: "   ".to_string(),
                api_url: "https://api.deepseek.com".to_string(),
                model_id: "deepseek-chat".to_string(),
                provider: "deepseek".to_string(),
            }),
        );

        assert_eq!(merged.api_key, "saved-secret-key");
        assert_eq!(merged.api_url, "https://api.deepseek.com");
        assert_eq!(merged.model_id, "deepseek-chat");
        assert_eq!(merged.provider, "deepseek");

        let untouched = merge_test_api_config(saved, None);
        assert_eq!(untouched.api_url, "https://api.openai.com");
        assert_eq!(untouched.model_id, "gpt-4o-mini");
    }

    #[test]
    fn merge_test_api_config_prefers_non_empty_override_key() {
        let saved = database::ApiConfig {
            api_key: "saved-secret-key".to_string(),
            api_url: "https://api.openai.com".to_string(),
            model_id: "gpt-4o".to_string(),
            provider: "openai".to_string(),
        };

        let merged = merge_test_api_config(
            saved,
            Some(TestApiConfigInput {
                api_key: "  temp-test-key  ".to_string(),
                api_url: "".to_string(),
                model_id: "".to_string(),
                provider: "".to_string(),
            }),
        );

        assert_eq!(merged.api_key, "temp-test-key");
        assert_eq!(merged.api_url, "https://api.openai.com");
        assert_eq!(merged.model_id, "gpt-4o");
        assert_eq!(merged.provider, "openai");
    }
}
