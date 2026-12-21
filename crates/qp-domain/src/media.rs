//! 题目本地图片媒体标记（`qp-media://<sha256>.<ext>`）的纯领域校验与清洗工具（无 IO 依赖）。

use std::collections::HashSet;

pub const QP_MEDIA_URI_PREFIX: &str = "qp-media://";

/// 严格校验内容寻址媒体文件名：`64 位小写十六进制 SHA-256 + 允许的图片扩展名`。
/// 彻底杜绝 `..`、斜杠、空字节、SVG/HTML 等非法或潜在路径穿越文件名。
pub fn is_valid_media_filename(name: &str) -> bool {
    let Some((stem, ext)) = name.split_once('.') else {
        return false;
    };
    if stem.len() != 64 || !stem.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return false;
    }
    matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp")
}

/// 根据已校验的媒体文件名返回对应的安全图片 MIME 类型。
pub fn media_mime_from_filename(name: &str) -> Option<&'static str> {
    if !is_valid_media_filename(name) {
        return None;
    }
    let (_, ext) = name.split_once('.')?;
    match ext {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        "bmp" => Some("image/bmp"),
        _ => None,
    }
}

/// 解析从 `![` 开始的单个合法 Markdown 媒体标记 `![alt](qp-media://<valid-filename>)`，
/// 成功时返回 `(alt, filename, end_byte_idx)`。
pub fn parse_media_token_at(input: &str, start_byte: usize) -> Option<(&str, &str, usize)> {
    let rest = input.get(start_byte..)?;
    if !rest.starts_with("![") {
        return None;
    }
    let close_bracket = rest[2..].find(']')?;
    let alt = &rest[2..2 + close_bracket];
    let after_bracket = &rest[2 + close_bracket + 1..];
    if !after_bracket.starts_with('(') {
        return None;
    }
    let close_paren = after_bracket[1..].find(')')?;
    let uri = after_bracket[1..1 + close_paren].trim();
    let filename = uri.strip_prefix(QP_MEDIA_URI_PREFIX)?;
    if !is_valid_media_filename(filename) {
        return None;
    }
    let consumed = 2 + close_bracket + 1 + 1 + close_paren + 1;
    Some((alt, filename, start_byte + consumed))
}

/// 按首次出现顺序提取文本中全部合法的 `qp-media://<filename>` 文件名（已去重）。
pub fn extract_media_filenames(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut i = 0;
    while i < input.len() {
        if input.as_bytes()[i] == b'!'
            && let Some((_, filename, end_idx)) = parse_media_token_at(input, i)
        {
            if seen.insert(filename.to_string()) {
                out.push(filename.to_string());
            }
            i = end_idx;
            continue;
        }
        let ch_len = input[i..].chars().next().map_or(1, char::len_utf8);
        i += ch_len;
    }
    out
}

/// 将文本中的 `![alt](qp-media://<sha256>.<ext>)` 替换为 `[alt]`（空 alt 则为 `[配图]`），
/// 用于语义向量索引、全文检索与 AI 精简大纲，避免 64 位哈希串污染召回或浪费 Token。
pub fn strip_media_tokens(input: &str) -> String {
    if !input.contains(QP_MEDIA_URI_PREFIX) {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        if input.as_bytes()[i] == b'!'
            && let Some((alt, _, end_idx)) = parse_media_token_at(input, i)
        {
            let clean_alt = alt.trim();
            out.push('[');
            if clean_alt.is_empty() {
                out.push_str("配图");
            } else {
                out.push_str(clean_alt);
            }
            out.push(']');
            i = end_idx;
            continue;
        }
        if let Some(ch) = input[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn validates_strict_sha256_media_filenames_and_rejects_traversal() {
        assert!(is_valid_media_filename(&format!("{SAMPLE_HASH}.png")));
        assert!(is_valid_media_filename(&format!("{SAMPLE_HASH}.webp")));
        assert!(!is_valid_media_filename(&format!("../{SAMPLE_HASH}.png")));
        assert!(!is_valid_media_filename(&format!("{SAMPLE_HASH}.svg")));
        assert!(!is_valid_media_filename(&format!("{SAMPLE_HASH}.html")));
        assert!(!is_valid_media_filename(&format!(
            "{}.png",
            SAMPLE_HASH.to_uppercase()
        )));
        assert!(!is_valid_media_filename("short.png"));
    }

    #[test]
    fn extracts_unique_media_filenames_and_strips_hashes_cleanly() {
        let f1 = format!("{SAMPLE_HASH}.png");
        let f2 = format!(
            "{}.jpg",
            "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210"
        );
        let text = format!(
            "如图所示：![卷积核示意图](qp-media://{f1}) 与 ![](qp-media://{f2}) 再次出现 ![图1](qp-media://{f1})"
        );
        assert_eq!(extract_media_filenames(&text), vec![f1, f2]);
        assert_eq!(
            strip_media_tokens(&text),
            "如图所示：[卷积核示意图] 与 [配图] 再次出现 [图1]"
        );
    }
}
