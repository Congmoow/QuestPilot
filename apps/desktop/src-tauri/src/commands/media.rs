//! 题目本地内容寻址图片库（`media/<sha256>.<ext>`）与只读自定义协议 `qp-media://`。
//!
//! 安全边界：
//! - 仅接受 PNG / JPEG / WebP / GIF / BMP（按真实文件头魔数校验，拒收 SVG/HTML/脚本）；
//! - 单图严格限制 <= 10 MB；
//! - 文件名由 SHA-256 哈希自动生成，协议读取端强制校验 `is_valid_media_filename`，彻底杜绝路径穿越。

use std::fs;
use std::path::Path;

use base64::Engine;
use qp_domain::{
    AppError, ErrorCode, QP_MEDIA_URI_PREFIX, is_valid_media_filename, media_mime_from_filename,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager, State};

use crate::state::AppState;

pub const MAX_QUESTION_IMAGE_BYTES: usize = 10 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SavedMediaAsset {
    pub filename: String,
    pub uri: String,
    pub mime_type: String,
    pub size: u32,
}

/// 根据文件头魔数识别受支持的图片格式，返回 `(ext, mime)`。
pub fn detect_image_format(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.len() >= 8 && bytes[..8] == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        return Some(("png", "image/png"));
    }
    if bytes.len() >= 3 && bytes[..3] == [0xFF, 0xD8, 0xFF] {
        return Some(("jpg", "image/jpeg"));
    }
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(("webp", "image/webp"));
    }
    if bytes.len() >= 6 && (&bytes[..6] == b"GIF87a" || &bytes[..6] == b"GIF89a") {
        return Some(("gif", "image/gif"));
    }
    if bytes.len() >= 2 && &bytes[..2] == b"BM" {
        return Some(("bmp", "image/bmp"));
    }
    None
}

/// 校验并按 SHA-256 内容寻址将图片字节写入 `media_dir`（同图自动去重复用）。
pub fn save_image_bytes(media_dir: &Path, bytes: &[u8]) -> Result<SavedMediaAsset, AppError> {
    if bytes.is_empty() {
        return Err(AppError::new(
            ErrorCode::ValidationFailed,
            "Validation",
            "图片内容为空",
        ));
    }
    if bytes.len() > MAX_QUESTION_IMAGE_BYTES {
        return Err(AppError::new(
            ErrorCode::ValidationFailed,
            "Validation",
            format!(
                "单张题目图片不能超过 {} MB",
                MAX_QUESTION_IMAGE_BYTES / (1024 * 1024)
            ),
        ));
    }

    let (ext, mime_type) = detect_image_format(bytes).ok_or_else(|| {
        AppError::new(
            ErrorCode::ValidationFailed,
            "Validation",
            "不支持的图片格式（仅支持 PNG / JPEG / WebP / GIF / BMP）",
        )
    })?;

    fs::create_dir_all(media_dir)
        .map_err(|e| AppError::io(format!("创建本地媒体目录失败: {e}")))?;

    let digest = Sha256::digest(bytes);
    let hex_hash = format!("{digest:x}");
    let filename = format!("{hex_hash}.{ext}");
    let target_path = media_dir.join(&filename);

    if !target_path.exists() {
        let tmp_path = media_dir.join(format!("{filename}.tmp.{}", std::process::id()));
        fs::write(&tmp_path, bytes).map_err(|e| AppError::io(format!("写入题目图片失败: {e}")))?;
        if let Err(err) = fs::rename(&tmp_path, &target_path) {
            let _ = fs::remove_file(&tmp_path);
            // 并发写入同一哈希文件时若目标已就绪则视为成功
            if !target_path.exists() {
                return Err(AppError::io(format!("落盘题目图片失败: {err}")));
            }
        }
    }

    Ok(SavedMediaAsset {
        uri: format!("{QP_MEDIA_URI_PREFIX}{filename}"),
        filename,
        mime_type: mime_type.to_string(),
        size: bytes.len().min(u32::MAX as usize) as u32,
    })
}

/// 解码纯 Base64 或 `data:image/...;base64,...` 载荷。
pub fn decode_base64_image_payload(raw: &str) -> Result<Vec<u8>, AppError> {
    let trimmed = raw.trim();
    let payload = if let Some(rest) = trimmed.strip_prefix("data:") {
        let Some((_meta, b64)) = rest.split_once(',') else {
            return Err(AppError::new(
                ErrorCode::ValidationFailed,
                "Validation",
                "无效的 Data URL 图片数据",
            ));
        };
        b64
    } else {
        trimmed
    };
    let compact: String = payload.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() {
        return Err(AppError::new(
            ErrorCode::ValidationFailed,
            "Validation",
            "图片 Base64 数据为空",
        ));
    }
    base64::engine::general_purpose::STANDARD
        .decode(&compact)
        .map_err(|e| {
            AppError::new(
                ErrorCode::ValidationFailed,
                "Validation",
                format!("图片 Base64 解码失败: {e}"),
            )
        })
}

pub fn save_image_base64_with_state(
    state: &AppState,
    base64_data: String,
) -> Result<SavedMediaAsset, AppError> {
    let bytes = decode_base64_image_payload(&base64_data)?;
    save_image_bytes(&state.media_dir(), &bytes)
}

pub fn read_media_file_with_state(
    state: &AppState,
    filename: &str,
) -> Result<(Vec<u8>, &'static str), AppError> {
    let clean = filename.trim_start_matches('/');
    let Some(mime) = media_mime_from_filename(clean) else {
        return Err(AppError::new(
            ErrorCode::ValidationFailed,
            "Validation",
            "非法媒体文件名",
        ));
    };
    let path = state.media_dir().join(clean);
    if !path.is_file() {
        return Err(AppError::new(
            ErrorCode::NotFound,
            "NotFound",
            "本地图片不存在",
        ));
    }
    let bytes = fs::read(&path).map_err(|e| AppError::io(format!("读取本地图片失败: {e}")))?;
    Ok((bytes, mime))
}

/// 供 Tauri `register_uri_scheme_protocol("qp-media", ...)` 调用的只读图片协议处理器。
pub fn serve_qp_media_request(
    app: &AppHandle,
    request: tauri::http::Request<Vec<u8>>,
) -> tauri::http::Response<Vec<u8>> {
    let build_err = |status: u16, msg: &str| {
        tauri::http::Response::builder()
            .status(status)
            .header("content-type", "text/plain; charset=utf-8")
            .body(msg.as_bytes().to_vec())
            .unwrap_or_default()
    };

    if request.method() != tauri::http::Method::GET && request.method() != tauri::http::Method::HEAD
    {
        return build_err(405, "Method Not Allowed");
    }

    let raw_path = request.uri().path();
    let filename = raw_path.trim_start_matches('/');
    if !is_valid_media_filename(filename) {
        return build_err(400, "Invalid media filename");
    }

    let Some(state) = app.try_state::<AppState>() else {
        return build_err(503, "Application state unavailable");
    };

    match read_media_file_with_state(state.inner(), filename) {
        Ok((bytes, mime)) => {
            let body = if request.method() == tauri::http::Method::HEAD {
                Vec::new()
            } else {
                bytes
            };
            tauri::http::Response::builder()
                .status(200)
                .header("content-type", mime)
                .header("cache-control", "public, max-age=31536000, immutable")
                .header("access-control-allow-origin", "*")
                .body(body)
                .unwrap_or_default()
        }
        Err(err) if err.code == ErrorCode::NotFound => build_err(404, "Not Found"),
        Err(_) => build_err(400, "Bad Request"),
    }
}

/// 将 Base64 / Data URL 图片保存到本地题目媒体库并返回 `qp-media://<sha256>.<ext>` 引用。
#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
#[tracing::instrument(skip(state, base64_data), err)]
pub async fn media_save_image_base64(
    state: State<'_, AppState>,
    base64_data: String,
) -> Result<SavedMediaAsset, AppError> {
    save_image_with_state(state.inner(), base64_data).await
}

pub(crate) async fn save_image_with_state(
    state: &AppState,
    base64_data: String,
) -> Result<SavedMediaAsset, AppError> {
    let media_dir = state.media_dir();
    tokio::task::spawn_blocking(move || {
        let bytes = decode_base64_image_payload(&base64_data)?;
        save_image_bytes(&media_dir, &bytes)
    })
    .await
    .map_err(|e| AppError::internal(format!("保存题目图片任务失败: {e}")))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    // 4x4 合法 PNG 测试图
    fn tiny_png() -> Vec<u8> {
        base64::engine::general_purpose::STANDARD
            .decode(
                "iVBORw0KGgoAAAANSUhEUgAAAAQAAAAECAIAAAAmkwkpAAAADklEQVR4nGOoQAIMxHEASVIWgdx3xewAAAAASUVORK5CYII=",
            )
            .unwrap()
    }

    #[test]
    fn saves_valid_png_idempotently_and_rejects_svg_or_oversized() {
        let dir = TempDir::new().unwrap();
        let png = tiny_png();
        let first = save_image_bytes(dir.path(), &png).unwrap();
        let second = save_image_bytes(dir.path(), &png).unwrap();
        assert_eq!(first.filename, second.filename);
        assert!(is_valid_media_filename(&first.filename));
        assert_eq!(first.mime_type, "image/png");
        assert!(first.uri.starts_with(QP_MEDIA_URI_PREFIX));
        assert!(dir.path().join(&first.filename).is_file());

        // 拒收 SVG / HTML 脚本
        let svg_err = save_image_bytes(dir.path(), b"<svg onload=alert(1)></svg>").unwrap_err();
        assert_eq!(svg_err.code, ErrorCode::ValidationFailed);

        // 拒收超 10MB 文件
        let mut huge = vec![0u8; MAX_QUESTION_IMAGE_BYTES + 1];
        huge[..8].copy_from_slice(&png[..8]);
        let size_err = save_image_bytes(dir.path(), &huge).unwrap_err();
        assert_eq!(size_err.code, ErrorCode::ValidationFailed);
    }

    #[test]
    fn decodes_data_url_and_raw_base64() {
        let png = tiny_png();
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
        let data_url = format!("data:image/png;base64,{b64}");
        assert_eq!(decode_base64_image_payload(&b64).unwrap(), png);
        assert_eq!(decode_base64_image_payload(&data_url).unwrap(), png);
    }
}
