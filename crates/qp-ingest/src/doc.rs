//! Legacy Word `.doc`（Word 97-2003 OLE2/CFB 二进制格式）与伪装 `.doc`（RTF/HTML/OOXML）解析器。
//!
//! 真实教辅/题库网站导出的 `.doc` 文件常见四种底层格式：
//! 1. 标准 MS-DOC OLE2/CFB 二进制（通过 FIB + `0Table`/`1Table` + `Clx` Piece Table 精确提取 UTF-16LE / CP1252 正文）；
//! 2. 实际为 ZIP/OOXML（`.docx` 改扩展名为 `.doc`）；
//! 3. 实际为 RTF 富文本（`{\rtf...`，含中文 GBK `\'xx` 与 `\uN` Unicode 转义）；
//! 4. 实际为 HTML / Word XML 文档（常见于教学系统导出）。

use std::io::{Cursor, Read};

use cfb::CompoundFile;
use encoding_rs::{GBK, WINDOWS_1252};

use crate::docx::{extract_docx_bytes, parse_docx_bytes, parse_paragraphs_to_questions};
use crate::{DocumentExtractResult, IngestParseResult};

const FIB_MAGIC_WORD: u16 = 0xA5EC;
const FIB_FLAG_ENCRYPTED: u16 = 0x0100;
const FIB_FLAG_WHICH_TBL_STM: u16 = 0x0200;
const MAX_DOC_CHARS: usize = 250_000;

/// 从 `.doc` 字节流提取结构化纯文本 / Markdown，供 AI 问答与 AI 智能解析使用。
pub fn extract_doc_bytes(bytes: &[u8]) -> Result<DocumentExtractResult, String> {
    // 1. 实际为 ZIP/OOXML (.docx 误命名为 .doc)
    if bytes.len() >= 4 && &bytes[..4] == b"PK\x03\x04" {
        let mut res = extract_docx_bytes(bytes)?;
        res.format = "doc".into();
        return Ok(res);
    }

    // 2. 实际为 RTF 富文本
    let trimmed_head = skip_utf8_bom_and_ws(bytes);
    if trimmed_head.starts_with(b"{\\rtf") {
        let text = extract_rtf_text(trimmed_head);
        return build_doc_extract_result(text, "RTF 格式 Word 文档");
    }

    // 3. 实际为 HTML / Word XML 伪装的 .doc
    if looks_like_html_or_xml(trimmed_head) {
        let text = extract_html_like_text(bytes);
        return build_doc_extract_result(text, "HTML/XML 格式 Word 文档");
    }

    // 4. 标准 OLE2/CFB MS-DOC 二进制
    if bytes.len() >= 8 && bytes[..8] == [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1] {
        let text = extract_ole2_doc_text(bytes)?;
        return build_doc_extract_result(text, "Word 97-2003 文档");
    }

    Err("无法识别的 .doc 文件格式：文件可能已损坏，或请用 Word/WPS 另存为 .docx 后重试".into())
}

/// 将 `.doc` 字节流直接切分为可审核导入的结构化题目草稿。
pub fn parse_doc_bytes(bytes: &[u8]) -> Result<IngestParseResult, String> {
    if bytes.len() >= 4 && &bytes[..4] == b"PK\x03\x04" {
        let mut res = parse_docx_bytes(bytes)?;
        res.source_format = "doc".into();
        return Ok(res);
    }
    let extracted = extract_doc_bytes(bytes)?;
    let paragraphs: Vec<String> = extracted
        .text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    let mut result = parse_paragraphs_to_questions(&paragraphs);
    result.source_format = "doc".into();
    Ok(result)
}

fn build_doc_extract_result(
    raw_text: String,
    kind_label: &str,
) -> Result<DocumentExtractResult, String> {
    let cleaned = normalize_doc_paragraphs(&raw_text);
    if cleaned.trim().is_empty() {
        return Err(
            "未能从该 .doc 文档中提取到有效正文文字，建议在 Word/WPS 中另存为 .docx 后再导入"
                .into(),
        );
    }

    let mut warnings = Vec::new();
    let char_count = cleaned.chars().count();
    let final_text = if char_count > MAX_DOC_CHARS {
        warnings.push(format!(
            "文档正文较长（共 {char_count} 字），已截断保留前 {MAX_DOC_CHARS} 字"
        ));
        cleaned.chars().take(MAX_DOC_CHARS).collect()
    } else {
        cleaned
    };

    let para_count = final_text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .count();

    Ok(DocumentExtractResult {
        format: "doc".into(),
        text: final_text,
        summary: format!("{kind_label} · {para_count} 段"),
        page_count: None,
        sheet_count: None,
        images: Vec::new(),
        warnings,
    })
}

fn skip_utf8_bom_and_ws(bytes: &[u8]) -> &[u8] {
    let mut s = bytes;
    if s.starts_with(&[0xEF, 0xBB, 0xBF]) {
        s = &s[3..];
    }
    while let Some(&b) = s.first() {
        if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
            s = &s[1..];
        } else {
            break;
        }
    }
    s
}

fn looks_like_html_or_xml(head: &[u8]) -> bool {
    let sample: String = head
        .iter()
        .take(64)
        .map(|&b| (b as char).to_ascii_lowercase())
        .collect();
    sample.starts_with("<!doctype html")
        || sample.starts_with("<html")
        || sample.starts_with("<?xml")
        || sample.starts_with("<w:worddocument")
        || sample.starts_with("<meta")
        || sample.starts_with("<head")
        || sample.starts_with("<body")
}

/// 解析 MS-DOC OLE2 二进制：`WordDocument` 流 FIB + `0Table`/`1Table` 的 `Clx` Piece Table。
fn extract_ole2_doc_text(bytes: &[u8]) -> Result<String, String> {
    let mut comp = CompoundFile::open(Cursor::new(bytes))
        .map_err(|e| format!("打开 .doc 复合文档结构失败: {e}"))?;

    let mut word_doc = Vec::new();
    comp.open_stream("/WordDocument")
        .or_else(|_| comp.open_stream("WordDocument"))
        .map_err(|_| "该文件缺少 WordDocument 主流，不是有效的 Word .doc 文档".to_string())?
        .read_to_end(&mut word_doc)
        .map_err(|e| format!("读取 WordDocument 流失败: {e}"))?;

    if word_doc.len() < 0x01AA {
        return Err("WordDocument 文件头过短，文档可能已损坏".into());
    }

    let w_ident = u16_le(&word_doc, 0x0000);
    if w_ident != FIB_MAGIC_WORD {
        return Err(format!(
            "WordDocument 魔数不匹配 (0x{w_ident:04X})，不是标准 Word 97-2003 文档"
        ));
    }

    let flags = u16_le(&word_doc, 0x000A);
    if (flags & FIB_FLAG_ENCRYPTED) != 0 {
        return Err("该 .doc 文档已设置密码加密，请先解除密码保护或另存为 .docx 后再上传".into());
    }

    let table_name = if (flags & FIB_FLAG_WHICH_TBL_STM) != 0 {
        "1Table"
    } else {
        "0Table"
    };

    let ccp_text = u32_le(&word_doc, 0x004C) as usize;
    let fc_clx = u32_le(&word_doc, 0x01A2) as usize;
    let lcb_clx = u32_le(&word_doc, 0x01A6) as usize;

    let mut table_stream = Vec::new();
    let table_ok = comp
        .open_stream(format!("/{table_name}"))
        .or_else(|_| comp.open_stream(table_name))
        .and_then(|mut s| s.read_to_end(&mut table_stream))
        .is_ok();

    if table_ok && lcb_clx > 0 && fc_clx.saturating_add(lcb_clx) <= table_stream.len() {
        let clx = &table_stream[fc_clx..fc_clx + lcb_clx];
        if let Some(piece_text) = parse_clx_pieces(clx, &word_doc, ccp_text)
            && !piece_text.trim().is_empty()
        {
            return Ok(piece_text);
        }
    }

    // 兜底：当某些非标准生成器缺少或损坏 Clx 时，回退扫描 WordDocument 正文区
    let fallback = fallback_scan_word_stream(&word_doc);
    if !fallback.trim().is_empty() {
        return Ok(fallback);
    }

    Err("未能从该 .doc 二进制流中解析出正文，请另存为 .docx 后重试".into())
}

fn parse_clx_pieces(clx: &[u8], word_doc: &[u8], ccp_text: usize) -> Option<String> {
    let mut pos = 0usize;
    while pos < clx.len() {
        match clx[pos] {
            0x01 => {
                // Prc: 1 byte type + 2 bytes cbGrpprl + cbGrpprl bytes
                if pos + 3 > clx.len() {
                    return None;
                }
                let cb = u16_le(clx, pos + 1) as usize;
                pos = pos.checked_add(3)?.checked_add(cb)?;
            }
            0x02 => {
                // Pcdt: 1 byte type + 4 bytes lcb + PlcPcd
                if pos + 5 > clx.len() {
                    return None;
                }
                let lcb = u32_le(clx, pos + 1) as usize;
                let plc_start = pos + 5;
                let plc_end = plc_start.checked_add(lcb)?;
                if plc_end > clx.len() || lcb < 12 || !(lcb - 4).is_multiple_of(12) {
                    return None;
                }
                let plc = &clx[plc_start..plc_end];
                let piece_count = (lcb - 4) / 12;
                let pcd_base = (piece_count + 1) * 4;

                let mut raw = String::new();
                for i in 0..piece_count {
                    let cp_start = u32_le(plc, i * 4) as usize;
                    let cp_end = u32_le(plc, (i + 1) * 4) as usize;
                    if cp_end <= cp_start {
                        continue;
                    }
                    // ccp_text > 0 时仅截取主文档正文范围（跳过脚注/页眉/批注控制区噪声）
                    if ccp_text > 0 && cp_start >= ccp_text {
                        break;
                    }
                    let effective_end = if ccp_text > 0 {
                        cp_end.min(ccp_text)
                    } else {
                        cp_end
                    };
                    let char_len = effective_end.saturating_sub(cp_start);
                    if char_len == 0 {
                        continue;
                    }

                    let pcd_offset = pcd_base + i * 8;
                    let fc_compressed = u32_le(plc, pcd_offset + 2);
                    let is_compressed = (fc_compressed & 0x4000_0000) != 0;
                    let raw_fc = (fc_compressed & 0x3FFF_FFFF) as usize;

                    if is_compressed {
                        let byte_start = raw_fc / 2;
                        let byte_end = byte_start.saturating_add(char_len).min(word_doc.len());
                        if byte_start < byte_end {
                            let (decoded, _, _) =
                                WINDOWS_1252.decode(&word_doc[byte_start..byte_end]);
                            raw.push_str(&decoded);
                        }
                    } else {
                        let byte_start = raw_fc;
                        let byte_end = byte_start
                            .saturating_add(char_len.saturating_mul(2))
                            .min(word_doc.len());
                        if byte_start + 1 < byte_end {
                            let slice = &word_doc[byte_start..byte_end];
                            let u16_units: Vec<u16> = slice
                                .as_chunks::<2>()
                                .0
                                .iter()
                                .map(|pair| u16::from_le_bytes(*pair))
                                .collect();
                            raw.push_str(&String::from_utf16_lossy(&u16_units));
                        }
                    }

                    if raw.chars().count() > MAX_DOC_CHARS + 4096 {
                        break;
                    }
                }
                return Some(clean_msdoc_control_chars(&raw));
            }
            _ => return None,
        }
    }
    None
}

/// 清理 MS-DOC 正文中的域代码（`0x13..0x14..0x15`）、表格分隔符（`0x07`）与特殊控制符。
fn clean_msdoc_control_chars(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut field_depth: usize = 0;
    let mut in_field_code = false;
    let mut pending_cell = false;

    for ch in raw.chars() {
        match ch {
            '\u{0013}' => {
                field_depth += 1;
                in_field_code = true;
            }
            '\u{0014}' => {
                in_field_code = false;
            }
            '\u{0015}' => {
                field_depth = field_depth.saturating_sub(1);
                if field_depth == 0 {
                    in_field_code = false;
                }
            }
            _ if in_field_code => {}
            '\u{0007}' => {
                if pending_cell {
                    out.push('\n');
                    pending_cell = false;
                } else {
                    out.push('\t');
                    pending_cell = true;
                }
            }
            '\r' | '\u{000B}' => {
                pending_cell = false;
                out.push('\n');
            }
            '\u{000C}' => {
                pending_cell = false;
                out.push_str("\n\n");
            }
            '\u{0001}' | '\u{0008}' | '\u{0002}' | '\u{0005}' | '\u{001E}' | '\u{001F}' => {}
            '\t' => {
                pending_cell = false;
                out.push('\t');
            }
            c if c.is_control() && c != '\n' => {}
            c => {
                pending_cell = false;
                out.push(c);
            }
        }
    }
    out
}

fn fallback_scan_word_stream(word_doc: &[u8]) -> String {
    let start = 0x0200.min(word_doc.len());
    let body = &word_doc[start..];
    let mut best_chunks = Vec::new();
    let mut current = String::new();

    for pair in body.as_chunks::<2>().0 {
        let code = u16::from_le_bytes(*pair);
        let ch = char::from_u32(code as u32);
        let printable = matches!(
            ch,
            Some(
                '\r'
                | '\n'
                | '\t'
                | ' '..='~'
                | '\u{3000}'..='\u{303F}'
                | '\u{4E00}'..='\u{9FFF}'
                | '\u{FF00}'..='\u{FFEF}',
            )
        );
        if let Some(c) = ch
            && printable
        {
            current.push(if c == '\r' { '\n' } else { c });
        } else {
            if current.chars().filter(|c| !c.is_whitespace()).count() >= 6 {
                best_chunks.push(std::mem::take(&mut current));
            } else {
                current.clear();
            }
        }
    }
    if current.chars().filter(|c| !c.is_whitespace()).count() >= 6 {
        best_chunks.push(current);
    }
    best_chunks.join("\n")
}

/// 解析 RTF 富文本（支持中文 GBK `\'xx`、`\uN` Unicode 转义与跳过元数据分组）。
fn extract_rtf_text(bytes: &[u8]) -> String {
    #[derive(Clone, Copy)]
    struct RtfState {
        uc: usize,
        skip: bool,
    }

    let mut stack: Vec<RtfState> = vec![RtfState { uc: 1, skip: false }];
    let mut out = String::new();
    let mut hex_buf: Vec<u8> = Vec::new();
    let mut i = 0usize;

    let flush_hex = |hex: &mut Vec<u8>, target: &mut String| {
        if hex.is_empty() {
            return;
        }
        let (decoded, _, _) = GBK.decode(hex);
        target.push_str(&decoded);
        hex.clear();
    };

    while i < bytes.len() {
        let state = *stack.last().unwrap_or(&RtfState { uc: 1, skip: false });
        match bytes[i] {
            b'{' => {
                flush_hex(&mut hex_buf, &mut out);
                stack.push(state);
                i += 1;
            }
            b'}' => {
                flush_hex(&mut hex_buf, &mut out);
                if stack.len() > 1 {
                    stack.pop();
                }
                i += 1;
            }
            b'\\' => {
                i += 1;
                if i >= bytes.len() {
                    break;
                }
                let next = bytes[i];
                if next == b'\'' {
                    // Hex escape \'xx (may be multi-byte GBK)
                    if i + 2 < bytes.len()
                        && let Ok(val) = u8::from_str_radix(
                            std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""),
                            16,
                        )
                    {
                        if !state.skip {
                            hex_buf.push(val);
                        }
                        i += 3;
                        continue;
                    }
                    i += 1;
                    continue;
                }

                flush_hex(&mut hex_buf, &mut out);

                if matches!(next, b'\\' | b'{' | b'}') {
                    if !state.skip {
                        out.push(next as char);
                    }
                    i += 1;
                    continue;
                }
                if next == b'*' {
                    if let Some(top) = stack.last_mut() {
                        top.skip = true;
                    }
                    i += 1;
                    continue;
                }
                if next == b'~' {
                    if !state.skip {
                        out.push(' ');
                    }
                    i += 1;
                    continue;
                }
                if matches!(next, b'\r' | b'\n') {
                    if !state.skip {
                        out.push('\n');
                    }
                    i += 1;
                    continue;
                }

                // Read control word
                let word_start = i;
                while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let word = std::str::from_utf8(&bytes[word_start..i]).unwrap_or("");
                let num_start = i;
                if i < bytes.len() && bytes[i] == b'-' {
                    i += 1;
                }
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                let num_opt = if i > num_start {
                    std::str::from_utf8(&bytes[num_start..i])
                        .ok()
                        .and_then(|s| s.parse::<i32>().ok())
                } else {
                    None
                };
                if i < bytes.len() && bytes[i] == b' ' {
                    i += 1;
                }

                match word {
                    "fonttbl" | "colortbl" | "stylesheet" | "info" | "pict" | "object"
                    | "header" | "footer" | "headerl" | "headerr" | "footerl" | "footerr"
                    | "listtable" | "listoverridetable" | "rsidtbl" | "generator" => {
                        if let Some(top) = stack.last_mut() {
                            top.skip = true;
                        }
                    }
                    "uc" => {
                        if let Some(n) = num_opt
                            && let Some(top) = stack.last_mut()
                        {
                            top.uc = n.max(0) as usize;
                        }
                    }
                    "u" => {
                        if let Some(n) = num_opt {
                            if !state.skip {
                                let code = if n < 0 { (n + 65536) as u32 } else { n as u32 };
                                if let Some(ch) = char::from_u32(code) {
                                    out.push(ch);
                                }
                            }
                            // 跳过紧随 \uN 的 fallback 字节（uc 个字符或 \'xx 转义）
                            let mut skipped = 0usize;
                            while skipped < state.uc && i < bytes.len() {
                                if bytes[i] == b'\\' && i + 3 < bytes.len() && bytes[i + 1] == b'\''
                                {
                                    i += 4;
                                } else if matches!(bytes[i], b'{' | b'}' | b'\\') {
                                    break;
                                } else {
                                    i += 1;
                                }
                                skipped += 1;
                            }
                        }
                    }
                    "par" | "line" | "row" if !state.skip => {
                        out.push('\n');
                    }
                    "tab" | "cell" if !state.skip => {
                        out.push('\t');
                    }
                    _ => {}
                }
            }
            b'\r' | b'\n' => {
                i += 1;
            }
            b => {
                flush_hex(&mut hex_buf, &mut out);
                if !state.skip {
                    out.push(b as char);
                }
                i += 1;
            }
        }
    }
    flush_hex(&mut hex_buf, &mut out);
    out
}

fn extract_html_like_text(bytes: &[u8]) -> String {
    let decoded = match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => GBK.decode(bytes).0.into_owned(),
    };
    let mut out = String::with_capacity(decoded.len() / 2);
    let mut in_tag = false;
    let mut tag_buf = String::new();
    let mut skip_block = false;

    for ch in decoded.chars() {
        if in_tag {
            if ch == '>' {
                in_tag = false;
                let tag = tag_buf
                    .trim()
                    .trim_start_matches('/')
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let is_closing = tag_buf.trim().starts_with('/');
                if matches!(tag.as_str(), "script" | "style" | "head") {
                    skip_block = !is_closing;
                } else if matches!(
                    tag.as_str(),
                    "p" | "div" | "br" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
                ) {
                    out.push('\n');
                } else if matches!(tag.as_str(), "td" | "th") && is_closing {
                    out.push('\t');
                }
                tag_buf.clear();
            } else {
                tag_buf.push(ch);
            }
        } else if ch == '<' {
            in_tag = true;
            tag_buf.clear();
        } else if !skip_block {
            out.push(ch);
        }
    }

    out.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

fn normalize_doc_paragraphs(raw: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut prev_blank = false;

    for line in raw.replace("\r\n", "\n").lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if !prev_blank && !lines.is_empty() {
                lines.push(String::new());
                prev_blank = true;
            }
        } else {
            lines.push(trimmed.to_string());
            prev_blank = false;
        }
    }
    lines.join("\n").trim().to_string()
}

fn u16_le(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([data[offset], data[offset + 1]])
}

fn u32_le(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ])
}
