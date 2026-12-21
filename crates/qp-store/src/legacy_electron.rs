use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use qp_domain::{DomainError, ErrorCode};
use serde::Serialize;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection, Row};

const LEGACY_DATABASE_FILE_NAMES: [&str; 2] = ["questpilot.db", "question-bank.db"];
const LEGACY_USER_DATA_DIRS: [&str; 4] = [
    "QuestPilot",
    "questpilot",
    "question-bank-assistant",
    "题库助手",
];

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LegacyDatabaseCandidate {
    pub path: String,
    pub exists: bool,
    pub has_user_data: bool,
    pub inspect_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LegacyDatabaseStatus {
    pub target_path: String,
    pub target_exists: bool,
    pub target_has_user_data: bool,
    pub candidates: Vec<LegacyDatabaseCandidate>,
    pub recommended_action: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LegacyDatabaseReplaceResult {
    pub success: bool,
    pub backup_path: Option<PathBuf>,
    pub source_path: PathBuf,
    pub target_path: PathBuf,
}

pub fn legacy_database_candidates(target_path: &Path) -> Vec<PathBuf> {
    let Some(target_dir) = target_path.parent() else {
        return Vec::new();
    };

    let mut candidates = Vec::new();
    for file_name in LEGACY_DATABASE_FILE_NAMES {
        candidates.push(target_dir.join(file_name));
    }

    if let Some(app_data_dir) = target_dir.parent() {
        for dir_name in LEGACY_USER_DATA_DIRS {
            for file_name in LEGACY_DATABASE_FILE_NAMES {
                candidates.push(app_data_dir.join(dir_name).join(file_name));
            }
        }
    }

    candidates
        .into_iter()
        .filter(|candidate| candidate != target_path)
        .fold(Vec::new(), |mut unique, candidate| {
            if !unique.contains(&candidate) {
                unique.push(candidate);
            }
            unique
        })
}

pub async fn legacy_database_status(
    target_path: &Path,
    legacy_candidates: &[PathBuf],
) -> Result<LegacyDatabaseStatus, DomainError> {
    let target_exists = target_path.exists();
    let target_has_user_data = if target_exists {
        database_has_user_data(target_path).await?
    } else {
        false
    };

    let mut candidates = Vec::with_capacity(legacy_candidates.len());
    for candidate in legacy_candidates {
        let exists = candidate.exists();
        let inspection = if exists {
            database_has_user_data(candidate).await
        } else {
            Ok(false)
        };
        let (has_user_data, inspect_error) = match inspection {
            Ok(value) => (value, None),
            Err(err) => (false, Some(err.to_string())),
        };
        candidates.push(LegacyDatabaseCandidate {
            path: candidate.to_string_lossy().to_string(),
            exists,
            has_user_data,
            inspect_error,
        });
    }

    let has_legacy_user_data = candidates.iter().any(|c| c.has_user_data);
    let recommended_action = if !has_legacy_user_data {
        "none"
    } else if !target_exists || !target_has_user_data {
        "auto_migrate"
    } else {
        "requires_explicit_reset"
    }
    .to_string();

    Ok(LegacyDatabaseStatus {
        target_path: target_path.to_string_lossy().to_string(),
        target_exists,
        target_has_user_data,
        candidates,
        recommended_action,
    })
}

pub async fn migrate_legacy_database(
    target_path: &Path,
    legacy_candidates: &[PathBuf],
) -> Result<(), DomainError> {
    if target_path.exists() && database_has_user_data(target_path).await? {
        return Ok(());
    }

    let mut found: Option<&Path> = None;
    for candidate in legacy_candidates {
        if candidate.exists() && database_has_user_data(candidate).await.unwrap_or(false) {
            found = Some(candidate.as_path());
            break;
        }
    }

    let Some(legacy_path) = found else {
        return Ok(());
    };

    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| DomainError::Config(format!("创建数据库目录失败: {error}")))?;
    }

    fs::copy(legacy_path, target_path)
        .map_err(|error| DomainError::Migration(format!("迁移旧数据库失败: {error}")))?;
    Ok(())
}

pub async fn validate_legacy_replace_candidate(
    legacy_path: &Path,
    legacy_candidates: &[PathBuf],
    confirmation: &str,
) -> Result<(), DomainError> {
    if confirmation != "BACKUP_AND_REPLACE" {
        return Err(DomainError::validation(
            ErrorCode::LegacyMigrationRejected,
            "请确认备份并替换现有数据库",
        ));
    }

    if !is_allowed_legacy_candidate(legacy_path, legacy_candidates)? {
        return Err(DomainError::validation(
            ErrorCode::LegacyMigrationRejected,
            "旧数据库路径不在候选列表中",
        ));
    }

    if !legacy_path.exists() || !database_has_user_data(legacy_path).await? {
        return Err(DomainError::validation(
            ErrorCode::LegacyMigrationRejected,
            "旧数据库不存在或没有可迁移的用户数据",
        ));
    }

    Ok(())
}

pub async fn replace_target_with_legacy_candidate(
    target_path: &Path,
    legacy_path: &Path,
    legacy_candidates: &[PathBuf],
    confirmation: &str,
) -> Result<LegacyDatabaseReplaceResult, DomainError> {
    validate_legacy_replace_candidate(legacy_path, legacy_candidates, confirmation).await?;

    if let Some(parent) = target_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| DomainError::Config(format!("创建数据库目录失败: {error}")))?;
    }

    let temp_path = unique_sibling_path(target_path, "replace", ".tmp")?;
    fs::copy(legacy_path, &temp_path)
        .map_err(|error| DomainError::Migration(format!("准备替换数据库失败: {error}")))?;

    let backup_path = if target_path.exists() {
        let backup_path = unique_sibling_path(target_path, "backup", "")?;
        rename_with_windows_retry(target_path, &backup_path)
            .await
            .map_err(|error| DomainError::Migration(format!("备份现有数据库失败: {error}")))?;
        remove_wal_sidecars(target_path);
        match rename_with_windows_retry(&temp_path, target_path).await {
            Ok(()) => Some(backup_path),
            Err(error) => {
                let _ = rename_with_windows_retry(&backup_path, target_path).await;
                let _ = fs::remove_file(&temp_path);
                return Err(DomainError::Migration(format!("替换数据库失败: {error}")));
            }
        }
    } else {
        remove_wal_sidecars(target_path);
        rename_with_windows_retry(&temp_path, target_path)
            .await
            .map_err(|error| {
                let _ = fs::remove_file(&temp_path);
                DomainError::Migration(format!("替换数据库失败: {error}"))
            })?;
        None
    };

    Ok(LegacyDatabaseReplaceResult {
        success: true,
        backup_path,
        source_path: legacy_path.to_path_buf(),
        target_path: target_path.to_path_buf(),
    })
}

async fn rename_with_windows_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut last_err = None;
    for attempt in 0..25 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(err)
                if attempt < 24
                    && (matches!(err.raw_os_error(), Some(5 | 32 | 33))
                        || err.kind() == std::io::ErrorKind::PermissionDenied) =>
            {
                last_err = Some(err);
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(err) => return Err(err),
        }
    }
    Err(last_err.unwrap_or_else(|| std::io::Error::other("重命名数据库文件失败")))
}

fn remove_wal_sidecars(db_path: &Path) {
    let base = db_path.as_os_str();
    for suffix in ["-wal", "-shm"] {
        let mut sidecar = base.to_os_string();
        sidecar.push(suffix);
        let sidecar_path = PathBuf::from(sidecar);
        if sidecar_path.exists() {
            let _ = fs::remove_file(sidecar_path);
        }
    }
}

fn unique_sibling_path(target_path: &Path, label: &str, ext: &str) -> Result<PathBuf, DomainError> {
    let file_name = target_path
        .file_name()
        .and_then(|v| v.to_str())
        .ok_or_else(|| DomainError::Config("目标数据库路径无效".to_string()))?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| DomainError::Config(format!("生成时间戳失败: {e}")))?
        .as_millis();

    for index in 0..1000 {
        let suffix = if index == 0 {
            String::new()
        } else {
            format!("-{index}")
        };
        let candidate =
            target_path.with_file_name(format!("{file_name}.{label}-{timestamp}{suffix}{ext}"));
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(DomainError::Config("无法生成唯一备份路径".to_string()))
}

fn is_allowed_legacy_candidate(
    legacy_path: &Path,
    legacy_candidates: &[PathBuf],
) -> Result<bool, DomainError> {
    let selected = legacy_path
        .canonicalize()
        .map_err(|e| DomainError::Config(format!("解析旧数据库路径失败: {e}")))?;

    for candidate in legacy_candidates {
        if !candidate.exists() {
            continue;
        }
        let canonical = candidate
            .canonicalize()
            .map_err(|e| DomainError::Config(format!("解析候选旧数据库路径失败: {e}")))?;
        if canonical == selected {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn database_has_user_data(path: &Path) -> Result<bool, DomainError> {
    let opts = SqliteConnectOptions::new().filename(path).read_only(true);
    let mut conn = opts
        .connect()
        .await
        .map_err(|e| DomainError::Database(format!("检查数据库内容失败: {e}")))?;

    let checks = [
        ("banks", "SELECT EXISTS(SELECT 1 FROM banks LIMIT 1)"),
        (
            "question_banks",
            "SELECT EXISTS(SELECT 1 FROM question_banks LIMIT 1)",
        ),
        (
            "questions",
            "SELECT EXISTS(SELECT 1 FROM questions LIMIT 1)",
        ),
        (
            "practice_sessions",
            "SELECT EXISTS(SELECT 1 FROM practice_sessions LIMIT 1)",
        ),
        (
            "practice_records",
            "SELECT EXISTS(SELECT 1 FROM practice_records LIMIT 1)",
        ),
        (
            "wrong_book",
            "SELECT EXISTS(SELECT 1 FROM wrong_book LIMIT 1)",
        ),
        ("settings", "SELECT EXISTS(SELECT 1 FROM settings LIMIT 1)"),
        ("drafts", "SELECT EXISTS(SELECT 1 FROM drafts LIMIT 1)"),
        (
            "chat_threads",
            "SELECT EXISTS(SELECT 1 FROM chat_threads LIMIT 1)",
        ),
        (
            "chat_history",
            "SELECT EXISTS(SELECT 1 FROM chat_history LIMIT 1)",
        ),
        (
            "operation_logs",
            "SELECT EXISTS(SELECT 1 FROM operation_logs LIMIT 1)",
        ),
        (
            "ai_prompts",
            "SELECT EXISTS(SELECT 1 FROM ai_prompts WHERE is_default = 0 LIMIT 1)",
        ),
    ];

    let mut outcome: Result<bool, DomainError> = Ok(false);
    for (table_name, row_sql) in checks {
        let exists: i64 = match sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        )
        .bind(table_name)
        .fetch_one(&mut conn)
        .await
        {
            Ok(val) => val,
            Err(e) => {
                outcome = Err(DomainError::Database(format!("检查数据表失败: {e}")));
                break;
            }
        };

        if exists == 1 {
            match sqlx::query(row_sql).fetch_one(&mut conn).await {
                Ok(row) => {
                    if row.get::<i64, _>(0) == 1 {
                        outcome = Ok(true);
                        break;
                    }
                }
                Err(e) => {
                    outcome = Err(DomainError::Database(format!("检查数据表内容失败: {e}")));
                    break;
                }
            }
        }
    }

    // 显式等待 sqlx-sqlite 后台 worker 释放文件句柄，杜绝 Windows rename 共享冲突 (os error 32)
    let _ = conn.close().await;
    outcome
}
