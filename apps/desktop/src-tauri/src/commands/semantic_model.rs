//! 本地按需语义模型（`BAAI/bge-small-zh-v1.5`，纯 Rust Candle 后端）下载、校验与热切换命令。
//!
//! 特点：
//! - 零安装包膨胀：默认使用零体积 `LocalNgramEmbedder`，用户可在设置页按需下载 ~91.8 MB 权重；
//! - 支持 HuggingFace 官方源与 HF-Mirror 国内镜像，经 `reqwest` 自动跟随 302 跳转（彻底规避 `hf-hub` 缺 `ETag` 报错）；
//! - 逐文件流式写入 `.part` 临时文件并做严格 SHA-256 校验，通过 Tauri `Channel` 实时推送进度，支持随时取消与断点续传；
//! - 切换回轻量模式或删除模型时立即释放内存中的模型权重并清理磁盘空间。

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use qp_app::SettingsPort;
use qp_domain::AppError;
#[cfg(feature = "local-bert")]
use qp_embed::local_bert::LocalBertEmbedder;
use qp_embed::{
    BGE_SMALL_ZH_ARTIFACTS, BGE_SMALL_ZH_BACKEND_KEY, BGE_SMALL_ZH_HF_REPO, BGE_SMALL_ZH_HF_REV,
    BGE_SMALL_ZH_MODEL_ID, BGE_SMALL_ZH_TOTAL_BYTES, EmbeddingProvider, LocalNgramEmbedder,
    ModelArtifactSpec,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::State;
use tauri::ipc::Channel;
use tokio::sync::oneshot;

use crate::state::AppState;

const SETTING_SEMANTIC_BACKEND: &str = "semantic_embed_backend";
const NGRAM_BACKEND_KEY: &str = "ngram";

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SemanticModelStatus {
    pub active_backend: String,
    pub model_id: String,
    pub dimension: u32,
    pub downloaded: bool,
    pub loaded: bool,
    pub disk_size_bytes: u64,
    pub expected_size_bytes: u64,
    pub model_dir: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SemanticModelDownloadEvent {
    Progress {
        file: String,
        #[serde(rename = "downloadedBytes")]
        downloaded_bytes: u64,
        #[serde(rename = "totalBytes")]
        total_bytes: u64,
        percent: u8,
        phase: String,
    },
    Completed {
        status: SemanticModelStatus,
    },
    Cancelled,
    Error {
        message: String,
    },
}

#[cfg(feature = "local-bert")]
async fn load_local_bert_embedder(
    model_dir: PathBuf,
) -> Result<Arc<dyn EmbeddingProvider>, AppError> {
    let embedder = tokio::task::spawn_blocking(move || {
        LocalBertEmbedder::from_dir(&model_dir, BGE_SMALL_ZH_MODEL_ID)
    })
    .await
    .map_err(|e| AppError::config(format!("加载本地语义模型任务失败: {e}")))?
    .map_err(AppError::config)?;
    Ok(Arc::new(embedder))
}

#[cfg(not(feature = "local-bert"))]
async fn load_local_bert_embedder(
    _model_dir: PathBuf,
) -> Result<Arc<dyn EmbeddingProvider>, AppError> {
    Err(AppError::config(
        "当前为轻量开发构建（dev-lite），未编译本地 BERT 引擎；如需本地语义模型请使用完整模式（pnpm run tauri:dev）",
    ))
}

fn resolve_download_base(source: Option<&str>) -> &'static str {
    match source.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("hf-mirror") | Some("mirror") => "https://hf-mirror.com",
        _ => "https://huggingface.co",
    }
}

fn inspect_model_dir(dir: &Path) -> (bool, u64) {
    let mut all_present = true;
    let mut total_bytes = 0_u64;
    for spec in BGE_SMALL_ZH_ARTIFACTS {
        let p = dir.join(spec.filename);
        match fs::metadata(&p) {
            Ok(meta) if meta.is_file() && meta.len() == spec.expected_bytes => {
                total_bytes = total_bytes.saturating_add(meta.len());
            }
            Ok(meta) if meta.is_file() => {
                total_bytes = total_bytes.saturating_add(meta.len());
                all_present = false;
            }
            _ => {
                all_present = false;
            }
        }
    }
    (all_present, total_bytes)
}

fn verify_file_sha256(path: &Path, expected_hex: &str) -> Result<bool, String> {
    let mut file = File::open(path).map_err(|e| format!("打开文件校验失败: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0_u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("读取文件校验失败: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual_hex = format!("{:x}", hasher.finalize());
    Ok(actual_hex.eq_ignore_ascii_case(expected_hex))
}

pub async fn build_status_with_state(state: &AppState) -> SemanticModelStatus {
    let store = state.current_store().await;
    let embedder = store.current_embedder();
    let model_id = embedder.model_id().to_string();
    let dimension = embedder.dimension() as u32;
    let loaded = model_id == BGE_SMALL_ZH_MODEL_ID;
    let model_dir = state.semantic_model_dir();
    let (downloaded, disk_size_bytes) = inspect_model_dir(&model_dir);

    let persisted = SettingsPort::get_setting(store.as_ref(), SETTING_SEMANTIC_BACKEND)
        .await
        .ok()
        .flatten();
    let active_backend =
        if loaded || (persisted.as_deref() == Some(BGE_SMALL_ZH_BACKEND_KEY) && downloaded) {
            BGE_SMALL_ZH_BACKEND_KEY.to_string()
        } else {
            NGRAM_BACKEND_KEY.to_string()
        };

    SemanticModelStatus {
        active_backend,
        model_id,
        dimension,
        downloaded,
        loaded,
        disk_size_bytes,
        expected_size_bytes: BGE_SMALL_ZH_TOTAL_BYTES,
        model_dir: model_dir.to_string_lossy().into_owned(),
    }
}

#[derive(Clone, Copy)]
struct DownloadProgressWindow {
    completed_before: u64,
    total_all: u64,
}

async fn download_artifact_with_verify(
    client: &reqwest::Client,
    url: &str,
    dest_dir: &Path,
    spec: &ModelArtifactSpec,
    window: DownloadProgressWindow,
    abort_rx: &mut oneshot::Receiver<()>,
    mut on_progress: impl FnMut(&str, u64, u64, u8, &str),
) -> Result<bool, String> {
    let DownloadProgressWindow {
        completed_before,
        total_all,
    } = window;
    let final_path = dest_dir.join(spec.filename);
    // 已存在且哈希一致时直接跳过，支持断点续传
    if final_path.is_file()
        && fs::metadata(&final_path)
            .map(|m| m.len() == spec.expected_bytes)
            .unwrap_or(false)
        && verify_file_sha256(&final_path, spec.sha256_hex).unwrap_or(false)
    {
        let done = completed_before + spec.expected_bytes;
        let pct = ((done * 100) / total_all.max(1)).min(99) as u8;
        on_progress(spec.filename, done, total_all, pct, "verifying");
        return Ok(false);
    }

    let part_path = dest_dir.join(format!("{}.part", spec.filename));
    let _ = fs::remove_file(&part_path);

    let mut response = tokio::select! {
        _ = &mut *abort_rx => return Ok(true),
        res = client.get(url).send() => {
            res.map_err(|e| format!("下载 {} 网络请求失败: {e}", spec.filename))?
        }
    };

    if !response.status().is_success() {
        return Err(format!(
            "下载 {} 失败，服务器返回 HTTP {}",
            spec.filename,
            response.status()
        ));
    }

    let mut file = File::create(&part_path)
        .map_err(|e| format!("创建临时模型文件 {} 失败: {e}", spec.filename))?;
    let mut hasher = Sha256::new();
    let mut file_written = 0_u64;
    let mut last_reported = 0_u64;

    loop {
        let next_chunk = tokio::select! {
            _ = &mut *abort_rx => {
                drop(file);
                let _ = fs::remove_file(&part_path);
                return Ok(true);
            }
            chunk = response.chunk() => {
                chunk.map_err(|e| format!("读取 {} 数据流失败: {e}", spec.filename))?
            }
        };

        let Some(bytes) = next_chunk else {
            break;
        };
        file.write_all(&bytes)
            .map_err(|e| format!("写入 {} 失败: {e}", spec.filename))?;
        hasher.update(&bytes);
        file_written = file_written.saturating_add(bytes.len() as u64);

        if file_written.saturating_sub(last_reported) >= 256 * 1024
            || file_written >= spec.expected_bytes
        {
            last_reported = file_written;
            let overall = completed_before.saturating_add(file_written);
            let pct = ((overall * 100) / total_all.max(1)).min(99) as u8;
            on_progress(spec.filename, overall, total_all, pct, "downloading");
        }
    }

    file.flush()
        .map_err(|e| format!("落盘 {} 失败: {e}", spec.filename))?;
    drop(file);

    let actual_hex = format!("{:x}", hasher.finalize());
    if !actual_hex.eq_ignore_ascii_case(spec.sha256_hex) {
        let _ = fs::remove_file(&part_path);
        return Err(format!(
            "{} SHA-256 校验失败（期望 {}，实际 {}），已自动清理损坏文件",
            spec.filename,
            &spec.sha256_hex[..12],
            &actual_hex[..12]
        ));
    }

    if final_path.exists() {
        let _ = fs::remove_file(&final_path);
    }
    fs::rename(&part_path, &final_path).map_err(|e| format!("保存 {} 失败: {e}", spec.filename))?;

    let overall = completed_before.saturating_add(spec.expected_bytes);
    let pct = ((overall * 100) / total_all.max(1)).min(99) as u8;
    on_progress(spec.filename, overall, total_all, pct, "verifying");
    Ok(false)
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn semantic_model_get_status(
    state: State<'_, AppState>,
) -> Result<SemanticModelStatus, AppError> {
    Ok(build_status_with_state(&state).await)
}

fn shared_download_client() -> Result<&'static reqwest::Client, AppError> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(15))
                .timeout(Duration::from_secs(600))
                .redirect(reqwest::redirect::Policy::limited(10))
                .user_agent("QuestPilot/2.0")
                .build()
                .map_err(|e| format!("初始化下载客户端失败: {e}"))
        })
        .as_ref()
        .map_err(|msg| AppError::config(msg.clone()))
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, on_event), err)]
pub async fn semantic_model_download(
    state: State<'_, AppState>,
    source: Option<String>,
    on_event: Channel<SemanticModelDownloadEvent>,
) -> Result<SemanticModelStatus, AppError> {
    if !cfg!(feature = "local-bert") {
        let msg = "当前为轻量开发构建（dev-lite），未编译本地 BERT 引擎；如需本地语义模型请使用完整模式（pnpm run tauri:dev）".to_string();
        let _ = on_event.send(SemanticModelDownloadEvent::Error {
            message: msg.clone(),
        });
        return Err(AppError::config(msg));
    }

    let model_dir = state.semantic_model_dir();
    fs::create_dir_all(&model_dir)
        .map_err(|e| AppError::config(format!("创建本地模型目录失败: {e}")))?;

    let base_url = resolve_download_base(source.as_deref());
    let client = shared_download_client()?.clone();

    let mut abort_rx = state.register_semantic_download_abort();

    let result: Result<bool, String> = async {
        let mut completed_before = 0_u64;
        for spec in BGE_SMALL_ZH_ARTIFACTS {
            let url = format!(
                "{base_url}/{BGE_SMALL_ZH_HF_REPO}/resolve/{BGE_SMALL_ZH_HF_REV}/{}",
                spec.filename
            );
            let cancelled = download_artifact_with_verify(
                &client,
                &url,
                &model_dir,
                spec,
                DownloadProgressWindow {
                    completed_before,
                    total_all: BGE_SMALL_ZH_TOTAL_BYTES,
                },
                &mut abort_rx,
                |file, downloaded_bytes, total_bytes, percent, phase| {
                    let _ = on_event.send(SemanticModelDownloadEvent::Progress {
                        file: file.to_string(),
                        downloaded_bytes,
                        total_bytes,
                        percent,
                        phase: phase.to_string(),
                    });
                },
            )
            .await?;
            if cancelled {
                return Ok(true);
            }
            completed_before = completed_before.saturating_add(spec.expected_bytes);
        }
        Ok(false)
    }
    .await;

    state.clear_semantic_download_abort();

    match result {
        Ok(true) => {
            let _ = on_event.send(SemanticModelDownloadEvent::Cancelled);
            return Ok(build_status_with_state(&state).await);
        }
        Err(msg) => {
            let _ = on_event.send(SemanticModelDownloadEvent::Error {
                message: msg.clone(),
            });
            return Err(AppError::config(msg));
        }
        Ok(false) => {}
    }

    let _ = on_event.send(SemanticModelDownloadEvent::Progress {
        file: "model.safetensors".into(),
        downloaded_bytes: BGE_SMALL_ZH_TOTAL_BYTES,
        total_bytes: BGE_SMALL_ZH_TOTAL_BYTES,
        percent: 99,
        phase: "loading".into(),
    });

    let embedder = load_local_bert_embedder(model_dir.clone()).await?;

    let store = state.current_store().await;
    store.set_embedder(embedder);
    let _ = SettingsPort::set_setting(
        store.as_ref(),
        SETTING_SEMANTIC_BACKEND,
        BGE_SMALL_ZH_BACKEND_KEY,
    )
    .await;

    let status = build_status_with_state(&state).await;
    let _ = on_event.send(SemanticModelDownloadEvent::Completed {
        status: status.clone(),
    });
    Ok(status)
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
pub async fn semantic_model_abort_download(state: State<'_, AppState>) -> Result<bool, AppError> {
    Ok(state.abort_semantic_download())
}

pub async fn set_backend_with_state(
    state: &AppState,
    backend: String,
) -> Result<SemanticModelStatus, AppError> {
    let store = state.current_store().await;
    match backend.trim() {
        NGRAM_BACKEND_KEY => {
            store.set_embedder(Arc::new(LocalNgramEmbedder::default()));
            SettingsPort::set_setting(store.as_ref(), SETTING_SEMANTIC_BACKEND, NGRAM_BACKEND_KEY)
                .await?;
            Ok(build_status_with_state(state).await)
        }
        BGE_SMALL_ZH_BACKEND_KEY => {
            let model_dir = state.semantic_model_dir();
            let (downloaded, _) = inspect_model_dir(&model_dir);
            if !downloaded {
                return Err(AppError::config(
                    "尚未下载 BGE-Small-ZH 本地模型，请先点击按需下载",
                ));
            }
            let embedder = load_local_bert_embedder(model_dir).await?;

            store.set_embedder(embedder);
            SettingsPort::set_setting(
                store.as_ref(),
                SETTING_SEMANTIC_BACKEND,
                BGE_SMALL_ZH_BACKEND_KEY,
            )
            .await?;
            Ok(build_status_with_state(state).await)
        }
        other => Err(AppError::config(format!("不支持的语义引擎类型: {other}"))),
    }
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn semantic_model_set_backend(
    state: State<'_, AppState>,
    backend: String,
) -> Result<SemanticModelStatus, AppError> {
    set_backend_with_state(state.inner(), backend).await
}

pub async fn delete_model_with_state(state: &AppState) -> Result<SemanticModelStatus, AppError> {
    let _ = state.abort_semantic_download();
    let store = state.current_store().await;
    // 先切换回轻量 n-gram 释放内存中的 mmap 句柄，避免 Windows 文件锁阻止删除 model.safetensors
    store.set_embedder(Arc::new(LocalNgramEmbedder::default()));
    SettingsPort::set_setting(store.as_ref(), SETTING_SEMANTIC_BACKEND, NGRAM_BACKEND_KEY).await?;

    let model_dir = state.semantic_model_dir();
    if model_dir.exists() {
        fs::remove_dir_all(&model_dir)
            .map_err(|e| AppError::config(format!("清理本地语义模型文件失败: {e}")))?;
    }
    Ok(build_status_with_state(state).await)
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state), err)]
pub async fn semantic_model_delete(
    state: State<'_, AppState>,
) -> Result<SemanticModelStatus, AppError> {
    delete_model_with_state(state.inner()).await
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    #[tokio::test]
    async fn artifact_downloader_verifies_sha256_and_rejects_tampered_payload() {
        let payload = b"{\"hidden_size\":512,\"vocab_size\":21128}";
        let expected_sha = format!("{:x}", Sha256::digest(payload));
        let expected_len = payload.len() as u64;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut req_buf = [0_u8; 512];
                let _ = sock.read(&mut req_buf).await;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                sock.write_all(resp.as_bytes()).await.unwrap();
                sock.write_all(payload).await.unwrap();
            }
        });

        let temp = tempfile::tempdir().unwrap();
        let client = reqwest::Client::new();
        let url = format!("http://{addr}/config.json");

        // 1. 合法哈希应通过校验并落盘
        let good_spec = ModelArtifactSpec {
            filename: "config.json",
            expected_bytes: expected_len,
            sha256_hex: Box::leak(expected_sha.into_boxed_str()),
        };
        let (_tx, mut rx) = oneshot::channel();
        let mut saw_progress = false;
        let cancelled = download_artifact_with_verify(
            &client,
            &url,
            temp.path(),
            &good_spec,
            DownloadProgressWindow {
                completed_before: 0,
                total_all: expected_len,
            },
            &mut rx,
            |_, _, _, _, _| saw_progress = true,
        )
        .await
        .unwrap();
        assert!(!cancelled);
        assert!(saw_progress);
        assert_eq!(fs::read(temp.path().join("config.json")).unwrap(), payload);

        // 2. 篡改哈希必须拦截并清理 .part
        let bad_spec = ModelArtifactSpec {
            filename: "tampered.json",
            expected_bytes: expected_len,
            sha256_hex: "0000000000000000000000000000000000000000000000000000000000000000",
        };
        let (_tx2, mut rx2) = oneshot::channel();
        let err = download_artifact_with_verify(
            &client,
            &url,
            temp.path(),
            &bad_spec,
            DownloadProgressWindow {
                completed_before: 0,
                total_all: expected_len,
            },
            &mut rx2,
            |_, _, _, _, _| {},
        )
        .await
        .unwrap_err();
        assert!(err.contains("SHA-256"), "unexpected error: {err}");
        assert!(!temp.path().join("tampered.json").exists());
        assert!(!temp.path().join("tampered.json.part").exists());

        server.await.unwrap();
    }
}
