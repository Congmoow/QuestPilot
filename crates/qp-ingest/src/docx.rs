//! Word `.docx` 文档解析器：提取正文段落与 OMML 公式并切分为结构化题目草稿。

use qp_domain::CreateQuestionInput;
use quick_xml::Reader;
use quick_xml::events::Event;
use serde_json::json;

use crate::IngestParseResult;
use crate::omml::omml_xml_to_latex;
use crate::zip_io::ZipArchive;

/// 解析 `.docx` 字节流为可审核导入的题目草稿列表。
pub fn parse_docx_bytes(bytes: &[u8]) -> Result<IngestParseResult, String> {
    let archive = ZipArchive::parse(bytes)?;
    let xml = archive.read_entry_utf8("word/document.xml")?;
    let paragraphs = extract_docx_paragraphs(&xml);
    Ok(parse_paragraphs_to_questions(&paragraphs))
}

fn local_name(raw: &str) -> &str {
    raw.rsplit(':').next().unwrap_or(raw)
}

/// 遍历 `word/document.xml`，将每个 `<w:p>` 还原为纯文本 + `$LaTeX$` 段落。
pub fn extract_docx_paragraphs(xml: &str) -> Vec<String> {
    let mut reader = Reader::from_str(xml);
    let mut paragraphs = Vec::new();
    let mut in_paragraph = false;
    let mut current_para = String::new();
    let mut in_text = false;
    let mut math_depth: usize = 0;
    let mut math_buf = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = local_name(e.name().as_ref()).to_string();
                if math_depth > 0 {
                    math_depth += 1;
                    push_raw_start(&mut math_buf, &e, false);
                } else if name == "p" {
                    in_paragraph = true;
                    current_para.clear();
                } else if in_paragraph && name == "oMath" {
                    math_depth = 1;
                    math_buf.clear();
                    push_raw_start(&mut math_buf, &e, false);
                } else if in_paragraph && name == "t" {
                    in_text = true;
                }
            }
            Ok(Event::Empty(e)) => {
                let qname = e.name();
                let name = local_name(qname.as_ref());
                if math_depth > 0 {
                    push_raw_start(&mut math_buf, &e, true);
                } else if in_paragraph && name == "br" {
                    current_para.push('\n');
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
                    match raw {
                        "lt" => current_para.push('<'),
                        "gt" => current_para.push('>'),
                        "amp" => current_para.push('&'),
                        "quot" => current_para.push('"'),
                        "apos" => current_para.push('\''),
                        _ => {}
                    }
                }
            }
            Ok(Event::End(e)) => {
                let name = local_name(e.name().as_ref()).to_string();
                if math_depth > 0 {
                    math_buf.push_str("</");
                    math_buf.push_str(e.name().as_ref());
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
                        paragraphs.push(trimmed);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    paragraphs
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

fn parse_paragraphs_to_questions(paragraphs: &[String]) -> IngestParseResult {
    let mut drafts: Vec<DraftQuestion> = Vec::new();
    let mut current: Option<DraftQuestion> = None;

    for raw in paragraphs {
        for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if let Some(ans) = strip_labeled_prefix(
                line,
                &[
                    "参考答案：",
                    "参考答案:",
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
