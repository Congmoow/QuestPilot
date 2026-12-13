//! Word `.docx` 文档解析器：
//! - 完整按文档顺序提取正文段落、标题层级、OMML `<m:oMath>` 数学公式（转 `$LaTeX$`）与表格（转 Markdown 表格）；
//! - 支持从正文段落与 Word 题库表格中切分结构化题目草稿；
//! - 当 `.docx` 仅包含粘贴截图而无正文文字时，自动提取 `word/media/*` 图片供多模态 AI / OCR 识别。

use base64::Engine;
use qp_domain::CreateQuestionInput;
use quick_xml::Reader;
use quick_xml::events::Event;
use serde_json::json;

use crate::omml::omml_xml_to_latex;
use crate::xlsx::map_rows_to_questions;
use crate::zip_io::ZipArchive;
use crate::{DocumentExtractResult, ExtractedDocumentImage, IngestParseResult};

const MAX_DOCX_CHARS: usize = 250_000;
const MAX_DOCX_FALLBACK_IMAGES: usize = 12;
const MAX_DOCX_IMAGES_TOTAL_BASE64_BYTES: usize = 18 * 1024 * 1024;

#[derive(Debug, Clone)]
enum DocxBlock {
    Paragraph {
        text: String,
        heading_level: Option<u8>,
    },
    Table(Vec<Vec<String>>),
}

/// 从 `.docx` 字节流提取结构化 Markdown（含标题、表格与 `$LaTeX$` 公式），供 AI 问答与 AI 智能解析使用。
pub fn extract_docx_bytes(bytes: &[u8]) -> Result<DocumentExtractResult, String> {
    let archive = ZipArchive::parse(bytes)?;
    let xml = archive
        .read_entry_utf8("word/document.xml")
        .map_err(|e| format!("读取 Word 正文 word/document.xml 失败: {e}"))?;

    let blocks = extract_docx_blocks(&xml);
    let mut sections: Vec<String> = Vec::new();
    let mut para_count = 0usize;
    let mut table_count = 0usize;

    for block in &blocks {
        match block {
            DocxBlock::Paragraph {
                text,
                heading_level,
            } => {
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    continue;
                }
                para_count += 1;
                if let Some(level) = heading_level {
                    let hashes = "#".repeat((*level).clamp(1, 6) as usize);
                    sections.push(format!("{hashes} {trimmed}"));
                } else {
                    sections.push(trimmed.to_string());
                }
            }
            DocxBlock::Table(rows) => {
                if let Some(md_table) = render_markdown_table(rows) {
                    table_count += 1;
                    sections.push(md_table);
                }
            }
        }
    }

    // 附带脚注（若存在），防止试卷解析/注释放于脚注中丢失
    if archive.has_entry("word/footnotes.xml")
        && let Ok(fn_xml) = archive.read_entry_utf8("word/footnotes.xml")
    {
        let footnote_paras: Vec<String> = extract_docx_paragraphs(&fn_xml)
            .into_iter()
            .filter(|p| !p.trim().is_empty())
            .collect();
        if !footnote_paras.is_empty() {
            sections.push(format!("### 脚注\n\n{}", footnote_paras.join("\n")));
        }
    }

    let mut warnings = Vec::new();
    let combined = sections.join("\n\n").trim().to_string();
    let char_count = combined.chars().count();
    let text = if char_count > MAX_DOCX_CHARS {
        warnings.push(format!(
            "Word 正文较长（共 {char_count} 字），已截断保留前 {MAX_DOCX_CHARS} 字"
        ));
        combined.chars().take(MAX_DOCX_CHARS).collect()
    } else {
        combined
    };

    let non_ws_chars = text.chars().filter(|c| !c.is_whitespace()).count();
    let mut images = Vec::new();
    if non_ws_chars < 20 {
        images = extract_docx_media_images(&archive, &mut warnings);
        if !images.is_empty() {
            warnings.push(format!(
                "检测到该 Word 文档几乎不含可选中文字，已自动提取 {} 张内嵌图片供多模态 AI / OCR 识别",
                images.len()
            ));
        } else if text.is_empty() {
            return Err("该 Word 文档内容为空，未提取到任何文字或内嵌图片".into());
        }
    }

    let summary = if !images.is_empty() && non_ws_chars < 20 {
        format!("纯图 Word（提取 {} 张图）", images.len())
    } else if table_count > 0 && para_count > 0 {
        format!("{para_count} 段 · {table_count} 个表格")
    } else if table_count > 0 {
        format!("{table_count} 个表格")
    } else {
        format!("{para_count} 段")
    };

    Ok(DocumentExtractResult {
        format: "docx".into(),
        text,
        summary,
        page_count: None,
        sheet_count: None,
        images,
        warnings,
    })
}

/// 解析 `.docx` 字节流为可审核导入的题目草稿列表（同时支持段落题库与 Word 表格题库）。
pub fn parse_docx_bytes(bytes: &[u8]) -> Result<IngestParseResult, String> {
    let archive = ZipArchive::parse(bytes)?;
    let xml = archive.read_entry_utf8("word/document.xml")?;
    let blocks = extract_docx_blocks(&xml);

    let mut paragraphs: Vec<String> = Vec::new();
    let mut tables: Vec<Vec<Vec<String>>> = Vec::new();

    for block in blocks {
        match block {
            DocxBlock::Paragraph { text, .. } => {
                if !text.trim().is_empty() {
                    paragraphs.push(text);
                }
            }
            DocxBlock::Table(rows) => {
                if !rows.is_empty() {
                    tables.push(rows);
                }
            }
        }
    }

    let mut combined = parse_paragraphs_to_questions(&paragraphs);

    for (idx, table_rows) in tables.into_iter().enumerate() {
        let table_result = map_rows_to_questions(&table_rows, "docx");
        if !table_result.questions.is_empty() {
            combined.questions.extend(table_result.questions);
            for err in table_result.errors {
                combined.errors.push(format!("表格 {} - {err}", idx + 1));
            }
        } else {
            // 非标准列头表格（如单列或问答两列排版），展平为行文本补解析
            let flattened: Vec<String> = table_rows
                .into_iter()
                .flat_map(|row| row.into_iter())
                .map(|cell| cell.trim().to_string())
                .filter(|cell| !cell.is_empty())
                .collect();
            let flat_result = parse_paragraphs_to_questions(&flattened);
            combined.questions.extend(flat_result.questions);
            if !flat_result.errors.is_empty() && combined.questions.is_empty() {
                combined.errors.extend(flat_result.errors);
            }
        }
    }

    combined.source_format = "docx".into();
    Ok(combined)
}

fn local_name(raw: &str) -> &str {
    raw.rsplit(':').next().unwrap_or(raw)
}

fn resolve_xml_entity(raw: &str) -> String {
    match raw {
        "lt" => "<".into(),
        "gt" => ">".into(),
        "amp" => "&".into(),
        "quot" => "\"".into(),
        "apos" => "'".into(),
        s if s.starts_with("#x") || s.starts_with("#X") => u32::from_str_radix(&s[2..], 16)
            .ok()
            .and_then(char::from_u32)
            .map(|c| c.to_string())
            .unwrap_or_default(),
        s if s.starts_with('#') => s[1..]
            .parse::<u32>()
            .ok()
            .and_then(char::from_u32)
            .map(|c| c.to_string())
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn parse_heading_level(style_val: &str) -> Option<u8> {
    let trimmed = style_val.trim();
    let lower = trimmed.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("heading") {
        let digits: String = rest.chars().filter(char::is_ascii_digit).collect();
        return digits.parse::<u8>().ok().filter(|n| (1..=6).contains(n));
    }
    if let Some(rest) = trimmed.strip_prefix("标题") {
        let digits: String = rest.chars().filter(char::is_ascii_digit).collect();
        return digits.parse::<u8>().ok().filter(|n| (1..=6).contains(n));
    }
    if lower == "title" {
        return Some(1);
    }
    None
}

/// 按文档顺序遍历 `word/document.xml`，提取段落（含标题层级与 `$LaTeX$` 公式）与表格。
fn extract_docx_blocks(xml: &str) -> Vec<DocxBlock> {
    let mut reader = Reader::from_str(xml);
    let mut blocks: Vec<DocxBlock> = Vec::new();

    let mut table_depth: usize = 0;
    let mut current_table: Vec<Vec<String>> = Vec::new();
    let mut current_row: Vec<String> = Vec::new();
    let mut current_cell_paras: Vec<String> = Vec::new();
    let mut in_row = false;
    let mut in_cell = false;

    let mut in_paragraph = false;
    let mut current_para = String::new();
    let mut current_heading: Option<u8> = None;
    let mut in_text = false;
    let mut math_depth: usize = 0;
    let mut math_buf = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let qname = e.name();
                let name = local_name(qname.as_ref()).to_string();
                if math_depth > 0 {
                    math_depth += 1;
                    push_raw_start(&mut math_buf, &e, false);
                } else if name == "tbl" {
                    table_depth += 1;
                    if table_depth == 1 {
                        current_table.clear();
                    }
                } else if table_depth == 1 && name == "tr" {
                    in_row = true;
                    current_row.clear();
                } else if table_depth == 1 && in_row && name == "tc" {
                    in_cell = true;
                    current_cell_paras.clear();
                } else if name == "p" {
                    in_paragraph = true;
                    current_para.clear();
                    current_heading = None;
                } else if in_paragraph && name == "oMath" {
                    math_depth = 1;
                    math_buf.clear();
                    push_raw_start(&mut math_buf, &e, false);
                } else if in_paragraph && name == "t" {
                    in_text = true;
                } else if in_paragraph && name == "pStyle" {
                    for attr in e.attributes().flatten() {
                        if local_name(attr.key.as_ref()) == "val" {
                            current_heading = parse_heading_level(attr.value.as_ref());
                        }
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                let qname = e.name();
                let name = local_name(qname.as_ref());
                if math_depth > 0 {
                    push_raw_start(&mut math_buf, &e, true);
                } else if in_paragraph && matches!(name, "br" | "cr") {
                    current_para.push('\n');
                } else if in_paragraph && name == "tab" {
                    current_para.push('\t');
                } else if in_paragraph && name == "pStyle" {
                    for attr in e.attributes().flatten() {
                        if local_name(attr.key.as_ref()) == "val" {
                            current_heading = parse_heading_level(attr.value.as_ref());
                        }
                    }
                }
            }
            Ok(Event::Text(t)) => {
                let content = t.xml10_content();
                if math_depth > 0 {
                    math_buf.push_str(&escape_xml_text(&content));
                } else if in_text {
                    current_para.push_str(&content);
                }
            }
            Ok(Event::GeneralRef(g)) => {
                let raw = g.as_ref();
                if math_depth > 0 {
                    math_buf.push('&');
                    math_buf.push_str(raw);
                    math_buf.push(';');
                } else if in_text {
                    current_para.push_str(&resolve_xml_entity(raw));
                }
            }
            Ok(Event::End(e)) => {
                let qname = e.name();
                let name = local_name(qname.as_ref()).to_string();
                if math_depth > 0 {
                    math_buf.push_str("</");
                    math_buf.push_str(qname.as_ref());
                    math_buf.push('>');
                    math_depth -= 1;
                    if math_depth == 0 {
                        let latex = omml_xml_to_latex(&math_buf);
                        if !latex.is_empty() {
                            current_para.push('$');
                            current_para.push_str(&latex);
                            current_para.push('$');
                        }
                    }
                } else if name == "t" {
                    in_text = false;
                } else if name == "p" && in_paragraph {
                    in_paragraph = false;
                    let trimmed = current_para.trim().to_string();
                    if !trimmed.is_empty() {
                        if table_depth > 0 && in_cell {
                            current_cell_paras.push(trimmed);
                        } else if table_depth == 0 {
                            blocks.push(DocxBlock::Paragraph {
                                text: trimmed,
                                heading_level: current_heading,
                            });
                        }
                    }
                } else if table_depth == 1 && name == "tc" && in_cell {
                    in_cell = false;
                    current_row.push(current_cell_paras.join("\n"));
                } else if table_depth == 1 && name == "tr" && in_row {
                    in_row = false;
                    if current_row.iter().any(|c| !c.trim().is_empty()) {
                        current_table.push(std::mem::take(&mut current_row));
                    }
                } else if name == "tbl" && table_depth > 0 {
                    if table_depth == 1 && !current_table.is_empty() {
                        blocks.push(DocxBlock::Table(std::mem::take(&mut current_table)));
                    }
                    table_depth -= 1;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    blocks
}

/// 遍历 `word/document.xml`，将每个 `<w:p>` 还原为纯文本 + `$LaTeX$` 段落（向后兼容接口）。
pub fn extract_docx_paragraphs(xml: &str) -> Vec<String> {
    let mut paragraphs = Vec::new();
    for block in extract_docx_blocks(xml) {
        match block {
            DocxBlock::Paragraph { text, .. } => paragraphs.push(text),
            DocxBlock::Table(rows) => {
                for row in rows {
                    let joined = row
                        .into_iter()
                        .map(|c| c.trim().to_string())
                        .filter(|c| !c.is_empty())
                        .collect::<Vec<_>>()
                        .join(" | ");
                    if !joined.is_empty() {
                        paragraphs.push(joined);
                    }
                }
            }
        }
    }
    paragraphs
}

fn render_markdown_table(rows: &[Vec<String>]) -> Option<String> {
    if rows.is_empty() {
        return None;
    }
    let col_count = rows.iter().map(Vec::len).max().unwrap_or(0);
    if col_count == 0 {
        return None;
    }

    let format_row = |row: &[String]| -> String {
        let cells: Vec<String> = (0..col_count)
            .map(|idx| {
                row.get(idx)
                    .map(|s| s.trim().replace('|', "\\|").replace('\n', "<br>"))
                    .unwrap_or_default()
            })
            .collect();
        format!("| {} |", cells.join(" | "))
    };

    let mut lines = Vec::with_capacity(rows.len() + 1);
    lines.push(format_row(&rows[0]));
    lines.push(format!("| {} |", vec!["---"; col_count].join(" | ")));
    for row in rows.iter().skip(1) {
        lines.push(format_row(row));
    }
    Some(lines.join("\n"))
}

fn extract_docx_media_images(
    archive: &ZipArchive<'_>,
    warnings: &mut Vec<String>,
) -> Vec<ExtractedDocumentImage> {
    let mut images = Vec::new();
    let mut total_b64_bytes = 0usize;

    for entry_name in archive.entry_names() {
        let lower = entry_name.to_ascii_lowercase();
        if !lower.starts_with("word/media/") {
            continue;
        }
        let mime = if lower.ends_with(".png") {
            "image/png"
        } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
            "image/jpeg"
        } else if lower.ends_with(".webp") {
            "image/webp"
        } else if lower.ends_with(".gif") {
            "image/gif"
        } else if lower.ends_with(".bmp") {
            "image/bmp"
        } else {
            continue;
        };

        if images.len() >= MAX_DOCX_FALLBACK_IMAGES {
            warnings.push(format!(
                "Word 内嵌图片较多，已提取前 {MAX_DOCX_FALLBACK_IMAGES} 张用于 OCR 识别"
            ));
            break;
        }
        let Ok(raw_bytes) = archive.read_entry(entry_name) else {
            continue;
        };
        if raw_bytes.is_empty() {
            continue;
        }
        let encoded = base64::engine::general_purpose::STANDARD.encode(&raw_bytes);
        let data_url = format!("data:{mime};base64,{encoded}");
        if total_b64_bytes + data_url.len() > MAX_DOCX_IMAGES_TOTAL_BASE64_BYTES {
            warnings.push("Word 内嵌图片总体积已达安全上限，已保留前序图片".into());
            break;
        }
        total_b64_bytes += data_url.len();
        let file_name = entry_name
            .rsplit('/')
            .next()
            .unwrap_or(entry_name)
            .to_string();
        images.push(ExtractedDocumentImage {
            name: file_name,
            mime_type: mime.to_string(),
            data_url,
            width: 0,
            height: 0,
        });
    }

    images
}

fn push_raw_start(buf: &mut String, e: &quick_xml::events::BytesStart<'_>, empty: bool) {
    buf.push('<');
    buf.push_str(e.name().as_ref());
    for attr in e.attributes().flatten() {
        buf.push(' ');
        buf.push_str(attr.key.as_ref());
        buf.push_str("=\"");
        buf.push_str(attr.value.as_ref());
        buf.push('"');
    }
    if empty {
        buf.push_str("/>");
    } else {
        buf.push('>');
    }
}

fn escape_xml_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

struct DraftQuestion {
    content: String,
    options: Vec<(String, String)>,
    answer: String,
    analysis: String,
}

impl DraftQuestion {
    fn into_input(self) -> Result<CreateQuestionInput, String> {
        let content = self.content.trim().to_string();
        if content.is_empty() {
            return Err("题干为空".into());
        }
        let raw_answer = self.answer.trim().to_string();
        if raw_answer.is_empty() {
            return Err(format!(
                "题目缺少答案：{}",
                content.chars().take(24).collect::<String>()
            ));
        }

        let (qtype, options, normalized_answer) = if self.options.len() >= 2 {
            let letters: Vec<char> = raw_answer
                .chars()
                .filter(|c| c.is_ascii_alphabetic())
                .map(|c| c.to_ascii_uppercase())
                .collect();
            let qtype = if letters.len() > 1 {
                "multiple"
            } else {
                "single"
            };
            let ans = if letters.is_empty() {
                raw_answer
            } else if letters.len() > 1 {
                letters
                    .iter()
                    .map(char::to_string)
                    .collect::<Vec<_>>()
                    .join(",")
            } else {
                letters[0].to_string()
            };
            let opts = json!(
                self.options
                    .into_iter()
                    .map(|(id, text)| json!({ "id": id, "text": text }))
                    .collect::<Vec<_>>()
            );
            (qtype.to_string(), Some(opts), ans)
        } else if matches!(
            raw_answer.to_lowercase().as_str(),
            "正确" | "对" | "true" | "t" | "√" | "错误" | "错" | "false" | "f" | "×"
        ) {
            let ans = if matches!(
                raw_answer.to_lowercase().as_str(),
                "正确" | "对" | "true" | "t" | "√"
            ) {
                "正确".into()
            } else {
                "错误".into()
            };
            ("boolean".into(), None, ans)
        } else if content.contains("___") || content.contains("（）") || content.contains("()") {
            ("fill".into(), None, raw_answer)
        } else {
            ("short".into(), None, raw_answer)
        };

        Ok(CreateQuestionInput {
            r#type: qtype,
            content,
            options,
            answer: normalized_answer,
            analysis: if self.analysis.trim().is_empty() {
                None
            } else {
                Some(self.analysis.trim().to_string())
            },
        })
    }
}

fn strip_question_prefix(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    let bytes = trimmed.as_bytes();
    let mut digits = 0;
    while digits < bytes.len() && bytes[digits].is_ascii_digit() {
        digits += 1;
    }
    if digits > 0 {
        let rest = &trimmed[digits..];
        for sep in [".", "、", ")", "）", ":", "："] {
            if let Some(after) = rest.strip_prefix(sep) {
                return Some(after.trim());
            }
        }
    }
    None
}

fn strip_option_prefix(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    let mut chars = trimmed.chars();
    let first = chars.next()?;
    if !matches!(first, 'A'..='H' | 'a'..='h') {
        return None;
    }
    let rest = chars.as_str();
    for sep in [".", "、", ")", "）", ":", "："] {
        if let Some(after) = rest.strip_prefix(sep) {
            return Some((
                first.to_ascii_uppercase().to_string(),
                after.trim().to_string(),
            ));
        }
    }
    None
}

fn strip_labeled_prefix<'a>(line: &'a str, labels: &[&str]) -> Option<&'a str> {
    let trimmed = line.trim();
    for label in labels {
        if let Some(rest) = trimmed.strip_prefix(label) {
            return Some(rest.trim());
        }
    }
    None
}

pub(crate) fn parse_paragraphs_to_questions(paragraphs: &[String]) -> IngestParseResult {
    let mut drafts: Vec<DraftQuestion> = Vec::new();
    let mut current: Option<DraftQuestion> = None;

    for raw in paragraphs {
        for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if let Some(ans) = strip_labeled_prefix(
                line,
                &[
                    "参考答案：",
                    "参考答案:",
                    "标准答案：",
                    "标准答案:",
                    "答案：",
                    "答案:",
                    "Answer:",
                    "Answer：",
                ],
            ) {
                if let Some(draft) = current.as_mut() {
                    draft.answer = ans.to_string();
                }
            } else if let Some(ana) = strip_labeled_prefix(
                line,
                &[
                    "解析：",
                    "解析:",
                    "详解：",
                    "详解:",
                    "答案解析：",
                    "答案解析:",
                    "Analysis:",
                    "Analysis：",
                ],
            ) {
                if let Some(draft) = current.as_mut() {
                    if !draft.analysis.is_empty() {
                        draft.analysis.push('\n');
                    }
                    draft.analysis.push_str(ana);
                }
            } else if let Some((opt_id, opt_text)) = strip_option_prefix(line) {
                if let Some(draft) = current.as_mut() {
                    draft.options.push((opt_id, opt_text));
                }
            } else if let Some(stem) = strip_question_prefix(line) {
                if let Some(prev) = current.take() {
                    drafts.push(prev);
                }
                current = Some(DraftQuestion {
                    content: stem.to_string(),
                    options: Vec::new(),
                    answer: String::new(),
                    analysis: String::new(),
                });
            } else if let Some(draft) = current.as_mut() {
                if !draft.analysis.is_empty() {
                    draft.analysis.push('\n');
                    draft.analysis.push_str(line);
                } else if draft.options.is_empty() && draft.answer.is_empty() {
                    draft.content.push('\n');
                    draft.content.push_str(line);
                }
            }
        }
    }
    if let Some(last) = current {
        drafts.push(last);
    }

    let mut questions = Vec::new();
    let mut errors = Vec::new();
    for (idx, draft) in drafts.into_iter().enumerate() {
        match draft.into_input() {
            Ok(q) => questions.push(q),
            Err(msg) => errors.push(format!("第 {} 题解析失败: {msg}", idx + 1)),
        }
    }

    IngestParseResult {
        source_format: "docx".into(),
        questions,
        errors,
    }
}
