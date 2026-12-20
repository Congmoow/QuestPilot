use std::cmp::Ordering;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use qp_domain::AppError;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager, State, ipc::Channel};
use url::Url;

use crate::state::AppState;

const GITHUB_OWNER_REPO: &str = "Congmoow/QuestPilot";
const GITHUB_API_BASE: &str = "https://api.github.com";
const CHECK_TIMEOUT_SECS: u64 = 15;
const DOWNLOAD_TIMEOUT_SECS: u64 = 300;
const MAX_INSTALLER_BYTES: u64 = 300 * 1024 * 1024;
const MAX_CHECKSUM_FILE_BYTES: usize = 64 * 1024;
const MAX_UPDATE_REDIRECTS: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedUpdateRelease {
    pub version: String,
    pub asset_url: String,
    pub asset_name: String,
    pub asset_size: Option<u64>,
    pub expected_sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub has_update: bool,
    pub current_version: String,
    pub latest_version: String,
    pub release_name: String,
    pub release_notes: String,
    pub published_at: Option<String>,
    pub html_url: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
    pub can_direct_install: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDownloadProgress {
    /// "downloading" | "launching" | "completed"
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<u8>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInstallResult {
    pub launched: bool,
    pub will_exit: bool,
    pub installer_path: String,
    pub message: String,
}

#[derive(Debug, Clone, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    pre: Vec<String>,
}

fn parse_semver(raw: &str) -> Option<SemVer> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let without_build = trimmed.split('+').next().unwrap_or(trimmed);
    let (core, pre_str) = match without_build.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (without_build, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let pre = pre_str
        .map(|p| {
            p.split('.')
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    Some(SemVer {
        major,
        minor,
        patch,
        pre,
    })
}

fn compare_pre_ident(a: &str, b: &str) -> Ordering {
    match (a.parse::<u64>(), b.parse::<u64>()) {
        (Ok(na), Ok(nb)) => na.cmp(&nb),
        (Ok(_), Err(_)) => Ordering::Less,
        (Err(_), Ok(_)) => Ordering::Greater,
        (Err(_), Err(_)) => a.cmp(b),
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => {
                    for (a, b) in self.pre.iter().zip(other.pre.iter()) {
                        let ord = compare_pre_ident(a, b);
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                    self.pre.len().cmp(&other.pre.len())
                }
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => {
            let cur = current.trim().trim_start_matches(['v', 'V']);
            let cand = candidate.trim().trim_start_matches(['v', 'V']);
            !cand.is_empty() && cand != cur
        }
    }
}

fn is_prerelease_version(raw: &str) -> bool {
    parse_semver(raw).is_some_and(|v| !v.pre.is_empty())
}

fn select_best_release(
    releases: Vec<GithubRelease>,
    include_prerelease: bool,
) -> Option<GithubRelease> {
    let mut best: Option<(Option<SemVer>, GithubRelease)> = None;
    for release in releases {
        if release.draft {
            continue;
        }
        if !include_prerelease && (release.prerelease || is_prerelease_version(&release.tag_name)) {
            continue;
        }
        let parsed = parse_semver(&release.tag_name);
        let is_better = match (&best, &parsed) {
            (None, _) => true,
            (Some((Some(best_ver), _)), Some(cand_ver)) => cand_ver > best_ver,
            (Some((None, _)), Some(_)) => true,
            _ => false,
        };
        if is_better {
            best = Some((parsed, release));
        }
    }
    best.map(|(_, release)| release)
}

fn format_version_tag(raw: &str) -> String {
    let clean = raw.trim().trim_start_matches(['v', 'V']);
    if clean.is_empty() {
        "0.0.0".to_string()
    } else {
        clean.to_string()
    }
}

fn is_ignored_asset(lower_name: &str) -> bool {
    lower_name.ends_with(".sig")
        || lower_name.ends_with(".sha256")
        || lower_name.ends_with(".blockmap")
        || lower_name.ends_with(".txt")
        || lower_name.ends_with(".json")
}

fn arch_matches(lower_name: &str, arch: &str) -> bool {
    match arch {
        "aarch64" => {
            lower_name.contains("arm64")
                || lower_name.contains("aarch64")
                || lower_name.contains("universal")
        }
        "x86_64" => {
            lower_name.contains("x64")
                || lower_name.contains("x86_64")
                || lower_name.contains("amd64")
                || lower_name.contains("universal")
        }
        _ => true,
    }
}

fn select_platform_asset<'a>(
    assets: &'a [GithubAsset],
    os: &str,
    arch: &str,
) -> Option<&'a GithubAsset> {
    let candidates: Vec<&GithubAsset> = assets
        .iter()
        .filter(|a| !is_ignored_asset(&a.name.to_ascii_lowercase()))
        .collect();

    let score_asset = |asset: &GithubAsset| -> i32 {
        let lower = asset.name.to_ascii_lowercase();
        let arch_bonus = if arch_matches(&lower, arch) { 10 } else { 0 };
        match os {
            "windows" => {
                if lower.ends_with(".exe") && lower.contains("setup") {
                    100 + arch_bonus
                } else if lower.ends_with(".exe") {
                    85 + arch_bonus
                } else if lower.ends_with(".msi") {
                    70 + arch_bonus
                } else {
                    0
                }
            }
            "macos" => {
                if lower.ends_with(".dmg") {
                    100 + arch_bonus
                } else if lower.ends_with(".app.tar.gz") {
                    80 + arch_bonus
                } else {
                    0
                }
            }
            "linux" => {
                if lower.ends_with(".appimage") {
                    100 + arch_bonus
                } else if lower.ends_with(".deb") {
                    80 + arch_bonus
                } else if lower.ends_with(".rpm") {
                    70 + arch_bonus
                } else {
                    0
                }
            }
            _ => 0,
        }
    };

    candidates
        .into_iter()
        .map(|a| (score_asset(a), a))
        .filter(|(score, _)| *score > 0)
        .max_by_key(|(score, _)| *score)
        .map(|(_, asset)| asset)
}

fn is_allowed_cdn_host(host: &str) -> bool {
    matches!(
        host,
        "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
            | "github-releases.githubusercontent.com"
    )
}

fn is_official_release_download_url(parsed: &Url) -> bool {
    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
    host == "github.com"
        && parsed
            .path()
            .starts_with(&format!("/{GITHUB_OWNER_REPO}/releases/download/"))
}

/// 校验更新器初始下载地址：严格绑定官方仓库 Release 路径，禁止任意 CDN 路径作为初始输入。
pub fn validate_release_download_url(raw: &str, allow_local_http: bool) -> Result<Url, AppError> {
    let parsed =
        Url::parse(raw.trim()).map_err(|_| AppError::config("无效的更新安装包下载地址"))?;
    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();

    if allow_local_http && parsed.scheme() == "http" && (host == "127.0.0.1" || host == "localhost")
    {
        return Ok(parsed);
    }

    if parsed.scheme() != "https" {
        return Err(AppError::unauthorized_path(
            "更新下载地址必须使用 HTTPS 协议",
        ));
    }

    if !is_official_release_download_url(&parsed) {
        return Err(AppError::unauthorized_path(
            "拒绝下载非官方 QuestPilot GitHub Release 安装包",
        ));
    }
    Ok(parsed)
}

/// 校验更新器每一跳重定向目标：仅允许官方仓库 Release 路径或 GitHub 官方 Release CDN（HTTPS）。
pub fn validate_release_redirect_url(raw: &str, allow_local_http: bool) -> Result<Url, AppError> {
    let parsed =
        Url::parse(raw.trim()).map_err(|_| AppError::config("无效的更新重定向地址"))?;
    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();

    if allow_local_http && parsed.scheme() == "http" && (host == "127.0.0.1" || host == "localhost")
    {
        return Ok(parsed);
    }

    if parsed.scheme() != "https" {
        return Err(AppError::unauthorized_path(
            "更新下载重定向必须使用 HTTPS 协议",
        ));
    }

    if is_official_release_download_url(&parsed) || is_allowed_cdn_host(host.as_str()) {
        Ok(parsed)
    } else {
        Err(AppError::unauthorized_path(
            "拒绝跟随非官方 GitHub Release 重定向目标",
        ))
    }
}

pub fn validate_release_html_url(raw: &str) -> Result<Url, AppError> {
    let parsed = Url::parse(raw.trim()).map_err(|_| AppError::config("无效的发布页链接"))?;
    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
    if parsed.scheme() != "https"
        || host != "github.com"
        || !parsed.path().starts_with(&format!("/{GITHUB_OWNER_REPO}"))
    {
        return Err(AppError::unauthorized_path(
            "仅允许打开官方 QuestPilot GitHub 发布页面",
        ));
    }
    Ok(parsed)
}

fn allowed_installer_exts_for_os(os: &str) -> &'static [&'static str] {
    match os {
        "windows" => &[".exe", ".msi"],
        "macos" => &[".dmg", ".app.tar.gz"],
        "linux" => &[".appimage", ".deb", ".rpm"],
        _ => &[".tar.gz", ".zip"],
    }
}

pub fn sanitize_asset_filename_for_os(raw: &str, os: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains("..")
        || trimmed.contains('/')
        || trimmed.contains('\\')
    {
        return Err(AppError::unauthorized_path("非法的更新安装包文件名"));
    }
    let lower = trimmed.to_ascii_lowercase();
    if !allowed_installer_exts_for_os(os)
        .iter()
        .any(|ext| lower.ends_with(ext))
    {
        return Err(AppError::unauthorized_path("不支持的安装包文件格式"));
    }
    Ok(trimmed.to_string())
}

pub fn sanitize_asset_filename(raw: &str) -> Result<String, AppError> {
    sanitize_asset_filename_for_os(raw, std::env::consts::OS)
}

fn is_valid_sha256_hex(raw: &str) -> bool {
    raw.len() == 64 && raw.bytes().all(|b| b.is_ascii_hexdigit())
}

fn parse_sha256_digest_field(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let hex = trimmed
        .strip_prefix("sha256:")
        .or_else(|| trimmed.strip_prefix("SHA256:"))?;
    is_valid_sha256_hex(hex).then(|| hex.to_ascii_lowercase())
}

fn parse_sha256sums_for_asset(content: &str, asset_name: &str) -> Option<String> {
    let target = asset_name.trim();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        // 单值 .sha256 文件场景
        if is_valid_sha256_hex(trimmed) {
            return Some(trimmed.to_ascii_lowercase());
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(name_raw) = parts.next() else {
            continue;
        };
        let name = name_raw.trim_start_matches('*');
        let base_name = name.rsplit(['/', '\\']).next().unwrap_or(name);
        if is_valid_sha256_hex(hash) && (name == target || base_name == target) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn constant_time_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn encode_hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn build_update_redirect_policy(allow_local_http: bool) -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= MAX_UPDATE_REDIRECTS {
            return attempt.error("更新下载重定向次数过多");
        }
        match validate_release_redirect_url(attempt.url().as_str(), allow_local_http) {
            Ok(_) => attempt.follow(),
            Err(err) => attempt.error(err.message),
        }
    })
}

fn shared_update_api_client() -> Result<&'static reqwest::Client, AppError> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .redirect(reqwest::redirect::Policy::none())
                .user_agent(format!("QuestPilot/{}", env!("CARGO_PKG_VERSION")))
                .build()
                .map_err(|e| format!("初始化更新检测客户端失败: {e}"))
        })
        .as_ref()
        .map_err(|msg| AppError::config(msg.clone()))
}

fn shared_update_download_client(
    allow_local_http: bool,
) -> Result<&'static reqwest::Client, AppError> {
    if allow_local_http {
        static TEST_CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
        TEST_CLIENT
            .get_or_init(|| {
                reqwest::Client::builder()
                    .connect_timeout(Duration::from_secs(15))
                    .redirect(build_update_redirect_policy(true))
                    .user_agent(format!("QuestPilot/{}", env!("CARGO_PKG_VERSION")))
                    .build()
                    .map_err(|e| format!("初始化下载客户端失败: {e}"))
            })
            .as_ref()
            .map_err(|msg| AppError::config(msg.clone()))
    } else {
        static PROD_CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
        PROD_CLIENT
            .get_or_init(|| {
                reqwest::Client::builder()
                    .connect_timeout(Duration::from_secs(15))
                    .redirect(build_update_redirect_policy(false))
                    .user_agent(format!("QuestPilot/{}", env!("CARGO_PKG_VERSION")))
                    .build()
                    .map_err(|e| format!("初始化下载客户端失败: {e}"))
            })
            .as_ref()
            .map_err(|msg| AppError::config(msg.clone()))
    }
}

async fn resolve_expected_sha256(
    assets: &[GithubAsset],
    matched_asset: &GithubAsset,
    allow_local_http: bool,
) -> Option<String> {
    if let Some(digest) = matched_asset
        .digest
        .as_deref()
        .and_then(parse_sha256_digest_field)
    {
        return Some(digest);
    }

    let asset_sha_name = format!("{}.sha256", matched_asset.name).to_ascii_lowercase();
    let checksum_asset = assets.iter().find(|a| {
        let lower = a.name.to_ascii_lowercase();
        lower == asset_sha_name || lower == "sha256sums.txt" || lower == "sha256sums"
    })?;

    let url = validate_release_download_url(&checksum_asset.browser_download_url, allow_local_http)
        .ok()?;
    let client = shared_update_download_client(allow_local_http).ok()?;
    let mut resp = client
        .get(url)
        .timeout(Duration::from_secs(CHECK_TIMEOUT_SECS))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await.ok()? {
        if bytes.len().saturating_add(chunk.len()) > MAX_CHECKSUM_FILE_BYTES {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    let text = String::from_utf8(bytes).ok()?;
    parse_sha256sums_for_asset(&text, &matched_asset.name)
}

fn sanitize_version_dir(raw: &str) -> String {
    let cleaned: String = format_version_tag(raw)
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
        .collect();
    if cleaned.is_empty() {
        "latest".to_string()
    } else {
        cleaned
    }
}

pub async fn check_update_with_base(
    current_version: &str,
    api_base: &str,
    os: &str,
    arch: &str,
) -> Result<(UpdateCheckResult, Option<VerifiedUpdateRelease>), AppError> {
    let current = format_version_tag(current_version);
    let client = shared_update_api_client()?;
    let allow_local_http = Url::parse(api_base.trim()).is_ok_and(|u| {
        u.scheme() == "http"
            && matches!(u.host_str(), Some("127.0.0.1" | "localhost"))
    });

    let base = api_base.trim_end_matches('/');
    // 预发布版本客户端（如 2.0.0-beta.1）处于预览通道，直接拉取 releases 列表以发现更新的预发布或正式版；
    // 正式版客户端（如 2.0.0）仅跟踪 /releases/latest，避免被测试版打扰。
    let include_prerelease = is_prerelease_version(&current);
    let release: Option<GithubRelease> = if include_prerelease {
        let list_url = format!("{base}/repos/{GITHUB_OWNER_REPO}/releases?per_page=20");
        let list_resp = client
            .get(&list_url)
            .timeout(Duration::from_secs(CHECK_TIMEOUT_SECS))
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            .map_err(|e| AppError::config(format!("获取发布列表失败（网络连接异常）: {e}")))?;
        if !list_resp.status().is_success() {
            return Err(AppError::config(format!(
                "检查更新失败，GitHub API 返回状态码：{}",
                list_resp.status()
            )));
        }
        let releases = list_resp
            .json::<Vec<GithubRelease>>()
            .await
            .map_err(|e| AppError::config(format!("解析发布列表失败: {e}")))?;
        select_best_release(releases, true)
    } else {
        let latest_url = format!("{base}/repos/{GITHUB_OWNER_REPO}/releases/latest");
        let latest_resp = client
            .get(&latest_url)
            .timeout(Duration::from_secs(CHECK_TIMEOUT_SECS))
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            .map_err(|e| AppError::config(format!("检查更新失败（网络连接异常）: {e}")))?;

        if latest_resp.status().is_success() {
            Some(
                latest_resp
                    .json::<GithubRelease>()
                    .await
                    .map_err(|e| AppError::config(format!("解析 GitHub 发布信息失败: {e}")))?,
            )
        } else if latest_resp.status().as_u16() == 404 {
            // 尚无正式 Release（例如仅有 prerelease）时回退查询 releases 列表
            let list_url = format!("{base}/repos/{GITHUB_OWNER_REPO}/releases?per_page=20");
            let list_resp = client
                .get(&list_url)
                .timeout(Duration::from_secs(CHECK_TIMEOUT_SECS))
                .header("Accept", "application/vnd.github+json")
                .send()
                .await
                .map_err(|e| AppError::config(format!("获取发布列表失败: {e}")))?;
            if !list_resp.status().is_success() {
                return Err(AppError::config(format!(
                    "检查更新失败，状态码：{}",
                    list_resp.status()
                )));
            }
            let releases = list_resp
                .json::<Vec<GithubRelease>>()
                .await
                .map_err(|e| AppError::config(format!("解析发布列表失败: {e}")))?;
            select_best_release(releases, true)
        } else {
            return Err(AppError::config(format!(
                "检查更新失败，GitHub API 返回状态码：{}",
                latest_resp.status()
            )));
        }
    };

    let Some(release) = release else {
        return Ok((
            UpdateCheckResult {
                has_update: false,
                current_version: current.clone(),
                latest_version: current,
                release_name: String::new(),
                release_notes: String::new(),
                published_at: None,
                html_url: format!("https://github.com/{GITHUB_OWNER_REPO}/releases"),
                asset_name: None,
                asset_url: None,
                asset_size: None,
                can_direct_install: false,
            },
            None,
        ));
    };

    let latest_version = format_version_tag(&release.tag_name);
    let has_update = is_newer_version(&current, &latest_version);
    let matched_asset = select_platform_asset(&release.assets, os, arch);
    let expected_sha256 = match matched_asset {
        Some(asset) if has_update => {
            resolve_expected_sha256(&release.assets, asset, allow_local_http).await
        }
        _ => None,
    };
    let verified = match (matched_asset, expected_sha256.as_ref()) {
        (Some(asset), Some(sha)) if has_update => {
            if validate_release_download_url(&asset.browser_download_url, allow_local_http).is_ok()
                && sanitize_asset_filename_for_os(&asset.name, os).is_ok()
            {
                Some(VerifiedUpdateRelease {
                    version: latest_version.clone(),
                    asset_url: asset.browser_download_url.trim().to_string(),
                    asset_name: asset.name.trim().to_string(),
                    asset_size: asset.size,
                    expected_sha256: sha.clone(),
                })
            } else {
                None
            }
        }
        _ => None,
    };

    let release_name = release
        .name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("v{latest_version}"));
    let html_url = if release.html_url.trim().is_empty() {
        format!(
            "https://github.com/{GITHUB_OWNER_REPO}/releases/tag/{}",
            release.tag_name
        )
    } else {
        release.html_url
    };

    Ok((
        UpdateCheckResult {
            has_update,
            current_version: current,
            latest_version,
            release_name,
            release_notes: release.body.unwrap_or_default().trim().to_string(),
            published_at: release.published_at,
            html_url,
            asset_name: matched_asset.map(|a| a.name.clone()),
            asset_url: matched_asset.map(|a| a.browser_download_url.clone()),
            asset_size: matched_asset.and_then(|a| a.size),
            can_direct_install: verified.is_some(),
        },
        verified,
    ))
}

#[allow(clippy::too_many_arguments)]
pub async fn download_installer_to_dir<F>(
    asset_url: &str,
    asset_name: &str,
    version: &str,
    expected_size: Option<u64>,
    expected_sha256: &str,
    updates_root: &Path,
    allow_local_http: bool,
    mut on_progress: F,
) -> Result<PathBuf, AppError>
where
    F: FnMut(UpdateDownloadProgress),
{
    let expected_hex = expected_sha256.trim().to_ascii_lowercase();
    if !is_valid_sha256_hex(&expected_hex) {
        return Err(AppError::config(
            "更新安装包缺少有效的 SHA-256 校验值，已拒绝直接安装，请前往发布页手动下载",
        ));
    }
    if let Some(size) = expected_size
        && size > MAX_INSTALLER_BYTES
    {
        return Err(AppError::config("更新安装包体积超出安全上限，已中止下载"));
    }

    let parsed_url = validate_release_download_url(asset_url, allow_local_http)?;
    let safe_name = sanitize_asset_filename(asset_name)?;
    let version_dir = updates_root.join(sanitize_version_dir(version));
    fs::create_dir_all(&version_dir)
        .map_err(|e| AppError::config(format!("创建更新缓存目录失败: {e}")))?;

    use std::sync::atomic::{AtomicU64, Ordering};
    static DOWNLOAD_SEQ: AtomicU64 = AtomicU64::new(1);
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = DOWNLOAD_SEQ.fetch_add(1, Ordering::Relaxed);
    let final_path = version_dir.join(&safe_name);
    let part_path = version_dir.join(format!(
        "{safe_name}.{}.{nonce}.{seq}.part",
        std::process::id()
    ));

    let client = shared_update_download_client(allow_local_http)?;

    let mut response = client
        .get(parsed_url)
        .timeout(Duration::from_secs(DOWNLOAD_TIMEOUT_SECS))
        .send()
        .await
        .map_err(|e| AppError::config(format!("下载更新安装包失败: {e}")))?;
    if !response.status().is_success() {
        return Err(AppError::config(format!(
            "下载更新安装包失败，状态码：{}",
            response.status()
        )));
    }

    let total_bytes = response.content_length();
    if let Some(len) = total_bytes {
        if len > MAX_INSTALLER_BYTES {
            return Err(AppError::config("更新安装包体积超出安全上限，已中止下载"));
        }
        if let Some(expected) = expected_size.filter(|&n| n > 0)
            && len != expected
        {
            return Err(AppError::config(
                "下载服务器返回的安装包大小与发布元数据不一致，已中止安装",
            ));
        }
    }
    let mut file = fs::File::create(&part_path)
        .map_err(|e| AppError::config(format!("创建临时安装包文件失败: {e}")))?;

    on_progress(UpdateDownloadProgress {
        stage: "downloading".to_string(),
        downloaded_bytes: 0,
        total_bytes: total_bytes.or(expected_size),
        percent: total_bytes.or(expected_size).map(|_| 0),
        message: "正在下载新版本安装包...".to_string(),
    });

    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut last_emit = Instant::now();
    let mut last_percent: Option<u8> = Some(0);
    let size_cap = expected_size
        .filter(|&n| n > 0)
        .map_or(MAX_INSTALLER_BYTES, |n| n.min(MAX_INSTALLER_BYTES));

    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| {
            let _ = fs::remove_file(&part_path);
            AppError::config(format!("读取安装包数据流中断: {e}"))
        })?
    {
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded > size_cap {
            drop(file);
            let _ = fs::remove_file(&part_path);
            return Err(AppError::config(
                "下载的安装包超出预期大小或安全上限，已中止并删除临时文件",
            ));
        }
        hasher.update(&chunk);
        if let Err(e) = file.write_all(&chunk) {
            drop(file);
            let _ = fs::remove_file(&part_path);
            return Err(AppError::config(format!("写入安装包文件失败: {e}")));
        }

        let display_total = total_bytes.or(expected_size);
        let percent = display_total.and_then(|total| {
            downloaded
                .saturating_mul(100)
                .checked_div(total)
                .map(|pct| pct.min(100) as u8)
        });
        let should_emit =
            last_emit.elapsed() >= Duration::from_millis(80) || percent != last_percent;
        if should_emit {
            last_emit = Instant::now();
            last_percent = percent;
            on_progress(UpdateDownloadProgress {
                stage: "downloading".to_string(),
                downloaded_bytes: downloaded,
                total_bytes: display_total,
                percent,
                message: "正在下载新版本安装包...".to_string(),
            });
        }
    }

    if let Err(e) = file.flush() {
        drop(file);
        let _ = fs::remove_file(&part_path);
        return Err(AppError::config(format!("落盘安装包失败: {e}")));
    }
    drop(file);

    if downloaded == 0 {
        let _ = fs::remove_file(&part_path);
        return Err(AppError::config("下载的安装包为空，已中止安装"));
    }
    if let Some(expected) = expected_size.filter(|&n| n > 0)
        && downloaded != expected
    {
        let _ = fs::remove_file(&part_path);
        return Err(AppError::config(
            "下载的安装包大小与发布元数据不一致，已中止并删除临时文件",
        ));
    }

    let actual_digest = encode_hex_lower(&hasher.finalize());
    if !constant_time_eq_bytes(actual_digest.as_bytes(), expected_hex.as_bytes()) {
        let _ = fs::remove_file(&part_path);
        return Err(AppError::config(
            "更新安装包 SHA-256 完整性校验未通过，已拒绝执行并删除临时文件",
        ));
    }

    if final_path.exists() {
        let _ = fs::remove_file(&final_path);
    }
    fs::rename(&part_path, &final_path).map_err(|e| {
        let _ = fs::remove_file(&part_path);
        AppError::config(format!("保存安装包失败: {e}"))
    })?;

    on_progress(UpdateDownloadProgress {
        stage: "launching".to_string(),
        downloaded_bytes: downloaded,
        total_bytes: total_bytes.or(Some(downloaded)),
        percent: Some(100),
        message: "完整性校验通过，正在启动安装程序...".to_string(),
    });

    Ok(final_path)
}

fn spawn_installer(installer_path: &Path) -> Result<bool, AppError> {
    let lower = installer_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    #[cfg(target_os = "windows")]
    {
        if lower.ends_with(".msi") {
            Command::new("msiexec")
                .arg("/i")
                .arg(installer_path)
                .arg("/passive")
                .spawn()
                .map_err(|e| AppError::config(format!("启动 MSI 安装程序失败: {e}")))?;
        } else {
            Command::new(installer_path)
                .spawn()
                .map_err(|e| AppError::config(format!("启动安装程序失败: {e}")))?;
        }
        Ok(true)
    }

    #[cfg(target_os = "macos")]
    {
        let _ = lower;
        Command::new("open")
            .arg(installer_path)
            .spawn()
            .map_err(|e| AppError::config(format!("打开 macOS 安装镜像失败: {e}")))?;
        Ok(false)
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let _ = lower;
        Command::new("xdg-open")
            .arg(installer_path)
            .spawn()
            .map_err(|e| AppError::config(format!("打开安装包失败: {e}")))?;
        Ok(false)
    }
}

fn open_url_in_browser(url: &Url) -> Result<(), AppError> {
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", url.as_str()])
            .spawn()
            .map_err(|e| AppError::config(format!("打开浏览器失败: {e}")))?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(url.as_str())
            .spawn()
            .map_err(|e| AppError::config(format!("打开浏览器失败: {e}")))?;
        Ok(())
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(url.as_str())
            .spawn()
            .map_err(|e| AppError::config(format!("打开浏览器失败: {e}")))?;
        Ok(())
    }
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(app, state), err)]
pub async fn app_check_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<UpdateCheckResult, AppError> {
    let current = app.package_info().version.to_string();
    let (result, verified) = check_update_with_base(
        &current,
        GITHUB_API_BASE,
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
    .await?;
    state.set_last_checked_update(verified);
    Ok(result)
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(app, state, on_progress), err)]
pub async fn app_download_and_install_update(
    app: AppHandle,
    state: State<'_, AppState>,
    asset_url: String,
    asset_name: String,
    version: String,
    on_progress: Channel<UpdateDownloadProgress>,
) -> Result<UpdateInstallResult, AppError> {
    let Some(verified) = state.last_checked_update() else {
        return Err(AppError::unauthorized_path(
            "请先通过应用检查更新后再执行下载安装",
        ));
    };
    let req_version = format_version_tag(&version);
    if verified.version != req_version
        || verified.asset_url != asset_url.trim()
        || verified.asset_name != asset_name.trim()
    {
        return Err(AppError::unauthorized_path(
            "请求的更新包与最近一次官方检查结果不一致，已拒绝下载",
        ));
    }

    let cache_dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| AppError::config(format!("获取更新缓存目录失败: {e}")))?;
    let updates_root = cache_dir.join("updates");

    let installer_path = download_installer_to_dir(
        &verified.asset_url,
        &verified.asset_name,
        &verified.version,
        verified.asset_size,
        &verified.expected_sha256,
        &updates_root,
        false,
        |progress| {
            let _ = on_progress.send(progress);
        },
    )
    .await?;

    let should_exit = spawn_installer(&installer_path)?;
    let _ = on_progress.send(UpdateDownloadProgress {
        stage: "completed".to_string(),
        downloaded_bytes: fs::metadata(&installer_path).map(|m| m.len()).unwrap_or(0),
        total_bytes: fs::metadata(&installer_path).ok().map(|m| m.len()),
        percent: Some(100),
        message: if should_exit {
            "安装程序已启动，即将自动关闭当前窗口完成升级...".to_string()
        } else {
            "安装包已打开，请按系统提示完成替换升级。".to_string()
        },
    });

    if should_exit {
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(450)).await;
            handle.exit(0);
        });
    }

    Ok(UpdateInstallResult {
        launched: true,
        will_exit: should_exit,
        installer_path: installer_path.to_string_lossy().to_string(),
        message: if should_exit {
            "安装程序已启动，软件即将自动退出以完成更新".to_string()
        } else {
            "安装包已下载并打开".to_string()
        },
    })
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(err)]
pub async fn app_open_release_page(url: String) -> Result<(), AppError> {
    let parsed = validate_release_html_url(&url)?;
    open_url_in_browser(&parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn semver_comparison_handles_prerelease_and_v_prefix() {
        assert!(is_newer_version("2.0.0-alpha.1", "2.0.0"));
        assert!(is_newer_version("2.0.0-alpha.1", "v2.0.0-alpha.2"));
        assert!(is_newer_version("2.0.0-alpha.2", "2.0.0-beta.1"));
        assert!(is_newer_version("1.9.1", "v2.0.0-alpha.1"));
        assert!(!is_newer_version("2.0.0-alpha.1", "v1.9.1"));
        assert!(!is_newer_version("2.0.0", "v2.0.0"));
        assert!(!is_newer_version("2.0.1", "2.0.0"));
    }

    #[test]
    fn url_and_filename_validation_blocks_untrusted_hosts_and_traversal() {
        assert!(
            validate_release_download_url(
                "https://github.com/Congmoow/QuestPilot/releases/download/v2.0.0/QuestPilot_2.0.0_x64-setup.exe",
                false
            )
            .is_ok()
        );
        // 初始地址禁止直接指定共享 CDN，仅允许重定向跳跟随
        assert!(
            validate_release_download_url(
                "https://objects.githubusercontent.com/github-production-release-asset/foo.exe",
                false
            )
            .is_err()
        );
        assert!(
            validate_release_redirect_url(
                "https://objects.githubusercontent.com/github-production-release-asset/foo.exe",
                false
            )
            .is_ok()
        );
        assert!(
            validate_release_redirect_url("https://evil.example.com/QuestPilot-setup.exe", false)
                .is_err()
        );
        assert!(
            validate_release_download_url("https://evil.example.com/QuestPilot-setup.exe", false)
                .is_err()
        );
        assert!(
            validate_release_download_url(
                "http://github.com/Congmoow/QuestPilot/releases/download/v2.0.0/a.exe",
                false
            )
            .is_err()
        );
        assert!(
            sanitize_asset_filename_for_os("QuestPilot_2.0.0_x64-setup.exe", "windows").is_ok()
        );
        assert!(sanitize_asset_filename_for_os("QuestPilot_2.0.0_aarch64.dmg", "windows").is_err());
        assert!(sanitize_asset_filename_for_os("QuestPilot_2.0.0_aarch64.dmg", "macos").is_ok());
        assert!(sanitize_asset_filename_for_os("../evil.exe", "windows").is_err());
        assert!(sanitize_asset_filename_for_os("script.bat", "windows").is_err());
    }

    fn platform_test_asset_name(version: &str) -> String {
        match std::env::consts::OS {
            "macos" => format!("QuestPilot_{version}_aarch64.dmg"),
            "linux" => format!("QuestPilot_{version}_amd64.AppImage"),
            _ => format!("QuestPilot_{version}_x64-setup.exe"),
        }
    }

    #[tokio::test]
    async fn checks_mock_github_release_and_downloads_installer_with_progress() {
        let payload = b"FAKE_EXE_PAYLOAD";
        let expected_sha = encode_hex_lower(&Sha256::digest(payload));
        let expected_sha_for_server = expected_sha.clone();
        let asset_name = platform_test_asset_name("2.0.1");
        let asset_name_for_server = asset_name.clone();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            // 1. 响应 /releases/latest
            let (mut sock1, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let _ = sock1.read(&mut buf).await.unwrap();
            let release_json = serde_json::json!({
                "tag_name": "v2.0.1",
                "name": "QuestPilot v2.0.1",
                "body": "### 本次更新\n- 支持应用内一键更新",
                "draft": false,
                "html_url": "https://github.com/Congmoow/QuestPilot/releases/tag/v2.0.1",
                "published_at": "2026-12-13T12:00:00Z",
                "assets": [
                    {
                        "name": asset_name_for_server,
                        "browser_download_url": format!("http://{addr}/download/{asset_name_for_server}"),
                        "size": payload.len(),
                        "digest": format!("sha256:{expected_sha_for_server}")
                    }
                ]
            })
            .to_string();
            let resp1 = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                release_json.len(),
                release_json
            );
            sock1.write_all(resp1.as_bytes()).await.unwrap();

            // 2. 响应安装包下载
            let (mut sock2, _) = listener.accept().await.unwrap();
            let _ = sock2.read(&mut buf).await.unwrap();
            let resp2 = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            sock2.write_all(resp2.as_bytes()).await.unwrap();
            sock2.write_all(payload).await.unwrap();
        });

        let (check, verified) = check_update_with_base(
            "2.0.0",
            &format!("http://{addr}"),
            std::env::consts::OS,
            std::env::consts::ARCH,
        )
        .await
        .expect("更新检查应成功");
        let verified = verified.expect("包含合法 digest 时应返回已校验更新元数据");
        assert!(check.has_update);
        assert_eq!(check.latest_version, "2.0.1");
        assert!(check.can_direct_install);
        assert_eq!(verified.expected_sha256, expected_sha);
        assert_eq!(check.asset_name.as_deref(), Some(asset_name.as_str()));

        let dir = TempDir::new().unwrap();
        let mut stages = Vec::new();
        let saved = download_installer_to_dir(
            &verified.asset_url,
            &verified.asset_name,
            &verified.version,
            verified.asset_size,
            &verified.expected_sha256,
            dir.path(),
            true,
            |p| stages.push(p.stage),
        )
        .await
        .expect("下载安装包应成功");

        assert!(saved.exists());
        assert_eq!(fs::read(&saved).unwrap(), payload);
        assert!(stages.iter().any(|s| s == "downloading"));
        assert!(stages.iter().any(|s| s == "launching"));
        server.await.unwrap();
    }

    #[tokio::test]
    async fn download_rejects_tampered_sha256_and_missing_digest_disables_direct_install() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let asset_name = platform_test_asset_name("2.0.2");
        let asset_name_for_server = asset_name.clone();

        let server = tokio::spawn(async move {
            // 1. 响应不含 digest / SHA256SUMS.txt 的 release
            let (mut sock1, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let _ = sock1.read(&mut buf).await.unwrap();
            let release_json = serde_json::json!({
                "tag_name": "v2.0.2",
                "draft": false,
                "assets": [
                    {
                        "name": asset_name_for_server,
                        "browser_download_url": format!("http://{addr}/download/{asset_name_for_server}"),
                        "size": 10
                    }
                ]
            })
            .to_string();
            let resp1 = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                release_json.len(),
                release_json
            );
            sock1.write_all(resp1.as_bytes()).await.unwrap();

            // 2. 响应被篡改的安装包内容
            let (mut sock2, _) = listener.accept().await.unwrap();
            let _ = sock2.read(&mut buf).await.unwrap();
            let tampered = b"EVIL_BYTES";
            let resp2 = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                tampered.len()
            );
            sock2.write_all(resp2.as_bytes()).await.unwrap();
            sock2.write_all(tampered).await.unwrap();
        });

        let (check, verified) = check_update_with_base(
            "2.0.0",
            &format!("http://{addr}"),
            std::env::consts::OS,
            std::env::consts::ARCH,
        )
        .await
        .unwrap();
        assert!(check.has_update);
        assert!(!check.can_direct_install);
        assert!(verified.is_none());

        let dir = TempDir::new().unwrap();
        let expected_good_sha = encode_hex_lower(&Sha256::digest(b"GOOD_BYTES"));
        let err = download_installer_to_dir(
            &format!("http://{addr}/download/{asset_name}"),
            &asset_name,
            "2.0.2",
            Some(10),
            &expected_good_sha,
            dir.path(),
            true,
            |_| {},
        )
        .await
        .expect_err("SHA-256 不匹配必须中止并报错");
        assert!(err.message.contains("SHA-256"));
        assert!(!dir.path().join("2.0.2").join(&asset_name).exists());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn prerelease_client_discovers_newer_prerelease_and_stable_graduation() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let fake_sha = encode_hex_lower(&Sha256::digest(b"RELEASE_PLACEHOLDER"));

        let server = tokio::spawn(async move {
            let releases_json = serde_json::json!([
                {
                    "tag_name": "v2.0.0-beta.2",
                    "name": "v2.0.0-beta.2",
                    "body": "新增 AI Tool Calling 与后台语义模型下载",
                    "draft": false,
                    "prerelease": true,
                    "html_url": "https://github.com/Congmoow/QuestPilot/releases/tag/v2.0.0-beta.2",
                    "published_at": "2026-12-14T07:43:00Z",
                    "assets": [
                        {
                            "name": "QuestPilot_2.0.0-beta.2_x64-setup.exe",
                            "browser_download_url": "https://github.com/Congmoow/QuestPilot/releases/download/v2.0.0-beta.2/QuestPilot_2.0.0-beta.2_x64-setup.exe",
                            "size": 21923533,
                            "digest": format!("sha256:{fake_sha}")
                        }
                    ]
                },
                {
                    "tag_name": "v2.0.0-beta.1",
                    "name": "v2.0.0-beta.1",
                    "body": "beta.1",
                    "draft": false,
                    "prerelease": true,
                    "html_url": "https://github.com/Congmoow/QuestPilot/releases/tag/v2.0.0-beta.1",
                    "published_at": "2026-12-14T01:43:00Z",
                    "assets": []
                },
                {
                    "tag_name": "v1.9.1",
                    "name": "v1.9.1",
                    "body": "legacy stable",
                    "draft": false,
                    "prerelease": false,
                    "html_url": "https://github.com/Congmoow/QuestPilot/releases/tag/v1.9.1",
                    "published_at": "2026-12-08T05:58:00Z",
                    "assets": []
                }
            ])
            .to_string();

            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let n = sock.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            assert!(
                req.contains("/releases?per_page=20"),
                "预发布客户端应查询 releases 列表，实际请求: {req}"
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                releases_json.len(),
                releases_json
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
        });

        let (check, _verified) = check_update_with_base(
            "2.0.0-beta.1",
            &format!("http://{addr}"),
            "windows",
            "x86_64",
        )
        .await
        .expect("预发布通道检查更新应成功");

        assert!(check.has_update);
        assert_eq!(check.current_version, "2.0.0-beta.1");
        assert_eq!(check.latest_version, "2.0.0-beta.2");
        assert!(check.can_direct_install);
        assert_eq!(
            check.asset_name.as_deref(),
            Some("QuestPilot_2.0.0-beta.2_x64-setup.exe")
        );
        server.await.unwrap();
    }

    #[test]
    fn parses_sha256sums_lines() {
        let h = "a".repeat(64);
        let sums = format!("# comment\n{h} *QuestPilot_2.0.1_x64-setup.exe\n");
        assert_eq!(
            parse_sha256sums_for_asset(&sums, "QuestPilot_2.0.1_x64-setup.exe"),
            Some(h.clone())
        );
        assert_eq!(parse_sha256sums_for_asset(&h, "any.exe"), Some(h));
        assert_eq!(parse_sha256sums_for_asset("not-a-hash file.exe", "file.exe"), None);
    }
}
