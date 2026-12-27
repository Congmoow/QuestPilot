use std::sync::atomic::{AtomicU64, Ordering};

use qp_domain::{
    ApiConfig, AppError, DomainError, ErrorCode, default_if_blank, validate_non_blank,
};
use serde::{Deserialize, Serialize};

use crate::ports::{Clock, SecretStore};

use super::AppServices;

const SETTINGS_API_PROFILES_KEY: &str = "ai_api_profiles";
const SETTINGS_ACTIVE_PROFILE_ID_KEY: &str = "ai_active_profile_id";
static PROFILE_ID_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PublicApiConfig {
    pub api_key: String,
    pub api_key_preview: String,
    pub has_api_key: bool,
    pub api_url: String,
    pub model_id: String,
    pub provider: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PublicApiProfile {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub api_url: String,
    pub model_id: String,
    pub api_key_preview: String,
    pub has_api_key: bool,
    pub is_active: bool,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SaveApiProfileInput {
    #[serde(default)]
    #[specta(optional)]
    pub id: Option<String>,
    pub name: String,
    pub provider: String,
    pub api_url: String,
    pub model_id: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    #[specta(optional)]
    pub copy_key_from_profile_id: Option<String>,
    #[serde(default)]
    #[specta(optional)]
    pub activate: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredApiProfile {
    id: String,
    name: String,
    provider: String,
    api_url: String,
    model_id: String,
    updated_at: String,
}

fn profile_secret_account(profile_id: &str) -> String {
    format!("ai_api_key_profile_{profile_id}")
}

fn generate_profile_id(clock: &dyn Clock) -> String {
    let seq = PROFILE_ID_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("profile-{}-{seq}", clock.now_unix_millis())
}

fn provider_display_name(provider: &str) -> &str {
    match provider.trim() {
        "openai" => "OpenAI",
        "anthropic" => "Claude",
        "gemini" => "Gemini",
        "deepseek" => "DeepSeek",
        "qwen" => "通义千问",
        "zhipu" => "智谱 GLM",
        "moonshot" => "Kimi",
        _ => "自定义",
    }
}

fn resolve_profile_name(raw_name: &str, provider: &str, model_id: &str) -> String {
    let trimmed = raw_name.trim();
    if !trimmed.is_empty() {
        return trimmed.chars().take(48).collect();
    }
    let label = provider_display_name(provider);
    let model = model_id.trim();
    if model.is_empty() {
        format!("{label} 配置")
    } else {
        format!("{label} · {model}")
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

impl AppServices {
    /// 显式迁移历史 SQLite 明文 API Key 与旧版单套 API 配置到密钥库与多方案表。
    /// 仅供应用启动（`AppState::initialize`）及写入边界显式调用，不在任何纯读路径触发。
    pub async fn migrate_legacy_api_config_if_needed(&self) -> Result<(), AppError> {
        let _guard = self.profile_lock.lock().await;
        self.migrate_legacy_api_config_locked().await
    }

    async fn migrate_legacy_api_config_locked(&self) -> Result<(), AppError> {
        // 1. 迁移 SQLite 明文 ai_api_key
        let keyring_key = self.secrets.try_read_api_key()?;
        let previous_main_key = keyring_key.clone();
        let legacy_sql_key = self
            .ports
            .settings
            .get_setting("ai_api_key")
            .await?
            .unwrap_or_default()
            .trim()
            .to_string();

        match keyring_key {
            Some(_) => {
                if !legacy_sql_key.is_empty() {
                    self.ports
                        .settings
                        .apply_settings_batch(&[], &["ai_api_key"])
                        .await?;
                }
            }
            None => {
                if !legacy_sql_key.is_empty() {
                    match self.secrets.write_api_key(&legacy_sql_key) {
                        Ok(()) => {
                            tracing::info!("已将历史 SQLite 明文 API Key 迁入系统密钥库并清除明文");
                            if let Err(db_err) = self
                                .ports
                                .settings
                                .apply_settings_batch(&[], &["ai_api_key"])
                                .await
                            {
                                if let Err(_rollback_err) =
                                    restore_main_secret(self.secrets.as_ref(), previous_main_key)
                                {
                                    return Err(compensation_failure("迁移 API Key"));
                                }
                                return Err(db_err.into());
                            }
                        }
                        Err(err) => {
                            tracing::warn!("迁移历史 API Key 至系统密钥库失败: {err}");
                        }
                    }
                }
            }
        }

        // 2. 若未初始化多方案表或激活 ID 失效，则一次性纳管
        let profiles = self.load_raw_profiles().await?;
        let active_id = self
            .ports
            .settings
            .get_setting(SETTINGS_ACTIVE_PROFILE_ID_KEY)
            .await?
            .filter(|s| !s.trim().is_empty());

        if profiles.is_empty() {
            let existing_url = self.ports.settings.get_setting("ai_api_url").await?;
            let existing_model = self.ports.settings.get_setting("ai_model_id").await?;
            let existing_provider = self.ports.settings.get_setting("ai_provider").await?;
            let existing_key = self.read_effective_api_key().await?;
            let has_legacy_cfg = existing_url
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
                || existing_model
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty())
                || existing_provider
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty())
                || !legacy_sql_key.is_empty();

            if has_legacy_cfg {
                let id = "profile-default".to_string();
                let provider = existing_provider
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "custom".to_string());
                let api_url = existing_url
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "https://api.openai.com".to_string());
                let model_id = existing_model
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "gpt-4o-mini".to_string());
                let name = resolve_profile_name("", &provider, &model_id);
                let profile_slot = profile_secret_account(&id);
                let previous_profile_key = self.secrets.try_read_named_secret(&profile_slot)?;
                if !existing_key.trim().is_empty()
                    && previous_profile_key.is_none()
                    && let Err(err) = self
                        .secrets
                        .write_named_secret(&profile_slot, existing_key.trim())
                {
                    if let Some(_rollback_err) = restore_profile_secrets(
                        self.secrets.as_ref(),
                        None,
                        Some((profile_slot.as_str(), previous_profile_key.clone())),
                    ) {
                        return Err(compensation_failure("纳管历史 API 配置"));
                    }
                    return Err(err.into());
                }
                let initialized = vec![StoredApiProfile {
                    id: id.clone(),
                    name,
                    provider,
                    api_url,
                    model_id,
                    updated_at: self.clock.now_unix_millis().to_string(),
                }];
                let json = serde_json::to_string(&initialized)
                    .map_err(|e| DomainError::Config(format!("序列化 API 配置方案失败: {e}")))?;
                if let Err(db_err) = self
                    .ports
                    .settings
                    .apply_settings_batch(
                        &[
                            (SETTINGS_API_PROFILES_KEY, &json),
                            (SETTINGS_ACTIVE_PROFILE_ID_KEY, &id),
                        ],
                        &[],
                    )
                    .await
                {
                    if !existing_key.trim().is_empty()
                        && previous_profile_key.is_none()
                        && let Err(_rollback_err) = restore_named_secret(
                            self.secrets.as_ref(),
                            &profile_slot,
                            previous_profile_key,
                        )
                    {
                        return Err(compensation_failure("纳管历史 API 配置"));
                    }
                    return Err(db_err.into());
                }
            }
        } else if active_id
            .as_deref()
            .is_none_or(|id| !profiles.iter().any(|p| p.id == id))
        {
            let first_id = profiles[0].id.clone();
            self.ports
                .settings
                .apply_settings_batch(&[(SETTINGS_ACTIVE_PROFILE_ID_KEY, &first_id)], &[])
                .await?;
        }

        Ok(())
    }

    async fn read_effective_api_key(&self) -> Result<String, AppError> {
        if let Some(key) = self.secrets.try_read_api_key()? {
            return Ok(key);
        }
        let legacy = self
            .ports
            .settings
            .get_setting("ai_api_key")
            .await?
            .unwrap_or_default()
            .trim()
            .to_string();
        Ok(legacy)
    }

    /// 读取完整 API 配置（纯读，绝不修改 SQLite 或系统密钥库）。
    pub async fn get_api_config_internal(&self) -> Result<ApiConfig, AppError> {
        let _guard = self.profile_lock.lock().await;
        self.get_api_config_internal_locked().await
    }

    async fn get_api_config_internal_locked(&self) -> Result<ApiConfig, AppError> {
        let profiles = self.load_raw_profiles().await?;
        if !profiles.is_empty() {
            let active_id = self
                .ports
                .settings
                .get_setting(SETTINGS_ACTIVE_PROFILE_ID_KEY)
                .await?
                .filter(|id| !id.trim().is_empty());
            let profile = active_id
                .as_deref()
                .and_then(|id| profiles.iter().find(|profile| profile.id == id))
                .or_else(|| profiles.first());
            if let Some(profile) = profile {
                let api_key = self
                    .secrets
                    .try_read_named_secret(&profile_secret_account(&profile.id))?
                    .unwrap_or_default();
                return Ok(ApiConfig {
                    api_key,
                    api_url: profile.api_url.clone(),
                    model_id: profile.model_id.clone(),
                    provider: profile.provider.clone(),
                });
            }
        }
        let api_url = self.ports.settings.get_setting("ai_api_url").await?;
        let model_id = self.ports.settings.get_setting("ai_model_id").await?;
        let provider = self.ports.settings.get_setting("ai_provider").await?;
        let legacy_sql_key = self.ports.settings.get_setting("ai_api_key").await?;
        let has_persisted_config = [
            api_url.as_deref(),
            model_id.as_deref(),
            provider.as_deref(),
            legacy_sql_key.as_deref(),
        ]
        .into_iter()
        .flatten()
        .any(|value| !value.trim().is_empty());
        let api_key = if has_persisted_config {
            self.read_effective_api_key().await?
        } else {
            String::new()
        };
        Ok(ApiConfig {
            api_key,
            api_url: api_url.unwrap_or_else(|| "https://api.openai.com".to_string()),
            model_id: model_id.unwrap_or_else(|| "gpt-3.5-turbo".to_string()),
            provider: provider.unwrap_or_else(|| "custom".to_string()),
        })
    }

    /// 读取脱敏后的 API 配置（纯读，绝不修改 SQLite 或系统密钥库）。
    pub async fn get_public_api_config(&self) -> Result<PublicApiConfig, AppError> {
        let _guard = self.profile_lock.lock().await;
        self.get_public_api_config_locked().await
    }

    async fn get_public_api_config_locked(&self) -> Result<PublicApiConfig, AppError> {
        let cfg = self.get_api_config_internal_locked().await?;
        let trimmed = cfg.api_key.trim().to_string();
        Ok(PublicApiConfig {
            api_key: String::new(),
            api_key_preview: mask_api_key(&trimmed),
            has_api_key: !trimmed.is_empty(),
            api_url: cfg.api_url,
            model_id: cfg.model_id,
            provider: cfg.provider,
        })
    }

    /// 保存 API 配置：非空密钥**仅写入系统密钥库**并原子提交所有 SQLite 设置项。
    pub async fn set_api_config(&self, config: ApiConfig) -> Result<(), AppError> {
        let _guard = self.profile_lock.lock().await;
        self.migrate_legacy_api_config_locked().await?;

        let trimmed_key = config.api_key.trim();
        let resolved_url = default_if_blank(&config.api_url, "https://api.openai.com");
        let resolved_model = default_if_blank(&config.model_id, "gpt-3.5-turbo");
        let resolved_provider = default_if_blank(&config.provider, "custom");

        let active_id = self
            .ports
            .settings
            .get_setting(SETTINGS_ACTIVE_PROFILE_ID_KEY)
            .await?;
        let mut stored_profiles = if active_id.is_some() {
            Some(self.load_raw_profiles().await?)
        } else {
            None
        };
        let active_profile_exists = active_id
            .as_deref()
            .zip(stored_profiles.as_deref())
            .is_some_and(|(id, list)| list.iter().any(|p| p.id == id));

        // 准备 SQLite 原子批写内容
        let updated_profiles_json = if let Some(ref id) = active_id
            && let Some(ref mut stored) = stored_profiles
            && let Some(item) = stored.iter_mut().find(|p| p.id == *id)
        {
            item.provider = resolved_provider.clone();
            item.api_url = resolved_url.clone();
            item.model_id = resolved_model.clone();
            item.updated_at = self.clock.now_unix_millis().to_string();
            Some(
                serde_json::to_string(stored)
                    .map_err(|e| DomainError::Config(format!("序列化 API 配置方案失败: {e}")))?,
            )
        } else {
            None
        };

        let mut upserts = vec![
            ("ai_api_url", resolved_url.as_str()),
            ("ai_model_id", resolved_model.as_str()),
            ("ai_provider", resolved_provider.as_str()),
        ];
        if let Some(ref json) = updated_profiles_json {
            upserts.push((SETTINGS_API_PROFILES_KEY, json.as_str()));
        }
        let deletes: &[&str] = if !trimmed_key.is_empty() {
            &["ai_api_key"]
        } else {
            &[]
        };

        // 若有新密钥，先写入密钥库并准备回滚闭包，再一次性原子更新 SQLite
        if !trimmed_key.is_empty() {
            let prev_main = self.secrets.try_read_api_key()?;
            let prev_profile_key = if active_profile_exists && let Some(id) = active_id.as_deref() {
                let slot = profile_secret_account(id);
                let prev = self.secrets.try_read_named_secret(&slot)?;
                if let Err(err) = self.secrets.write_named_secret(&slot, trimmed_key) {
                    if let Some(_rollback_err) = restore_profile_secrets(
                        self.secrets.as_ref(),
                        None,
                        Some((slot.as_str(), prev.clone())),
                    ) {
                        return Err(compensation_failure("更新 API 配置"));
                    }
                    return Err(err.into());
                }
                Some((slot, prev))
            } else {
                None
            };
            if let Err(err) = self.secrets.write_api_key(trimmed_key) {
                if let Some(_rollback_err) = restore_profile_secrets(
                    self.secrets.as_ref(),
                    Some(prev_main.clone()),
                    prev_profile_key
                        .as_ref()
                        .map(|(slot, prev)| (slot.as_str(), prev.clone())),
                ) {
                    return Err(compensation_failure("更新 API 配置"));
                }
                return Err(err.into());
            }

            if let Err(db_err) = self
                .ports
                .settings
                .apply_settings_batch(&upserts, deletes)
                .await
            {
                if let Some(_rollback_err) = restore_profile_secrets(
                    self.secrets.as_ref(),
                    Some(prev_main),
                    prev_profile_key
                        .as_ref()
                        .map(|(slot, prev)| (slot.as_str(), prev.clone())),
                ) {
                    return Err(compensation_failure("更新 API 配置"));
                }
                return Err(db_err.into());
            }
        } else {
            self.ports
                .settings
                .apply_settings_batch(&upserts, deletes)
                .await?;
        }

        if let Err(err) = self
            .ports
            .settings
            .add_operation_log("更改设置", "更新 AI API 配置")
            .await
        {
            tracing::warn!(error = %err, "AI API 配置已更新，但操作日志写入失败");
        }
        Ok(())
    }

    // ==================== 多套 AI API 配置方案 ====================

    async fn load_raw_profiles(&self) -> Result<Vec<StoredApiProfile>, AppError> {
        let raw = self
            .ports
            .settings
            .get_setting(SETTINGS_API_PROFILES_KEY)
            .await?;
        let Some(text) = raw.filter(|s| !s.trim().is_empty()) else {
            return Ok(Vec::new());
        };
        serde_json::from_str::<Vec<StoredApiProfile>>(&text)
            .map_err(|_| DomainError::Corrupted("API 配置方案存储格式损坏".to_string()).into())
    }

    /// 纯读获取当前配置方案列表与激活 ID（不落盘、不写密钥库）。
    async fn read_profiles_state(
        &self,
    ) -> Result<(Vec<StoredApiProfile>, Option<String>, bool), AppError> {
        let profiles = self.load_raw_profiles().await?;
        let active_id = self
            .ports
            .settings
            .get_setting(SETTINGS_ACTIVE_PROFILE_ID_KEY)
            .await?
            .filter(|s| !s.trim().is_empty());

        if profiles.is_empty() {
            let existing_url = self.ports.settings.get_setting("ai_api_url").await?;
            let existing_model = self.ports.settings.get_setting("ai_model_id").await?;
            let existing_provider = self.ports.settings.get_setting("ai_provider").await?;
            let legacy_sql_key = self.ports.settings.get_setting("ai_api_key").await?;
            let has_legacy_cfg = existing_url
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
                || existing_model
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty())
                || existing_provider
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty())
                || legacy_sql_key
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty());

            if has_legacy_cfg {
                let id = "profile-default".to_string();
                let provider = existing_provider
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "custom".to_string());
                let api_url = existing_url
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "https://api.openai.com".to_string());
                let model_id = existing_model
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "gpt-4o-mini".to_string());
                let name = resolve_profile_name("", &provider, &model_id);
                let synthetic = vec![StoredApiProfile {
                    id: id.clone(),
                    name,
                    provider,
                    api_url,
                    model_id,
                    updated_at: String::new(),
                }];
                return Ok((synthetic, Some(id), true));
            }
            return Ok((Vec::new(), None, false));
        }

        let resolved_active = if active_id
            .as_deref()
            .is_some_and(|id| profiles.iter().any(|p| p.id == id))
        {
            active_id
        } else {
            Some(profiles[0].id.clone())
        };
        Ok((profiles, resolved_active, false))
    }

    fn to_public_profile(
        &self,
        profile: &StoredApiProfile,
        active_id: Option<&str>,
        legacy_fallback_key: Option<&str>,
    ) -> Result<PublicApiProfile, AppError> {
        let key = self
            .secrets
            .try_read_named_secret(&profile_secret_account(&profile.id))?
            .filter(|s| !s.trim().is_empty())
            .or_else(|| legacy_fallback_key.map(str::to_string))
            .unwrap_or_default();
        let trimmed = key.trim();
        Ok(PublicApiProfile {
            id: profile.id.clone(),
            name: profile.name.clone(),
            provider: profile.provider.clone(),
            api_url: profile.api_url.clone(),
            model_id: profile.model_id.clone(),
            api_key_preview: mask_api_key(trimmed),
            has_api_key: !trimmed.is_empty(),
            is_active: active_id == Some(profile.id.as_str()),
            updated_at: profile.updated_at.clone(),
        })
    }

    pub async fn list_api_profiles(&self) -> Result<Vec<PublicApiProfile>, AppError> {
        let _guard = self.profile_lock.lock().await;
        self.list_api_profiles_locked().await
    }

    async fn list_api_profiles_locked(&self) -> Result<Vec<PublicApiProfile>, AppError> {
        let (profiles, active_id, is_synthetic) = self.read_profiles_state().await?;
        let fallback_key = if is_synthetic {
            Some(self.read_effective_api_key().await?)
        } else {
            None
        };
        profiles
            .iter()
            .map(|p| self.to_public_profile(p, active_id.as_deref(), fallback_key.as_deref()))
            .collect()
    }

    pub fn get_profile_api_key_internal(&self, profile_id: &str) -> Option<String> {
        let trimmed = profile_id.trim();
        if trimmed.is_empty() {
            return None;
        }
        self.secrets
            .read_named_secret(&profile_secret_account(trimmed))
    }

    /// 读取指定配置方案的完整配置（纯读，不存在时返回 `NotFound`）。
    pub async fn get_profile_api_config_internal(
        &self,
        profile_id: &str,
    ) -> Result<ApiConfig, AppError> {
        let _guard = self.profile_lock.lock().await;
        self.get_profile_api_config_internal_locked(profile_id)
            .await
    }

    async fn get_profile_api_config_internal_locked(
        &self,
        profile_id: &str,
    ) -> Result<ApiConfig, AppError> {
        let trimmed = validate_non_blank(
            profile_id,
            ErrorCode::ValidationFailed,
            "配置方案 ID 不能为空",
        )?;
        let (profiles, _, is_synthetic) = self.read_profiles_state().await?;
        let Some(profile) = profiles.into_iter().find(|p| p.id == trimmed) else {
            return Err(DomainError::not_found(
                ErrorCode::NotFound,
                format!("未找到指定 API 配置方案：{trimmed}"),
            )
            .into());
        };
        let mut api_key = self
            .secrets
            .try_read_named_secret(&profile_secret_account(&profile.id))?
            .unwrap_or_default();
        if api_key.trim().is_empty() && is_synthetic {
            api_key = self.read_effective_api_key().await?;
        }
        Ok(ApiConfig {
            api_key,
            api_url: profile.api_url,
            model_id: profile.model_id,
            provider: profile.provider,
        })
    }

    pub async fn save_api_profile(
        &self,
        input: SaveApiProfileInput,
    ) -> Result<PublicApiProfile, AppError> {
        let _guard = self.profile_lock.lock().await;
        self.migrate_legacy_api_config_locked().await?;
        let previous_main_key = self.secrets.try_read_api_key()?;

        let mut profiles = self.load_raw_profiles().await?;
        let active_id = self
            .ports
            .settings
            .get_setting(SETTINGS_ACTIVE_PROFILE_ID_KEY)
            .await?
            .filter(|s| !s.trim().is_empty());

        let api_url = validate_non_blank(
            &input.api_url,
            ErrorCode::ValidationFailed,
            "API 地址不能为空",
        )?;
        let provider = default_if_blank(&input.provider, "custom");
        let model_id = default_if_blank(&input.model_id, "gpt-4o-mini");
        let name = resolve_profile_name(&input.name, &provider, &model_id);
        let trimmed_key = input.api_key.trim().to_string();
        let now = self.clock.now_unix_millis().to_string();

        let requested_id = input
            .id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let (target_id, is_update) = match requested_id {
            Some(id) if profiles.iter().any(|p| p.id == id) => (id, true),
            _ => (generate_profile_id(self.clock.as_ref()), false),
        };

        let secret_slot = profile_secret_account(&target_id);
        let key_to_write = if !trimmed_key.is_empty() {
            Some(trimmed_key)
        } else if !is_update
            && let Some(src_id) = input
                .copy_key_from_profile_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            && profiles.iter().any(|profile| profile.id == src_id)
        {
            self.secrets
                .try_read_named_secret(&profile_secret_account(src_id))?
        } else {
            None
        };

        let updated_profile = StoredApiProfile {
            id: target_id.clone(),
            name: name.clone(),
            provider,
            api_url,
            model_id,
            updated_at: now,
        };

        if let Some(existing) = profiles.iter_mut().find(|p| p.id == target_id) {
            *existing = updated_profile.clone();
        } else {
            profiles.push(updated_profile.clone());
        }

        let should_activate = input.activate.unwrap_or(true)
            || active_id.as_deref() == Some(target_id.as_str())
            || profiles.len() == 1;

        let profiles_json = serde_json::to_string(&profiles)
            .map_err(|e| DomainError::Config(format!("序列化 API 配置方案失败: {e}")))?;

        let mut upserts = vec![(SETTINGS_API_PROFILES_KEY, profiles_json.as_str())];
        let deletes: &[&str] = if should_activate {
            upserts.push((SETTINGS_ACTIVE_PROFILE_ID_KEY, updated_profile.id.as_str()));
            upserts.push(("ai_api_url", updated_profile.api_url.as_str()));
            upserts.push(("ai_model_id", updated_profile.model_id.as_str()));
            upserts.push(("ai_provider", updated_profile.provider.as_str()));
            &["ai_api_key"]
        } else {
            &[]
        };

        // 先写入密钥库槽位（失败不污染 SQLite），再原子提交 SQLite（失败回滚密钥槽位）
        let prev_slot_key = if let Some(ref key) = key_to_write {
            let prev = self.secrets.try_read_named_secret(&secret_slot)?;
            if let Err(err) = self.secrets.write_named_secret(&secret_slot, key) {
                if let Some(_rollback_err) = restore_profile_secrets(
                    self.secrets.as_ref(),
                    None,
                    Some((secret_slot.as_str(), prev.clone())),
                ) {
                    return Err(compensation_failure("保存 API 配置"));
                }
                return Err(err.into());
            }
            Some(prev)
        } else {
            None
        };

        if should_activate {
            let effective_key = match self.secrets.try_read_named_secret(&secret_slot) {
                Ok(key) => key,
                Err(read_err) => {
                    if let Some(_rollback_err) = restore_profile_secrets(
                        self.secrets.as_ref(),
                        Some(previous_main_key.clone()),
                        prev_slot_key
                            .as_ref()
                            .map(|prev| (secret_slot.as_str(), prev.clone())),
                    ) {
                        return Err(compensation_failure("保存 API 配置"));
                    }
                    return Err(read_err.into());
                }
            };
            let main_key_result = match effective_key {
                Some(key) if !key.trim().is_empty() => self.secrets.write_api_key(key.trim()),
                _ => self.secrets.delete_api_key(),
            };
            if let Err(secret_err) = main_key_result {
                if let Some(_rollback_err) = restore_profile_secrets(
                    self.secrets.as_ref(),
                    Some(previous_main_key.clone()),
                    prev_slot_key
                        .as_ref()
                        .map(|prev| (secret_slot.as_str(), prev.clone())),
                ) {
                    return Err(compensation_failure("保存 API 配置"));
                }
                return Err(secret_err.into());
            }
        }

        let public_profile = match self.to_public_profile(
            &updated_profile,
            if should_activate {
                Some(target_id.as_str())
            } else {
                active_id.as_deref()
            },
            None,
        ) {
            Ok(profile) => profile,
            Err(read_err) => {
                if let Some(_rollback_err) = restore_profile_secrets(
                    self.secrets.as_ref(),
                    if should_activate {
                        Some(previous_main_key.clone())
                    } else {
                        None
                    },
                    prev_slot_key
                        .as_ref()
                        .map(|prev| (secret_slot.as_str(), prev.clone())),
                ) {
                    return Err(compensation_failure("保存 API 配置"));
                }
                return Err(read_err);
            }
        };

        if let Err(db_err) = self
            .ports
            .settings
            .apply_settings_batch(&upserts, deletes)
            .await
        {
            if let Some(_rollback_err) = restore_profile_secrets(
                self.secrets.as_ref(),
                if should_activate {
                    Some(previous_main_key)
                } else {
                    None
                },
                prev_slot_key
                    .as_ref()
                    .map(|prev| (secret_slot.as_str(), prev.clone())),
            ) {
                return Err(compensation_failure("保存 API 配置"));
            }
            return Err(db_err.into());
        }

        if let Err(err) = self
            .ports
            .settings
            .add_operation_log(
                "更改设置",
                &format!(
                    "{} AI API 配置方案：{}",
                    if is_update { "更新" } else { "新建" },
                    name
                ),
            )
            .await
        {
            tracing::warn!(error = %err, "API 配置已保存，但操作日志写入失败");
        }

        Ok(public_profile)
    }

    pub async fn activate_api_profile(
        &self,
        profile_id: &str,
    ) -> Result<PublicApiConfig, AppError> {
        let _guard = self.profile_lock.lock().await;
        self.migrate_legacy_api_config_locked().await?;
        let previous_main_key = self.secrets.try_read_api_key()?;

        let trimmed_id = validate_non_blank(
            profile_id,
            ErrorCode::ValidationFailed,
            "配置方案 ID 不能为空",
        )?;
        let profiles = self.load_raw_profiles().await?;
        let Some(target) = profiles.iter().find(|p| p.id == trimmed_id) else {
            return Err(DomainError::not_found(
                ErrorCode::NotFound,
                format!("未找到指定 API 配置方案：{trimmed_id}"),
            )
            .into());
        };

        let profile_key = self
            .secrets
            .try_read_named_secret(&profile_secret_account(&target.id))?;
        let public_config = {
            let key = profile_key.clone().unwrap_or_default();
            PublicApiConfig {
                api_key: String::new(),
                api_key_preview: mask_api_key(&key),
                has_api_key: !key.trim().is_empty(),
                api_url: target.api_url.clone(),
                model_id: target.model_id.clone(),
                provider: target.provider.clone(),
            }
        };
        let main_key_result = match profile_key {
            Some(key) if !key.trim().is_empty() => self.secrets.write_api_key(key.trim()),
            _ => self.secrets.delete_api_key(),
        };
        if let Err(secret_err) = main_key_result {
            if let Err(_rollback_err) =
                restore_main_secret(self.secrets.as_ref(), previous_main_key.clone())
            {
                return Err(compensation_failure("切换 API 配置"));
            }
            return Err(secret_err.into());
        }

        if let Err(db_err) = self
            .ports
            .settings
            .apply_settings_batch(
                &[
                    (SETTINGS_ACTIVE_PROFILE_ID_KEY, target.id.as_str()),
                    ("ai_api_url", target.api_url.as_str()),
                    ("ai_model_id", target.model_id.as_str()),
                    ("ai_provider", target.provider.as_str()),
                ],
                &["ai_api_key"],
            )
            .await
        {
            if let Err(_rollback_err) =
                restore_main_secret(self.secrets.as_ref(), previous_main_key)
            {
                return Err(compensation_failure("切换 API 配置"));
            }
            return Err(db_err.into());
        }

        if let Err(err) = self
            .ports
            .settings
            .add_operation_log(
                "更改设置",
                &format!("切换 AI API 配置方案：{}", target.name),
            )
            .await
        {
            tracing::warn!(error = %err, "API 配置已切换，但操作日志写入失败");
        }
        Ok(public_config)
    }

    pub async fn delete_api_profile(
        &self,
        profile_id: &str,
    ) -> Result<Vec<PublicApiProfile>, AppError> {
        let _guard = self.profile_lock.lock().await;
        self.migrate_legacy_api_config_locked().await?;

        let trimmed_id = validate_non_blank(
            profile_id,
            ErrorCode::ValidationFailed,
            "配置方案 ID 不能为空",
        )?;
        let mut profiles = self.load_raw_profiles().await?;
        let active_id = self
            .ports
            .settings
            .get_setting(SETTINGS_ACTIVE_PROFILE_ID_KEY)
            .await?
            .filter(|s| !s.trim().is_empty());

        let Some(pos) = profiles.iter().position(|p| p.id == trimmed_id) else {
            return Err(DomainError::not_found(
                ErrorCode::NotFound,
                format!("未找到指定 API 配置方案：{trimmed_id}"),
            )
            .into());
        };
        let removed = profiles.remove(pos);
        let deleting_active = active_id.as_deref() == Some(removed.id.as_str());
        let next_active_profile = if deleting_active {
            profiles.first().cloned()
        } else {
            None
        };
        let next_active_id = if deleting_active {
            next_active_profile.as_ref().map(|p| p.id.clone())
        } else {
            active_id
        };

        let profiles_json = serde_json::to_string(&profiles)
            .map_err(|e| DomainError::Config(format!("序列化 API 配置方案失败: {e}")))?;
        let mut upserts = vec![(SETTINGS_API_PROFILES_KEY, profiles_json.as_str())];
        let deletes: &[&str] = if deleting_active {
            if let Some(ref first) = next_active_profile {
                upserts.push((SETTINGS_ACTIVE_PROFILE_ID_KEY, first.id.as_str()));
                upserts.push(("ai_api_url", first.api_url.as_str()));
                upserts.push(("ai_model_id", first.model_id.as_str()));
                upserts.push(("ai_provider", first.provider.as_str()));
                &["ai_api_key"]
            } else {
                &[
                    SETTINGS_ACTIVE_PROFILE_ID_KEY,
                    "ai_api_key",
                    "ai_api_url",
                    "ai_model_id",
                    "ai_provider",
                ]
            }
        } else {
            &[]
        };

        let removed_slot = profile_secret_account(&removed.id);
        let removed_key_snapshot = self.secrets.try_read_named_secret(&removed_slot)?;
        let previous_main_key = if deleting_active {
            Some(self.secrets.try_read_api_key()?)
        } else {
            None
        };

        // 先构造返回值，确保后续 SQLite 提交后无需再读密钥库。
        let public_profiles = profiles
            .iter()
            .map(|profile| self.to_public_profile(profile, next_active_id.as_deref(), None))
            .collect::<Result<Vec<_>, _>>()?;

        let next_main_key = if let Some(first) = next_active_profile.as_ref() {
            self.secrets
                .try_read_named_secret(&profile_secret_account(&first.id))?
        } else {
            None
        };

        if deleting_active {
            let main_key_result = match next_main_key {
                Some(key) if !key.trim().is_empty() => self.secrets.write_api_key(key.trim()),
                _ => self.secrets.delete_api_key(),
            };
            if let Err(secret_err) = main_key_result {
                if restore_profile_secrets(self.secrets.as_ref(), previous_main_key.clone(), None)
                    .is_some()
                {
                    return Err(compensation_failure("删除 API 配置"));
                }
                return Err(secret_err.into());
            }
        }

        if let Err(db_err) = self
            .ports
            .settings
            .apply_settings_batch(&upserts, deletes)
            .await
        {
            if restore_profile_secrets(self.secrets.as_ref(), previous_main_key, None).is_some() {
                return Err(compensation_failure("删除 API 配置"));
            }
            return Err(db_err.into());
        }

        if removed_key_snapshot.is_some()
            && self.secrets.delete_named_secret(&removed_slot).is_err()
        {
            tracing::warn!("API 配置已删除，但旧命名密钥槽清理失败");
        }
        if let Err(err) = self
            .ports
            .settings
            .add_operation_log(
                "更改设置",
                &format!("删除 AI API 配置方案：{}", removed.name),
            )
            .await
        {
            tracing::warn!(error = %err, "API 配置已删除，但操作日志写入失败");
        }

        Ok(public_profiles)
    }
}

fn restore_named_secret(
    secrets: &dyn SecretStore,
    slot: &str,
    prev: Option<String>,
) -> Result<(), DomainError> {
    match prev {
        Some(old) => secrets.write_named_secret(slot, &old),
        None => secrets.delete_named_secret(slot),
    }
}

fn restore_main_secret(secrets: &dyn SecretStore, prev: Option<String>) -> Result<(), DomainError> {
    match prev {
        Some(old) => secrets.write_api_key(&old),
        None => secrets.delete_api_key(),
    }
}

fn compensation_failure(operation: &str) -> AppError {
    AppError::new(
        ErrorCode::SecretStoreUnavailable,
        "SecretStore",
        format!("{operation}失败且密钥状态回滚失败，请检查系统密钥库后重试"),
    )
}

fn restore_profile_secrets(
    secrets: &dyn SecretStore,
    previous_main_key: Option<Option<String>>,
    slot: Option<(&str, Option<String>)>,
) -> Option<DomainError> {
    let mut first_error = None;
    if let Some(prev) = previous_main_key
        && let Err(err) = restore_main_secret(secrets, prev)
    {
        first_error = Some(err);
    }
    if let Some((slot, prev)) = slot
        && let Err(err) = restore_named_secret(secrets, slot, prev)
        && first_error.is_none()
    {
        first_error = Some(err);
    }
    first_error
}
