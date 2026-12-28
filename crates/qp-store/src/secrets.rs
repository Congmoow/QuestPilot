use std::collections::HashMap;
use std::sync::Mutex;

use qp_app::SecretStore;
use qp_domain::DomainError;

const KEYCHAIN_SERVICE: &str = "questpilot";
const KEYCHAIN_ACCOUNT: &str = "ai_api_key";

/// 生产环境系统密钥库实现（Windows Credential Manager / macOS Keychain）。
#[derive(Debug, Default)]
pub struct KeyringSecretStore;

impl SecretStore for KeyringSecretStore {
    fn read_api_key(&self) -> Option<String> {
        self.try_read_api_key().ok().flatten()
    }

    fn try_read_api_key(&self) -> Result<Option<String>, DomainError> {
        self.try_read_named_secret(KEYCHAIN_ACCOUNT)
    }

    fn write_api_key(&self, key: &str) -> Result<(), DomainError> {
        self.write_named_secret(KEYCHAIN_ACCOUNT, key)
    }

    fn delete_api_key(&self) -> Result<(), DomainError> {
        self.delete_named_secret(KEYCHAIN_ACCOUNT)
    }

    fn read_named_secret(&self, account: &str) -> Option<String> {
        self.try_read_named_secret(account).ok().flatten()
    }

    fn try_read_named_secret(&self, account: &str) -> Result<Option<String>, DomainError> {
        let entry = keyring::Entry::new(KEYCHAIN_SERVICE, account)
            .map_err(|e| DomainError::SecretStore(format!("初始化系统密钥库条目失败: {e}")))?;
        match entry.get_password() {
            Ok(key) => {
                let trimmed = key.trim();
                if trimmed.is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(trimmed.to_string()))
                }
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(DomainError::SecretStore(format!("读取系统密钥失败: {e}"))),
        }
    }

    fn write_named_secret(&self, account: &str, key: &str) -> Result<(), DomainError> {
        let entry = keyring::Entry::new(KEYCHAIN_SERVICE, account)
            .map_err(|e| DomainError::SecretStore(format!("初始化系统密钥库条目失败: {e}")))?;
        entry
            .set_password(key)
            .map_err(|e| DomainError::SecretStore(format!("写入系统密钥库失败: {e}")))?;
        if self.try_read_named_secret(account)?.as_deref() != Some(key) {
            return Err(DomainError::SecretStore(
                "系统密钥库写入回读校验失败，拒绝明文落盘".to_string(),
            ));
        }
        Ok(())
    }

    fn delete_named_secret(&self, account: &str) -> Result<(), DomainError> {
        let entry = keyring::Entry::new(KEYCHAIN_SERVICE, account)
            .map_err(|e| DomainError::SecretStore(format!("初始化系统密钥库条目失败: {e}")))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(DomainError::SecretStore(format!("删除系统密钥失败: {e}"))),
        }
    }
}

/// 测试用内存密钥库实现，避免污染宿主机 Windows 凭据管理器。
#[derive(Debug, Default)]
pub struct InMemorySecretStore {
    secrets: Mutex<HashMap<String, String>>,
}

impl InMemorySecretStore {
    pub fn new(initial: Option<String>) -> Self {
        let mut map = HashMap::new();
        if let Some(key) = initial.filter(|k| !k.trim().is_empty()) {
            map.insert(KEYCHAIN_ACCOUNT.to_string(), key);
        }
        Self {
            secrets: Mutex::new(map),
        }
    }
}

impl SecretStore for InMemorySecretStore {
    fn read_api_key(&self) -> Option<String> {
        self.read_named_secret(KEYCHAIN_ACCOUNT)
    }

    fn write_api_key(&self, key: &str) -> Result<(), DomainError> {
        self.write_named_secret(KEYCHAIN_ACCOUNT, key)
    }

    fn delete_api_key(&self) -> Result<(), DomainError> {
        self.delete_named_secret(KEYCHAIN_ACCOUNT)
    }

    fn read_named_secret(&self, account: &str) -> Option<String> {
        self.try_read_named_secret(account).ok().flatten()
    }

    fn try_read_named_secret(&self, account: &str) -> Result<Option<String>, DomainError> {
        Ok(self
            .secrets
            .lock()
            .map_err(|e| DomainError::SecretStore(e.to_string()))?
            .get(account)
            .cloned()
            .filter(|k| !k.trim().is_empty()))
    }

    fn write_named_secret(&self, account: &str, key: &str) -> Result<(), DomainError> {
        let mut guard = self
            .secrets
            .lock()
            .map_err(|e| DomainError::SecretStore(e.to_string()))?;
        guard.insert(account.to_string(), key.to_string());
        Ok(())
    }

    fn delete_named_secret(&self, account: &str) -> Result<(), DomainError> {
        let mut guard = self
            .secrets
            .lock()
            .map_err(|e| DomainError::SecretStore(e.to_string()))?;
        guard.remove(account);
        Ok(())
    }
}

#[cfg(all(test, any(target_os = "windows", target_os = "macos")))]
mod tests {
    use keyring::credential::CredentialPersistence;
    use qp_app::SecretStore;

    use super::KeyringSecretStore;

    #[test]
    fn keyring_uses_persistent_desktop_backend() {
        assert!(matches!(
            keyring::default::default_credential_builder().persistence(),
            CredentialPersistence::UntilDelete
        ));
    }

    #[test]
    #[ignore = "只在 GitHub 托管的临时系统中写入合成凭据"]
    fn hosted_runner_roundtrips_a_temporary_credential() {
        assert_eq!(
            std::env::var("RUNNER_ENVIRONMENT").as_deref(),
            Ok("github-hosted")
        );
        let account = format!(
            "ci-test-{}-{}",
            std::env::var("GITHUB_RUN_ID").unwrap(),
            std::process::id()
        );
        let store = KeyringSecretStore;
        assert!(store.try_read_named_secret(&account).unwrap().is_none());
        store
            .write_named_secret(&account, "temporary-test-value")
            .unwrap();
        let restored = KeyringSecretStore.try_read_named_secret(&account);
        store.delete_named_secret(&account).unwrap();
        assert_eq!(restored.unwrap().as_deref(), Some("temporary-test-value"));
        assert!(store.try_read_named_secret(&account).unwrap().is_none());
    }
}
