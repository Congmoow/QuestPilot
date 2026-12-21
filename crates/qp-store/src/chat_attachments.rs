use std::collections::{HashMap, HashSet};

use qp_domain::{DomainError, compute_bytes_hash};
use serde_json::Value;
use sqlx::{Row, Sqlite, SqlitePool, Transaction};

const ATTACHMENT_HASH_KEY: &str = "attachmentHash";
const DATA_FORMAT_KEY: &str = "dataFormat";
const DATA_FORMAT_URL: &str = "data_url";
const DATA_FORMAT_RAW: &str = "raw";
const HYDRATE_CHUNK_SIZE: usize = 200;

const BASE64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn encode_base64(input: &[u8]) -> String {
    if input.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(BASE64_TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(BASE64_TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(BASE64_TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(BASE64_TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn decode_b64_char(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let cleaned: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if cleaned.is_empty() {
        return Some(Vec::new());
    }
    if !cleaned.len().is_multiple_of(4) {
        return None;
    }

    let mut out = Vec::with_capacity((cleaned.len() / 4) * 3);
    let total_chunks = cleaned.len() / 4;
    for (idx, chunk) in cleaned.as_chunks::<4>().0.iter().enumerate() {
        let is_last = idx + 1 == total_chunks;
        let pad_eq2 = chunk[2] == b'=';
        let pad_eq3 = chunk[3] == b'=';
        if (pad_eq2 || pad_eq3) && !is_last {
            return None;
        }
        if pad_eq2 && !pad_eq3 {
            return None;
        }

        let v0 = decode_b64_char(chunk[0])?;
        let v1 = decode_b64_char(chunk[1])?;
        let v2 = if pad_eq2 {
            0
        } else {
            decode_b64_char(chunk[2])?
        };
        let v3 = if pad_eq3 {
            0
        } else {
            decode_b64_char(chunk[3])?
        };

        out.push((v0 << 2) | (v1 >> 4));
        if !pad_eq2 {
            out.push((v1 << 4) | (v2 >> 2));
        }
        if !pad_eq3 {
            out.push((v2 << 6) | v3);
        }
    }
    Some(out)
}

fn parse_image_payload(data: &str, declared_mime: &str) -> Option<(String, Vec<u8>, &'static str)> {
    let trimmed = data.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("data:") {
        let (meta, b64) = rest.split_once(";base64,")?;
        let mime = if meta.trim().is_empty() {
            if declared_mime.trim().is_empty() {
                "image/png"
            } else {
                declared_mime.trim()
            }
        } else {
            meta.trim()
        };
        let bytes = decode_base64(b64)?;
        if bytes.is_empty() {
            return None;
        }
        return Some((mime.to_string(), bytes, DATA_FORMAT_URL));
    }

    if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("blob:")
    {
        return None;
    }
    if !declared_mime.trim().starts_with("image/") {
        return None;
    }
    let bytes = decode_base64(trimmed)?;
    if bytes.is_empty() {
        return None;
    }
    Some((declared_mime.trim().to_string(), bytes, DATA_FORMAT_RAW))
}

fn compute_attachment_hash(mime_type: &str, bytes: &[u8]) -> String {
    let mut material = Vec::with_capacity(mime_type.len() + 1 + bytes.len());
    material.extend_from_slice(mime_type.as_bytes());
    material.push(0);
    material.extend_from_slice(bytes);
    compute_bytes_hash(&material)
}

/// 将聊天消息中的 Base64 图片抽取并去重写入 `chat_attachments` 表，返回瘦身后的消息 JSON 与引用哈希集合。
pub(crate) async fn externalize_chat_messages_tx(
    tx: &mut Transaction<'_, Sqlite>,
    messages: &Value,
) -> Result<(Value, Vec<String>), DomainError> {
    let mut stripped = messages.clone();
    let mut seen_hashes = HashSet::new();
    let mut hashes = Vec::new();

    let Some(items) = stripped.as_array_mut() else {
        return Ok((stripped, hashes));
    };

    for msg in items {
        let Some(images) = msg.get_mut("images").and_then(Value::as_array_mut) else {
            continue;
        };
        for img in images {
            let Some(obj) = img.as_object_mut() else {
                continue;
            };
            // 若调用方回传了仍带外置引用的对象，保留其哈希引用避免丢失关联
            if let Some(existing_hash) = obj
                .get(ATTACHMENT_HASH_KEY)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let owned = existing_hash.to_string();
                if seen_hashes.insert(owned.clone()) {
                    hashes.push(owned);
                }
                continue;
            }

            let declared_mime = obj
                .get("mimeType")
                .and_then(Value::as_str)
                .unwrap_or("image/png")
                .to_string();
            let raw_data = obj
                .get("data")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            let Some((mime, bytes, format)) = parse_image_payload(&raw_data, &declared_mime) else {
                continue;
            };
            let hash = compute_attachment_hash(&mime, &bytes);
            let byte_size = i64::try_from(bytes.len()).unwrap_or(i64::MAX);

            sqlx::query(
                "INSERT OR IGNORE INTO chat_attachments (hash, mime_type, data, byte_size, created_at)
                 VALUES (?1, ?2, ?3, ?4, datetime('now'))",
            )
            .bind(&hash)
            .bind(&mime)
            .bind(&bytes)
            .bind(byte_size)
            .execute(&mut **tx)
            .await
            .map_err(|e| DomainError::Database(format!("写入聊天图片附件失败: {e}")))?;

            obj.insert("mimeType".to_string(), Value::String(mime));
            obj.insert("data".to_string(), Value::String(String::new()));
            obj.insert(ATTACHMENT_HASH_KEY.to_string(), Value::String(hash.clone()));
            obj.insert(
                DATA_FORMAT_KEY.to_string(),
                Value::String(format.to_string()),
            );

            if seen_hashes.insert(hash.clone()) {
                hashes.push(hash);
            }
        }
    }

    Ok((stripped, hashes))
}

/// 在同一事务内刷新指定会话的附件引用关系，并清理不再被任何会话引用的孤儿附件。
pub(crate) async fn replace_thread_attachment_links_tx(
    tx: &mut Transaction<'_, Sqlite>,
    thread_id: i64,
    hashes: &[String],
) -> Result<(), DomainError> {
    sqlx::query("DELETE FROM chat_thread_attachments WHERE thread_id = ?1")
        .bind(thread_id)
        .execute(&mut **tx)
        .await
        .map_err(|e| DomainError::Database(format!("重置聊天附件关联失败: {e}")))?;

    for hash in hashes {
        sqlx::query(
            "INSERT OR IGNORE INTO chat_thread_attachments (thread_id, attachment_hash)
             VALUES (?1, ?2)",
        )
        .bind(thread_id)
        .bind(hash)
        .execute(&mut **tx)
        .await
        .map_err(|e| DomainError::Database(format!("关联聊天附件失败: {e}")))?;
    }

    cleanup_orphan_chat_attachments_tx(tx).await
}

/// 清理不再被任何会话引用的孤儿图片附件。
pub(crate) async fn cleanup_orphan_chat_attachments_tx(
    tx: &mut Transaction<'_, Sqlite>,
) -> Result<(), DomainError> {
    sqlx::query(
        "DELETE FROM chat_attachments
         WHERE NOT EXISTS (
           SELECT 1 FROM chat_thread_attachments cta
           WHERE cta.attachment_hash = chat_attachments.hash
         )",
    )
    .execute(&mut **tx)
    .await
    .map_err(|e| DomainError::Database(format!("清理孤儿聊天附件失败: {e}")))?;
    Ok(())
}

/// 读取会话消息时按需回填外置图片附件，对外保持原有 `AiMessage.images[].data` 契约不变。
pub(crate) async fn hydrate_chat_messages(
    pool: &SqlitePool,
    mut messages: Value,
) -> Result<Value, DomainError> {
    let mut hash_set = HashSet::new();
    if let Some(items) = messages.as_array() {
        for msg in items {
            if let Some(images) = msg.get("images").and_then(Value::as_array) {
                for img in images {
                    if let Some(hash) = img
                        .get(ATTACHMENT_HASH_KEY)
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        hash_set.insert(hash.to_string());
                    }
                }
            }
        }
    }

    if hash_set.is_empty() {
        return Ok(messages);
    }

    let hashes: Vec<String> = hash_set.into_iter().collect();
    let mut blobs: HashMap<String, (String, Vec<u8>)> = HashMap::with_capacity(hashes.len());
    for chunk in hashes.chunks(HYDRATE_CHUNK_SIZE) {
        let placeholders = vec!["?"; chunk.len()].join(", ");
        let sql = format!(
            "SELECT hash, mime_type, data FROM chat_attachments WHERE hash IN ({placeholders})"
        );
        let mut query = sqlx::query(&sql);
        for hash in chunk {
            query = query.bind(hash);
        }
        let rows = query
            .fetch_all(pool)
            .await
            .map_err(|e| DomainError::Database(format!("读取聊天图片附件失败: {e}")))?;
        for row in rows {
            blobs.insert(row.get("hash"), (row.get("mime_type"), row.get("data")));
        }
    }

    if let Some(items) = messages.as_array_mut() {
        for msg in items {
            let Some(images) = msg.get_mut("images").and_then(Value::as_array_mut) else {
                continue;
            };
            for img in images {
                let Some(obj) = img.as_object_mut() else {
                    continue;
                };
                let Some(hash) = obj
                    .get(ATTACHMENT_HASH_KEY)
                    .and_then(Value::as_str)
                    .map(str::to_string)
                else {
                    continue;
                };
                let format = obj
                    .get(DATA_FORMAT_KEY)
                    .and_then(Value::as_str)
                    .unwrap_or(DATA_FORMAT_URL)
                    .to_string();
                if let Some((mime, bytes)) = blobs.get(&hash) {
                    let b64 = encode_base64(bytes);
                    let restored = if format == DATA_FORMAT_RAW {
                        b64
                    } else {
                        format!("data:{mime};base64,{b64}")
                    };
                    obj.insert("mimeType".to_string(), Value::String(mime.clone()));
                    obj.insert("data".to_string(), Value::String(restored));
                    obj.remove(ATTACHMENT_HASH_KEY);
                    obj.remove(DATA_FORMAT_KEY);
                }
            }
        }
    }

    Ok(messages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_codec_roundtrips_and_rejects_invalid_inputs() {
        for sample in [
            &[][..],
            &[0][..],
            &[1, 2][..],
            &[1, 2, 3][..],
            &[0, 127, 128, 255][..],
            b"QuestPilot image blob payload!".as_slice(),
        ] {
            let encoded = encode_base64(sample);
            assert_eq!(decode_base64(&encoded).as_deref(), Some(sample));
        }
        assert_eq!(
            decode_base64("SGVs\nbG8=\r\n").as_deref(),
            Some(b"Hello".as_slice())
        );
        assert!(decode_base64("abc").is_none());
        assert!(decode_base64("ab=c").is_none());
        assert!(decode_base64("ab==abcd").is_none());
        assert!(decode_base64("ab$d").is_none());
    }

    #[test]
    fn parses_data_url_and_raw_image_but_ignores_remote_urls() {
        let (mime, bytes, fmt) =
            parse_image_payload("data:image/png;base64,AQID", "image/jpeg").unwrap();
        assert_eq!(mime, "image/png");
        assert_eq!(bytes, vec![1, 2, 3]);
        assert_eq!(fmt, DATA_FORMAT_URL);

        let (mime, bytes, fmt) = parse_image_payload("AQID", "image/jpeg").unwrap();
        assert_eq!(mime, "image/jpeg");
        assert_eq!(bytes, vec![1, 2, 3]);
        assert_eq!(fmt, DATA_FORMAT_RAW);

        assert!(parse_image_payload("https://example.com/a.png", "image/png").is_none());
        assert!(parse_image_payload("blob:https://app/123", "image/png").is_none());
    }
}
