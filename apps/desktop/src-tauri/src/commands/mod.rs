pub mod ai_cmd;
pub mod ai_proxy;
pub mod ai_tools;
pub mod csv;
pub mod draft;
pub mod icon;
pub mod ingest;
pub mod knowledge;
pub mod mcp;
pub mod media;
pub mod practice;
pub mod prompt_chat;
pub mod question;
pub mod question_bank;
pub mod review;
pub mod semantic_model;
pub mod settings;
pub mod stats;
pub mod toml;
pub mod typeset;
pub mod updater;
pub mod web_collector;
pub(crate) mod web_collector_pta;
pub mod wrong_book;

use std::path::PathBuf;

use qp_domain::{ApiConfig, AppError};
use qp_store::{DATABASE_FILE_NAME, legacy_database_candidates};
use serde::Serialize;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SuccessResult {
    pub success: bool,
}

impl SuccessResult {
    pub const fn ok() -> Self {
        Self { success: true }
    }
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FileSaveResult {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub cancelled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub file_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub count: Option<usize>,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotResult {
    pub success: bool,
    pub path: String,
}

pub(crate) fn app_data_dir(app: &AppHandle) -> Result<PathBuf, AppError> {
    app.path()
        .app_data_dir()
        .map_err(|error| AppError::config(format!("获取应用数据目录失败: {error}")))
}

pub(crate) fn database_path(app: &AppHandle) -> Result<PathBuf, AppError> {
    Ok(app_data_dir(app)?.join(DATABASE_FILE_NAME))
}

pub(crate) fn legacy_candidates(app: &AppHandle) -> Result<Vec<PathBuf>, AppError> {
    Ok(legacy_database_candidates(&database_path(app)?))
}

pub(super) fn ai_config_from_domain(config: ApiConfig) -> crate::ai::AiConfig {
    crate::ai::AiConfig {
        api_key: config.api_key,
        api_url: config.api_url,
        model_id: config.model_id,
    }
}
