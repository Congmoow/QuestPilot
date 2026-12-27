use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::RwLock;

use qp_domain::{AppError, ErrorCode};

const MAX_AUTHORIZED_PATHS: usize = 2048;

/// 打开已授权文件并在读取流上强制执行大小上限（消除 metadata 检查与读取之间的 TOCTOU）。
pub fn read_file_bytes_limited(
    path: &Path,
    max_bytes: u64,
    label: &str,
) -> Result<Vec<u8>, AppError> {
    let file = fs::File::open(path).map_err(|e| AppError::io(format!("读取{label}失败: {e}")))?;
    let meta = file
        .metadata()
        .map_err(|e| AppError::io(format!("读取{label}信息失败: {e}")))?;
    if meta.len() > max_bytes {
        let mb = max_bytes / (1024 * 1024);
        return Err(AppError::validation(
            ErrorCode::ValidationFailed,
            format!("{label}大小不能超过 {mb} MB"),
        ));
    }
    let mut buf = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|e| AppError::io(format!("读取{label}失败: {e}")))?;
    if buf.len() as u64 > max_bytes {
        let mb = max_bytes / (1024 * 1024);
        return Err(AppError::validation(
            ErrorCode::ValidationFailed,
            format!("{label}大小不能超过 {mb} MB"),
        ));
    }
    Ok(buf)
}

pub fn read_text_file_limited(
    path: &Path,
    max_bytes: u64,
    label: &str,
) -> Result<String, AppError> {
    let bytes = read_file_bytes_limited(path, max_bytes, label)?;
    String::from_utf8(bytes).map_err(|e| {
        AppError::validation(
            ErrorCode::ValidationFailed,
            format!("读取{label}失败，文件不是有效的 UTF-8 文本: {e}"),
        )
    })
}

/// IPC 文件路径授权白名单。
///
/// 仅信任两类宿主原生来源授予的绝对路径：
/// 1. OS 原生文件选择对话框返回值（`csv_select_file` / `toml_select_file`）
/// 2. Tauri 原生窗口事件 `WindowEvent::DragDrop(Enter | Drop)` 捕获的拖放路径
///
/// 此外，数据库快照默认仅允许写入 `<appData>/backups` 目录内（或显式授权的可写目标路径），
/// 彻底封堵前端任意路径读取、路径遍历（`..`）与任意路径覆盖漏洞。
pub struct AuthorizedPathRegistry {
    readable_paths: RwLock<HashSet<PathBuf>>,
    writable_paths: RwLock<HashSet<PathBuf>>,
    snapshot_dir: PathBuf,
}

impl AuthorizedPathRegistry {
    pub fn new(snapshot_dir: PathBuf) -> Self {
        Self {
            readable_paths: RwLock::new(HashSet::new()),
            writable_paths: RwLock::new(HashSet::new()),
            snapshot_dir,
        }
    }

    /// 登记由原生对话框或拖放事件授予的可读路径（规范化为 canonical 路径）。
    pub fn authorize_readable_path(&self, path: impl AsRef<Path>) -> bool {
        let Ok(canonical) = fs::canonicalize(path.as_ref()) else {
            return false;
        };
        let mut guard = self
            .readable_paths
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.len() >= MAX_AUTHORIZED_PATHS && !guard.contains(&canonical) {
            guard.clear();
        }
        guard.insert(canonical);
        true
    }

    pub fn authorize_readable_paths(&self, paths: &[PathBuf]) {
        for path in paths {
            let _ = self.authorize_readable_path(path);
        }
    }

    /// 登记由原生保存对话框授予的可写路径（目标文件可能尚不存在，校验其父目录）。
    pub fn authorize_writable_path(&self, path: impl AsRef<Path>) -> bool {
        let Some(normalized) = normalize_target_path(path.as_ref()) else {
            return false;
        };
        let mut guard = self
            .writable_paths
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.len() >= MAX_AUTHORIZED_PATHS && !guard.contains(&normalized) {
            guard.clear();
        }
        guard.insert(normalized);
        true
    }

    /// 校验路径是否已在可读白名单中（用于提取系统文件图标等只读元信息场景）。
    pub fn verify_authorized_path(&self, raw_path: &str) -> Result<PathBuf, AppError> {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            return Err(AppError::unauthorized_path("文件路径不能为空"));
        }

        let canonical = fs::canonicalize(Path::new(trimmed))
            .map_err(|_| AppError::unauthorized_path("未授权的文件路径或文件不存在"))?;

        let guard = self
            .readable_paths
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.contains(&canonical) {
            Ok(canonical)
        } else {
            Err(AppError::unauthorized_path(
                "未授权的文件路径：请通过文件选择对话框或窗口拖放重新选择文件",
            ))
        }
    }

    /// 校验路径是否在白名单中且确实为普通文件（用于 `csv_parse_file` / `toml_parse_file` / `read_text_file`）。
    pub fn verify_readable_file(&self, raw_path: &str) -> Result<PathBuf, AppError> {
        let canonical = self.verify_authorized_path(raw_path)?;
        if !canonical.is_file() {
            return Err(AppError::unauthorized_path("目标路径不是可读取的文件"));
        }
        Ok(canonical)
    }

    /// 校验数据库快照输出路径：仅允许位于 `<appData>/backups` 目录内（无 `..` 与符号链接逃逸）
    /// 或已被显式授权的可写路径。
    pub fn verify_snapshot_target(&self, raw_path: &str) -> Result<PathBuf, AppError> {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            return Err(AppError::unauthorized_path("快照输出路径不能为空"));
        }

        let raw = Path::new(trimmed);
        if !raw.is_absolute() || has_parent_dir_component(raw) {
            return Err(AppError::unauthorized_path(
                "未授权的快照路径：禁止相对路径或目录穿越",
            ));
        }

        let file_name = raw
            .file_name()
            .filter(|name| !name.is_empty())
            .ok_or_else(|| AppError::unauthorized_path("无效的快照文件名"))?;

        let parent = raw
            .parent()
            .ok_or_else(|| AppError::unauthorized_path("无效的快照目录"))?;

        // 确保默认备份目录存在以便解析其规范路径
        fs::create_dir_all(&self.snapshot_dir)
            .map_err(|e| AppError::config(format!("创建备份目录失败: {e}")))?;
        let canonical_backup_dir = fs::canonicalize(&self.snapshot_dir)
            .map_err(|e| AppError::config(format!("解析备份目录失败: {e}")))?;

        let canonical_parent = fs::canonicalize(parent).map_err(|_| {
            AppError::unauthorized_path("未授权的快照目录：请输出到应用 backups 目录")
        })?;
        let normalized_target = canonical_parent.join(file_name);

        if canonical_parent.starts_with(&canonical_backup_dir) {
            return Ok(normalized_target);
        }

        let writable = self
            .writable_paths
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if writable.contains(&normalized_target) {
            Ok(normalized_target)
        } else {
            Err(AppError::unauthorized_path(
                "未授权的快照路径：仅允许导出到应用备份目录或用户主动选择的保存路径",
            ))
        }
    }
}

fn has_parent_dir_component(path: &Path) -> bool {
    path.components()
        .any(|component| matches!(component, Component::ParentDir))
}

fn normalize_target_path(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() || has_parent_dir_component(path) {
        return None;
    }
    let file_name = path.file_name()?;
    let parent = path.parent()?;
    let canonical_parent = fs::canonicalize(parent).ok()?;
    Some(canonical_parent.join(file_name))
}

/// 统一的网络安全策略模块：集中维护云元数据黑名单、链路本地/未指定/广播 IP 阻断与公网采集主机校验，
/// 消除 `ai_proxy` 与 `web_collector` 之间的重复实现。
pub mod net {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    use qp_domain::AppError;
    use url::{Host, Url};

    /// 常见云厂商元数据主机名黑名单（GCP / Azure / AWS / 通用内网元数据）。
    pub const CLOUD_METADATA_HOSTS: &[&str] = &[
        "metadata.google.internal",
        "metadata.goog",
        "metadata.azure.internal",
        "metadata.internal",
        "instance-data",
    ];

    fn is_forbidden_metadata_or_special_ipv4(ip: Ipv4Addr) -> bool {
        ip.octets()[0] == 0
            || ip.is_unspecified()
            || ip.is_link_local()
            || ip.is_multicast()
            || ip.is_broadcast()
    }

    fn is_forbidden_metadata_or_special_ipv6(ip: Ipv6Addr) -> bool {
        if let Some(mapped) = ip.to_ipv4_mapped() {
            return is_forbidden_metadata_or_special_ipv4(mapped);
        }
        let segs = ip.segments();
        let is_link_local = (segs[0] & 0xffc0) == 0xfe80;
        let is_ec2_metadata = segs == [0xfd00, 0x0ec2, 0, 0, 0, 0, 0, 0x0254];
        ip.is_unspecified() || ip.is_multicast() || is_link_local || is_ec2_metadata
    }

    /// 校验 AI 代理目标主机：允许本机回环/局域网（兼容本地 Ollama / vLLM），
    /// 但严格拒绝链路本地（含 169.254.169.254）、未指定、多播、广播与云元数据地址。
    pub fn reject_forbidden_ai_proxy_host(url: &Url) -> Result<(), AppError> {
        match url.host() {
            Some(Host::Ipv4(ip)) => {
                if is_forbidden_metadata_or_special_ipv4(ip) {
                    return Err(AppError::config(
                        "安全代理拒绝访问链路本地、未指定或云元数据地址",
                    ));
                }
                Ok(())
            }
            Some(Host::Ipv6(ip)) => {
                if is_forbidden_metadata_or_special_ipv6(ip) {
                    return Err(AppError::config(
                        "安全代理拒绝访问链路本地、未指定或云元数据地址",
                    ));
                }
                Ok(())
            }
            Some(Host::Domain(domain)) => {
                let normalized = domain.trim_end_matches('.').to_ascii_lowercase();
                if CLOUD_METADATA_HOSTS.contains(&normalized.as_str()) {
                    return Err(AppError::config("安全代理拒绝访问云元数据主机"));
                }
                Ok(())
            }
            None => Err(AppError::config("安全代理拒绝缺少主机名的地址")),
        }
    }

    /// 校验公网采集目标主机：在阻断云元数据与特殊网段的基础上，进一步拒绝 `localhost` 与回环地址。
    pub fn is_blocked_public_web_host(host: &str) -> bool {
        let lower = host
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .trim_end_matches('.')
            .to_ascii_lowercase();
        if lower.is_empty()
            || lower == "localhost"
            || lower.ends_with(".localhost")
            || CLOUD_METADATA_HOSTS.contains(&lower.as_str())
        {
            return true;
        }
        if let Ok(ip) = lower.parse::<IpAddr>() {
            return match ip {
                IpAddr::V4(v4) => v4.is_loopback() || is_forbidden_metadata_or_special_ipv4(v4),
                IpAddr::V6(v6) => {
                    if let Some(mapped) = v6.to_ipv4_mapped() {
                        return mapped.is_loopback()
                            || is_forbidden_metadata_or_special_ipv4(mapped);
                    }
                    v6.is_loopback() || is_forbidden_metadata_or_special_ipv6(v6)
                }
            };
        }
        false
    }

    /// 校验采集窗口及图片重定向使用的公共 HTTP URL。
    pub fn is_allowed_public_web_url(url: &Url) -> bool {
        matches!(url.scheme(), "http" | "https")
            && url
                .host_str()
                .is_some_and(|host| !is_blocked_public_web_host(host))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qp_domain::ErrorCode;
    use tempfile::TempDir;

    #[test]
    fn rejects_arbitrary_unauthorized_file_read() {
        let dir = TempDir::new().unwrap();
        let secret_file = dir.path().join("secret.txt");
        fs::write(&secret_file, "top-secret").unwrap();

        let registry = AuthorizedPathRegistry::new(dir.path().join("backups"));
        let err = registry
            .verify_readable_file(secret_file.to_str().unwrap())
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::UnauthorizedPath);
    }

    #[test]
    fn allows_dialog_or_drag_drop_authorized_file() {
        let dir = TempDir::new().unwrap();
        let csv_file = dir.path().join("questions.csv");
        fs::write(&csv_file, "题型,题干\n").unwrap();

        let registry = AuthorizedPathRegistry::new(dir.path().join("backups"));
        assert!(registry.authorize_readable_path(&csv_file));

        let verified = registry
            .verify_readable_file(csv_file.to_str().unwrap())
            .unwrap();
        assert_eq!(verified, fs::canonicalize(&csv_file).unwrap());
    }

    #[test]
    fn rejects_directory_even_when_in_readable_registry() {
        let dir = TempDir::new().unwrap();
        let folder = dir.path().join("folder");
        fs::create_dir(&folder).unwrap();

        let registry = AuthorizedPathRegistry::new(dir.path().join("backups"));
        assert!(registry.authorize_readable_path(&folder));

        // 图标接口可查询已拖入目录，但文本读取必须拒绝目录
        assert!(
            registry
                .verify_authorized_path(folder.to_str().unwrap())
                .is_ok()
        );
        let err = registry
            .verify_readable_file(folder.to_str().unwrap())
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::UnauthorizedPath);
    }

    #[test]
    fn snapshot_target_restricted_to_backups_dir_and_blocks_traversal() {
        let dir = TempDir::new().unwrap();
        let backup_dir = dir.path().join("backups");
        let registry = AuthorizedPathRegistry::new(backup_dir.clone());

        let allowed = backup_dir.join("snap-2026.db");
        assert!(
            registry
                .verify_snapshot_target(allowed.to_str().unwrap())
                .is_ok()
        );

        let outside = dir.path().join("evil.db");
        let err_outside = registry
            .verify_snapshot_target(outside.to_str().unwrap())
            .unwrap_err();
        assert_eq!(err_outside.code, ErrorCode::UnauthorizedPath);

        let traversal = backup_dir.join("..").join("escape.db");
        let err_traversal = registry
            .verify_snapshot_target(traversal.to_str().unwrap())
            .unwrap_err();
        assert_eq!(err_traversal.code, ErrorCode::UnauthorizedPath);

        // 显式通过保存对话框授权后才允许备份目录之外路径
        assert!(registry.authorize_writable_path(&outside));
        assert!(
            registry
                .verify_snapshot_target(outside.to_str().unwrap())
                .is_ok()
        );
    }

    #[test]
    fn limited_file_read_classifies_io_and_content_failures() {
        let dir = TempDir::new().unwrap();
        let missing = dir.path().join("missing.csv");
        let missing_error = read_file_bytes_limited(&missing, 1024, "CSV 文件").unwrap_err();
        assert_eq!(missing_error.code, ErrorCode::IoError);
        assert_eq!(missing_error.kind, "Io");

        let oversized = dir.path().join("oversized.csv");
        fs::write(&oversized, b"12345").unwrap();
        let oversized_error = read_file_bytes_limited(&oversized, 4, "CSV 文件").unwrap_err();
        assert_eq!(oversized_error.code, ErrorCode::ValidationFailed);
        assert_eq!(oversized_error.kind, "Validation");

        let invalid_utf8 = dir.path().join("invalid.toml");
        fs::write(&invalid_utf8, [0xff, 0xfe]).unwrap();
        let invalid_error = read_text_file_limited(&invalid_utf8, 1024, "TOML 文件").unwrap_err();
        assert_eq!(invalid_error.code, ErrorCode::ValidationFailed);
        assert_eq!(invalid_error.kind, "Validation");
    }
}
