use std::sync::Mutex;

use qp_app::SecretStore;
use qp_domain::DomainError;

const KEYCHAIN_SERVICE: &str = "questpilot";
const KEYCHAIN_ACCOUNT: &str = "ai_api_key";

/// 生产环境系统密钥库实现（Windows Credential Manager）。
#[derive(Debug, Default)]
pub struct KeyringSecretStore;

impl SecretStore for KeyringSecretStore {
    fn read_api_key(&self) -> Option<String> {
        keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT)
            .ok()
            .and_then(|entry| entry.get_password().ok())
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
    }

    fn write_api_key(&self, key: &str) -> Result<(), DomainError> {
        let entry = keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT)
            .map_err(|e| DomainError::SecretStore(format!("初始化系统密钥库条目失败: {e}")))?;
        entry
            .set_password(key)
            .map_err(|e| DomainError::SecretStore(format!("写入系统密钥库失败: {e}")))?;
        if self.read_api_key().as_deref() != Some(key) {
            return Err(DomainError::SecretStore(
                "系统密钥库写入回读校验失败，拒绝明文落盘".to_string(),
            ));
        }
        Ok(())
    }

    fn delete_api_key(&self) -> Result<(), DomainError> {
        let entry = keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT)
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
    key: Mutex<Option<String>>,
}

impl InMemorySecretStore {
    pub fn new(initial: Option<String>) -> Self {
        Self {
            key: Mutex::new(initial),
        }
    }
}

impl SecretStore for InMemorySecretStore {
    fn read_api_key(&self) -> Option<String> {
        self.key
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .filter(|k| !k.trim().is_empty())
    }

    fn write_api_key(&self, key: &str) -> Result<(), DomainError> {
        let mut guard = self
            .key
            .lock()
            .map_err(|e| DomainError::SecretStore(e.to_string()))?;
        *guard = Some(key.to_string());
        Ok(())
    }

    fn delete_api_key(&self) -> Result<(), DomainError> {
        let mut guard = self
            .key
            .lock()
            .map_err(|e| DomainError::SecretStore(e.to_string()))?;
        *guard = None;
        Ok(())
    }
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use keyring::credential::CredentialPersistence;

    #[test]
    fn keyring_uses_persistent_windows_backend() {
        assert!(matches!(
            keyring::default::default_credential_builder().persistence(),
            CredentialPersistence::UntilDelete
        ));
    }
}
