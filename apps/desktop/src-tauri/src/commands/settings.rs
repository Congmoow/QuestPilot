use std::path::Path;

use qp_app::{PublicApiConfig, PublicApiProfile, SaveApiProfileInput, mask_api_key};
use qp_domain::{ApiConfig, AppError};
use qp_store::{
    LegacyDatabaseReplaceResult, LegacyDatabaseStatus, legacy_database_candidates,
    legacy_database_status,
};
use tauri::State;

use crate::state::AppState;

use super::{SuccessResult, ai_config_from_domain};

pub fn public_api_config_from_domain(config: ApiConfig) -> PublicApiConfig {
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

pub(crate) async fn get_theme_with_state(state: &AppState) -> Result<String, AppError> {
    state.services().await.get_theme().await
}

pub(crate) async fn set_theme_with_state(state: &AppState, theme: String) -> Result<(), AppError> {
    state.services().await.set_theme(theme).await
}

pub(crate) async fn get_locale_with_state(state: &AppState) -> Result<String, AppError> {
    state.services().await.get_locale().await
}

pub(crate) async fn set_locale_with_state(
    state: &AppState,
    locale: String,
) -> Result<(), AppError> {
    state.services().await.set_locale(locale).await
}

pub(crate) async fn get_wrong_book_threshold_with_state(state: &AppState) -> Result<i64, AppError> {
    state.services().await.get_wrong_book_threshold().await
}

pub(crate) async fn set_wrong_book_threshold_with_state(
    state: &AppState,
    threshold: i64,
) -> Result<(), AppError> {
    state
        .services()
        .await
        .set_wrong_book_threshold(threshold)
        .await
}

pub(crate) async fn get_api_config_with_state(
    state: &AppState,
) -> Result<PublicApiConfig, AppError> {
    state.services().await.get_public_api_config().await
}

pub(crate) async fn set_api_config_with_state(
    state: &AppState,
    config: ApiConfig,
) -> Result<SuccessResult, AppError> {
    state.services().await.set_api_config(config).await?;
    Ok(SuccessResult::ok())
}

pub(crate) async fn list_api_profiles_with_state(
    state: &AppState,
) -> Result<Vec<PublicApiProfile>, AppError> {
    state.services().await.list_api_profiles().await
}

pub(crate) async fn save_api_profile_with_state(
    state: &AppState,
    input: SaveApiProfileInput,
) -> Result<PublicApiProfile, AppError> {
    state.services().await.save_api_profile(input).await
}

pub(crate) async fn activate_api_profile_with_state(
    state: &AppState,
    profile_id: String,
) -> Result<PublicApiConfig, AppError> {
    state
        .services()
        .await
        .activate_api_profile(&profile_id)
        .await
}

pub(crate) async fn delete_api_profile_with_state(
    state: &AppState,
    profile_id: String,
) -> Result<Vec<PublicApiProfile>, AppError> {
    state.services().await.delete_api_profile(&profile_id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn settings_get_theme(state: State<'_, AppState>) -> Result<String, AppError> {
    get_theme_with_state(state.inner()).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn settings_set_theme(state: State<'_, AppState>, theme: String) -> Result<(), AppError> {
    set_theme_with_state(state.inner(), theme).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn settings_get_locale(state: State<'_, AppState>) -> Result<String, AppError> {
    get_locale_with_state(state.inner()).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn settings_set_locale(
    state: State<'_, AppState>,
    locale: String,
) -> Result<(), AppError> {
    set_locale_with_state(state.inner(), locale).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn settings_get_wrong_book_threshold(
    state: State<'_, AppState>,
) -> Result<i64, AppError> {
    get_wrong_book_threshold_with_state(state.inner()).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn settings_set_wrong_book_threshold(
    state: State<'_, AppState>,
    threshold: i64,
) -> Result<(), AppError> {
    set_wrong_book_threshold_with_state(state.inner(), threshold).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn settings_get_api_config(
    state: State<'_, AppState>,
) -> Result<PublicApiConfig, AppError> {
    get_api_config_with_state(state.inner()).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, config), err)]
pub async fn settings_set_api_config(
    state: State<'_, AppState>,
    config: ApiConfig,
) -> Result<SuccessResult, AppError> {
    set_api_config_with_state(state.inner(), config).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn settings_list_api_profiles(
    state: State<'_, AppState>,
) -> Result<Vec<PublicApiProfile>, AppError> {
    list_api_profiles_with_state(state.inner()).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, input), err)]
pub async fn settings_save_api_profile(
    state: State<'_, AppState>,
    input: SaveApiProfileInput,
) -> Result<PublicApiProfile, AppError> {
    save_api_profile_with_state(state.inner(), input).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn settings_activate_api_profile(
    state: State<'_, AppState>,
    profile_id: String,
) -> Result<PublicApiConfig, AppError> {
    activate_api_profile_with_state(state.inner(), profile_id).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn settings_delete_api_profile(
    state: State<'_, AppState>,
    profile_id: String,
) -> Result<Vec<PublicApiProfile>, AppError> {
    delete_api_profile_with_state(state.inner(), profile_id).await
}

pub(crate) async fn get_auto_knowledge_ai_enabled_with_state(
    state: &AppState,
) -> Result<bool, AppError> {
    state.services().await.get_auto_knowledge_ai_enabled().await
}

pub(crate) async fn set_auto_knowledge_ai_enabled_with_state(
    state: &AppState,
    enabled: bool,
) -> Result<bool, AppError> {
    state
        .services()
        .await
        .set_auto_knowledge_ai_enabled(enabled)
        .await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn settings_get_auto_knowledge_ai_enabled(
    state: State<'_, AppState>,
) -> Result<bool, AppError> {
    get_auto_knowledge_ai_enabled_with_state(state.inner()).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn settings_set_auto_knowledge_ai_enabled(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<bool, AppError> {
    set_auto_knowledge_ai_enabled_with_state(state.inner(), enabled).await
}

#[derive(Debug, Clone, Default, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase", default)]
pub struct TestApiConfigInput {
    #[specta(optional)]
    pub api_key: String,
    #[specta(optional)]
    pub api_url: String,
    #[specta(optional)]
    pub model_id: String,
    #[specta(optional)]
    pub provider: String,
    #[specta(optional)]
    pub profile_id: Option<String>,
}

pub fn merge_test_api_config(
    saved: ApiConfig,
    override_cfg: Option<TestApiConfigInput>,
) -> ApiConfig {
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
    ApiConfig {
        api_key: pick(override_cfg.api_key, saved.api_key),
        api_url: pick(override_cfg.api_url, saved.api_url),
        model_id: pick(override_cfg.model_id, saved.model_id),
        provider: pick(override_cfg.provider, saved.provider),
    }
}

/// 解析并校验测试连接配置：
/// - 复用已保存密钥（`override_cfg.api_key` 为空）时，严禁把密钥发送到与该密钥归属地址不同源的 URL；
/// - 显式传入新密钥时，仍强制校验目标 URL 为合法 HTTP/HTTPS 地址。
pub fn resolve_test_api_config(
    saved: ApiConfig,
    override_cfg: Option<TestApiConfigInput>,
) -> Result<ApiConfig, AppError> {
    let has_explicit_key = override_cfg
        .as_ref()
        .is_some_and(|cfg| !cfg.api_key.trim().is_empty());
    let saved_url = saved.api_url.clone();
    let mut effective = merge_test_api_config(saved, override_cfg);

    let validated_url = if has_explicit_key {
        super::ai_proxy::validate_proxy_target_url(&effective.api_url, &effective.api_url)?
    } else {
        super::ai_proxy::validate_proxy_target_url(&effective.api_url, &saved_url)?
    };
    effective.api_url = validated_url.as_str().trim_end_matches('/').to_string();
    Ok(effective)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ApiConnectionResult {
    pub success: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub message: Option<String>,
}

pub async fn test_api_connection_with_state(
    state: &AppState,
    config: Option<TestApiConfigInput>,
) -> Result<ApiConnectionResult, AppError> {
    let services = state.services().await;
    let saved = match config
        .as_ref()
        .and_then(|c| c.profile_id.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(profile_id) => services.get_profile_api_config_internal(profile_id).await?,
        None => services.get_api_config_internal().await?,
    };
    let effective = resolve_test_api_config(saved, config)?;
    let provider = effective.provider.clone();
    let raw = crate::ai::test_connection_with_provider(
        &ai_config_from_domain(effective),
        provider.as_str(),
    )
    .await
    .map_err(AppError::ai)?;
    serde_json::from_value::<ApiConnectionResult>(raw)
        .map_err(|err| AppError::ai(format!("解析连接测试响应失败: {err}")))
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, config), err)]
pub async fn settings_test_api_connection(
    state: State<'_, AppState>,
    config: Option<TestApiConfigInput>,
) -> Result<ApiConnectionResult, AppError> {
    test_api_connection_with_state(state.inner(), config).await
}

pub(crate) async fn legacy_status_with_state(
    state: &AppState,
) -> Result<LegacyDatabaseStatus, AppError> {
    let candidates = legacy_database_candidates(state.db_path());
    Ok(legacy_database_status(state.db_path(), &candidates).await?)
}

pub(crate) async fn replace_from_legacy_with_state(
    state: &AppState,
    legacy_path: String,
    confirmation: String,
) -> Result<LegacyDatabaseReplaceResult, AppError> {
    let candidates = legacy_database_candidates(state.db_path());
    state
        .replace_from_legacy(Path::new(&legacy_path), &candidates, &confirmation)
        .await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn migration_get_legacy_status(
    state: State<'_, AppState>,
) -> Result<LegacyDatabaseStatus, AppError> {
    legacy_status_with_state(state.inner()).await
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, legacy_path, confirmation), err)]
pub async fn migration_backup_and_replace_from_legacy(
    state: State<'_, AppState>,
    legacy_path: String,
    confirmation: String,
) -> Result<LegacyDatabaseReplaceResult, AppError> {
    replace_from_legacy_with_state(state.inner(), legacy_path, confirmation).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_api_config_does_not_expose_full_api_key() {
        let raw_key = "token-test-1234567890abcdef".to_string();
        let public_config = public_api_config_from_domain(ApiConfig {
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
    fn resolve_test_api_config_blocks_cross_origin_override_when_reusing_saved_key() {
        let saved = ApiConfig {
            api_key: "saved-secret-key".to_string(),
            api_url: "https://api.openai.com".to_string(),
            model_id: "gpt-4o-mini".to_string(),
            provider: "openai".to_string(),
        };

        let err = resolve_test_api_config(
            saved.clone(),
            Some(TestApiConfigInput {
                api_key: "   ".to_string(),
                api_url: "https://attacker.example.com".to_string(),
                model_id: "deepseek-chat".to_string(),
                provider: "deepseek".to_string(),
                profile_id: None,
            }),
        )
        .expect_err("留空 Key 并覆盖为不同源 URL 必须被拒绝");
        assert!(err.message.contains("域名不一致"));

        let same_origin = resolve_test_api_config(
            saved.clone(),
            Some(TestApiConfigInput {
                api_key: "".to_string(),
                api_url: "https://api.openai.com/v1?key=placeholder&foo=bar".to_string(),
                model_id: "gpt-4o".to_string(),
                provider: "openai".to_string(),
                profile_id: None,
            }),
        )
        .expect("同源路径与模型覆盖应允许复用已保存 Key");
        assert_eq!(same_origin.api_key, "saved-secret-key");
        assert_eq!(same_origin.api_url, "https://api.openai.com/v1?foo=bar");
        assert_eq!(same_origin.model_id, "gpt-4o");

        let untouched = resolve_test_api_config(saved, None).unwrap();
        assert_eq!(untouched.api_url, "https://api.openai.com");
        assert_eq!(untouched.model_id, "gpt-4o-mini");
    }

    #[test]
    fn resolve_test_api_config_allows_new_origin_only_with_explicit_key_and_http_scheme() {
        let saved = ApiConfig {
            api_key: "saved-secret-key".to_string(),
            api_url: "https://api.openai.com".to_string(),
            model_id: "gpt-4o".to_string(),
            provider: "openai".to_string(),
        };

        let switched = resolve_test_api_config(
            saved.clone(),
            Some(TestApiConfigInput {
                api_key: "  temp-test-key  ".to_string(),
                api_url: "https://api.deepseek.com/v1".to_string(),
                model_id: "deepseek-chat".to_string(),
                provider: "deepseek".to_string(),
                profile_id: None,
            }),
        )
        .expect("显式提供新 Key 时应允许测试新地址");
        assert_eq!(switched.api_key, "temp-test-key");
        assert_eq!(switched.api_url, "https://api.deepseek.com/v1");

        let bad_scheme = resolve_test_api_config(
            saved,
            Some(TestApiConfigInput {
                api_key: "temp-test-key".to_string(),
                api_url: "file:///etc/passwd".to_string(),
                model_id: "".to_string(),
                provider: "".to_string(),
                profile_id: None,
            }),
        );
        assert!(bad_scheme.is_err());
    }
}
