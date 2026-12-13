//! Excel / 电子表格解析器（支持 `.xlsx` / `.xlsm` / `.xls` / `.xlsb` / `.ods` 多工作表）。
//!
//! 优先使用 `calamine` 进行完整工作簿读取，对缺少 `workbook.xml` 的极简 `.xlsx` 归档自动回退到内置 OOXML 读取器。

use std::collections::BTreeMap;
use std::io::Cursor;

use calamine::{Data, Reader as CalamineReader, open_workbook_auto_from_rs};
use qp_domain::CreateQuestionInput;
use quick_xml::Reader;
use quick_xml::events::Event;
use serde_json::json;

use crate::zip_io::ZipArchive;
use crate::{DocumentExtractResult, IngestParseResult};

const MAX_SPREADSHEET_CHARS: usize = 200_000;
const MAX_SPREADSHEET_ROWS_PER_SHEET: usize = 5_000;

struct ExtractedSheet {
    name: String,
    rows: Vec<Vec<String>>,
    truncated_rows: usize,
}

/// 从电子表格（`.xlsx`/`.xlsm`/`.xls`/`.xlsb`/`.ods`）字节流提取多工作表 Markdown，供 AI 问答与 AI 智能解析使用。
pub fn extract_spreadsheet_bytes(
    bytes: &[u8],
    format_hint: &str,
) -> Result<DocumentExtractResult, String> {
    let sheets = read_all_sheets(bytes)?;
    if sheets.is_empty() {
        return Err("电子表格中未找到包含数据的工作表".into());
    }

    let mut warnings = Vec::new();
    let mut sections = Vec::with_capacity(sheets.len());
    let mut total_rows = 0usize;
    let mut accumulated_chars = 0usize;
    let mut truncated_by_chars = false;

    for sheet in &sheets {
        total_rows += sheet.rows.len();
        if sheet.truncated_rows > 0 {
            warnings.push(format!(
                "工作表「{}」行数较多，已截断保留前 {} 行（省略 {} 行）",
                sheet.name,
                sheet.rows.len(),
                sheet.truncated_rows
            ));
        }

        let Some(table_md) = render_sheet_markdown(&sheet.name, &sheet.rows) else {
            continue;
        };
        let section_chars = table_md.chars().count();
        if accumulated_chars + section_chars > MAX_SPREADSHEET_CHARS {
            let remaining = MAX_SPREADSHEET_CHARS.saturating_sub(accumulated_chars);
            if remaining > 128 {
                let partial: String = table_md.chars().take(remaining).collect();
                sections.push(partial);
            }
            truncated_by_chars = true;
            break;
        }
        accumulated_chars += section_chars;
        sections.push(table_md);
    }

    if truncated_by_chars {
        warnings.push(format!(
            "电子表格文本总长度较长，已截断保留前 {MAX_SPREADSHEET_CHARS} 字符"
        ));
    }

    let text = sections.join("\n\n").trim().to_string();
    if text.is_empty() {
        return Err("电子表格内容为空，未提取到有效单元格数据".into());
    }

    let sheet_count = sheets.len();
    let summary = format!("{sheet_count} 个工作表 · {total_rows} 行");
    let normalized_format = if format_hint.trim().is_empty() {
        "xlsx".to_string()
    } else {
        format_hint.trim().to_ascii_lowercase()
    };

    Ok(DocumentExtractResult {
        format: normalized_format,
        text,
        summary,
        page_count: None,
        sheet_count: Some(sheet_count as u32),
        images: Vec::new(),
        warnings,
    })
}

/// 解析 `.xlsx` / `.xlsm` / `.xls` / `.xlsb` / `.ods` 字节流全部工作表为题目草稿列表。
pub fn parse_spreadsheet_bytes(
    bytes: &[u8],
    format_hint: &str,
) -> Result<IngestParseResult, String> {
    let source_format = if format_hint.trim().is_empty() {
        "xlsx"
    } else {
        format_hint
    };
    let sheets = read_all_sheets(bytes)?;
    if sheets.is_empty() {
        return Ok(IngestParseResult {
            source_format: source_format.into(),
            questions: Vec::new(),
            errors: vec!["工作簿为空或缺少有效数据行".into()],
        });
    }

    let multi_sheet = sheets.len() > 1;
    let mut all_questions = Vec::new();
    let mut all_errors = Vec::new();

    for sheet in sheets {
        let parsed = map_rows_to_questions(&sheet.rows, source_format);
        let sheet_has_questions = !parsed.questions.is_empty();
        all_questions.extend(parsed.questions);
        if sheet_has_questions || !multi_sheet {
            for err in parsed.errors {
                if multi_sheet {
                    all_errors.push(format!("工作表「{}」- {err}", sheet.name));
                } else {
                    all_errors.push(err);
                }
            }
        }
    }

    if all_questions.is_empty() && all_errors.is_empty() {
        all_errors.push("所有工作表均缺少必需表头列：题干 / content 与 答案 / answer".into());
    }

    Ok(IngestParseResult {
        source_format: source_format.into(),
        questions: all_questions,
        errors: all_errors,
    })
}

/// 解析 `.xlsx` 字节流为题目草稿列表（向后兼容入口）。
pub fn parse_xlsx_bytes(bytes: &[u8]) -> Result<IngestParseResult, String> {
    parse_spreadsheet_bytes(bytes, "xlsx")
}

fn read_all_sheets(bytes: &[u8]) -> Result<Vec<ExtractedSheet>, String> {
    if let Ok(mut workbook) = open_workbook_auto_from_rs(Cursor::new(bytes)) {
        let sheet_names = workbook.sheet_names().to_vec();
        let mut sheets = Vec::new();

        for name in sheet_names {
            let Ok(range) = workbook.worksheet_range(&name) else {
                continue;
            };
            let mut rows: Vec<Vec<String>> = Vec::new();
            let mut truncated_rows = 0usize;

            for raw_row in range.rows() {
                let mut row_vals: Vec<String> = raw_row.iter().map(format_calamine_cell).collect();
                while row_vals.last().is_some_and(|c| c.is_empty()) {
                    row_vals.pop();
                }
                if row_vals.is_empty() {
                    continue;
                }
                if rows.len() >= MAX_SPREADSHEET_ROWS_PER_SHEET {
                    truncated_rows += 1;
                    continue;
                }
                rows.push(row_vals);
            }

            if !rows.is_empty() {
                sheets.push(ExtractedSheet {
                    name,
                    rows,
                    truncated_rows,
                });
            }
        }

        if !sheets.is_empty() {
            return Ok(sheets);
        }
    }

    // 回退路径：兼容缺少 workbook.xml 的极简合成 `.xlsx` ZIP 包
    if bytes.len() >= 4 && &bytes[..4] == b"PK\x03\x04" {
        let rows = read_minimal_ooxml_sheet1(bytes)?;
        if !rows.is_empty() {
            return Ok(vec![ExtractedSheet {
                name: "Sheet1".into(),
                rows,
                truncated_rows: 0,
            }]);
        }
    }

    Err("无法解析该电子表格文件，请确认其为有效的 .xlsx / .xls / .xlsb / .ods 文件且未加密".into())
}

fn format_calamine_cell(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => {
            if f.is_finite() && f.fract().abs() < 1e-9 && f.abs() < 1e15 {
                format!("{:.0}", f)
            } else {
                let s = format!("{f}");
                s.trim().to_string()
            }
        }
        Data::Bool(b) => {
            if *b {
                "TRUE".into()
            } else {
                "FALSE".into()
            }
        }
        Data::DateTime(dt) => {
            let v = dt.as_f64();
            if v.is_finite() && v.fract().abs() < 1e-9 {
                format!("{:.0}", v)
            } else {
                format!("{v:.4}")
            }
        }
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.trim().to_string(),
        Data::Error(e) => format!("#ERR({e})"),
    }
}

fn render_sheet_markdown(sheet_name: &str, rows: &[Vec<String>]) -> Option<String> {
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

    let mut lines = Vec::with_capacity(rows.len() + 3);
    lines.push(format!("## 工作表：{sheet_name}（共 {} 行）", rows.len()));
    lines.push(String::new());
    lines.push(format_row(&rows[0]));
    lines.push(format!("| {} |", vec!["---"; col_count].join(" | ")));
    for row in rows.iter().skip(1) {
        lines.push(format_row(row));
    }
    Some(lines.join("\n"))
}

fn read_minimal_ooxml_sheet1(bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    let archive = ZipArchive::parse(bytes)?;
    let shared_strings = if archive.has_entry("xl/sharedStrings.xml") {
        let xml = archive.read_entry_utf8("xl/sharedStrings.xml")?;
        parse_shared_strings(&xml)
    } else {
        Vec::new()
    };

    let sheet_xml = archive
        .read_entry_utf8("xl/worksheets/sheet1.xml")
        .map_err(|e| format!("读取工作表 sheet1.xml 失败: {e}"))?;
    Ok(parse_sheet_rows(&sheet_xml, &shared_strings))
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

fn parse_shared_strings(xml: &str) -> Vec<String> {
    let mut reader = Reader::from_str(xml);
    let mut strings = Vec::new();
    let mut in_si = false;
    let mut in_t = false;
    let mut current = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let qname = e.name();
                let name = local_name(qname.as_ref());
                if name == "si" {
                    in_si = true;
                    current.clear();
                } else if in_si && name == "t" {
                    in_t = true;
                }
            }
            Ok(Event::Text(t)) if in_t => {
                current.push_str(&t.xml10_content());
            }
            Ok(Event::GeneralRef(g)) if in_t => {
                current.push_str(&resolve_xml_entity(g.as_ref()));
            }
            Ok(Event::End(e)) => {
                let qname = e.name();
                let name = local_name(qname.as_ref());
                if name == "t" {
                    in_t = false;
                } else if name == "si" && in_si {
                    in_si = false;
                    strings.push(std::mem::take(&mut current));
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    strings
}

fn col_letters_to_index(cell_ref: &str) -> usize {
    let mut col = 0_usize;
    for ch in cell_ref.chars() {
        if ch.is_ascii_alphabetic() {
            col = col * 26 + ((ch.to_ascii_uppercase() as usize) - ('A' as usize) + 1);
        } else {
            break;
        }
    }
    col.saturating_sub(1)
}

fn parse_sheet_rows(xml: &str, shared_strings: &[String]) -> Vec<Vec<String>> {
    let mut reader = Reader::from_str(xml);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut current_row: BTreeMap<usize, String> = BTreeMap::new();
    let mut in_row = false;
    let mut current_col: usize = 0;
    let mut cell_type = String::new();
    let mut in_value = false;
    let mut in_inline_t = false;
    let mut cell_buf = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = local_name(e.name().as_ref()).to_string();
                if name == "row" {
                    in_row = true;
                    current_row.clear();
                } else if in_row && name == "c" {
                    cell_buf.clear();
                    cell_type.clear();
                    current_col = current_row.keys().next_back().map_or(0, |k| k + 1);
                    for attr in e.attributes().flatten() {
                        match attr.key.as_ref() {
                            "r" => {
                                current_col = col_letters_to_index(attr.value.as_ref());
                            }
                            "t" => {
                                cell_type = attr.value.as_ref().to_string();
                            }
                            _ => {}
                        }
                    }
                } else if in_row && name == "v" {
                    in_value = true;
                } else if in_row && name == "t" {
                    in_inline_t = true;
                }
            }
            Ok(Event::Text(t)) if in_value || in_inline_t => {
                cell_buf.push_str(&t.xml10_content());
            }
            Ok(Event::GeneralRef(g)) if in_value || in_inline_t => {
                cell_buf.push_str(&resolve_xml_entity(g.as_ref()));
            }
            Ok(Event::End(e)) => {
                let qname = e.name();
                let name = local_name(qname.as_ref());
                if name == "v" {
                    in_value = false;
                } else if name == "t" {
                    in_inline_t = false;
                } else if name == "c" && in_row {
                    let resolved = if cell_type == "s" {
                        cell_buf
                            .trim()
                            .parse::<usize>()
                            .ok()
                            .and_then(|idx| shared_strings.get(idx))
                            .cloned()
                            .unwrap_or_default()
                    } else {
                        cell_buf.trim().to_string()
                    };
                    current_row.insert(current_col, resolved);
                } else if name == "row" && in_row {
                    in_row = false;
                    let max_col = current_row.keys().next_back().copied().unwrap_or(0);
                    let mut row_vec = vec![String::new(); max_col + 1];
                    for (idx, val) in std::mem::take(&mut current_row) {
                        if idx < row_vec.len() {
                            row_vec[idx] = val;
                        }
                    }
                    if row_vec.iter().any(|c| !c.trim().is_empty()) {
                        rows.push(row_vec);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    rows
}

fn normalize_question_type(raw: &str, has_options: bool) -> String {
    match raw.trim().to_lowercase().as_str() {
        "single" | "单选" | "单选题" => "single".into(),
        "multiple" | "多选" | "多选题" => "multiple".into(),
        "boolean" | "判断" | "判断题" => "boolean".into(),
        "fill" | "填空" | "填空题" => "fill".into(),
        "short" | "简答" | "简答题" => "short".into(),
        _ if has_options => "single".into(),
        _ => "short".into(),
    }
}

pub(crate) fn map_rows_to_questions(
    rows: &[Vec<String>],
    source_format: &str,
) -> IngestParseResult {
    if rows.len() < 2 {
        return IngestParseResult {
            source_format: source_format.into(),
            questions: Vec::new(),
            errors: vec!["工作表为空或缺少数据行".into()],
        };
    }

    let header: Vec<String> = rows[0].iter().map(|h| h.trim().to_lowercase()).collect();

    let find_col = |keys: &[&str]| -> Option<usize> {
        header
            .iter()
            .position(|h| keys.iter().any(|k| h == k || h.contains(k)))
    };

    let col_type = find_col(&["题型", "type"]);
    let col_content = find_col(&["题干", "题目", "content", "question"]);
    let col_answer = find_col(&["答案", "answer"]);
    let col_analysis = find_col(&["解析", "analysis", "explanation"]);

    let option_cols: Vec<(String, usize)> = ["a", "b", "c", "d", "e", "f"]
        .iter()
        .filter_map(|letter| {
            let label_cn = format!("选项{letter}");
            let label_en = format!("option{letter}");
            let label_en2 = format!("option_{letter}");
            let idx = header
                .iter()
                .position(|h| h == letter || h == &label_cn || h == &label_en || h == &label_en2)?;
            Some((letter.to_uppercase(), idx))
        })
        .collect();

    let Some(content_idx) = col_content else {
        return IngestParseResult {
            source_format: source_format.into(),
            questions: Vec::new(),
            errors: vec!["表头缺少必需列：题干 / content".into()],
        };
    };
    let Some(answer_idx) = col_answer else {
        return IngestParseResult {
            source_format: source_format.into(),
            questions: Vec::new(),
            errors: vec!["表头缺少必需列：答案 / answer".into()],
        };
    };

    let mut questions = Vec::new();
    let mut errors = Vec::new();

    for (row_offset, row) in rows.iter().skip(1).enumerate() {
        let row_num = row_offset + 2;
        let get = |idx: usize| -> String {
            row.get(idx)
                .map(|s| s.trim().to_string())
                .unwrap_or_default()
        };

        let content = get(content_idx);
        let answer = get(answer_idx);
        if content.is_empty() || answer.is_empty() {
            errors.push(format!("第 {row_num} 行缺少题干或答案"));
            continue;
        }

        let mut opts = Vec::new();
        for (id, idx) in &option_cols {
            let text = get(*idx);
            if !text.is_empty() {
                opts.push(json!({ "id": id, "text": text }));
            }
        }

        let raw_type = col_type.map(get).unwrap_or_default();
        let qtype = normalize_question_type(&raw_type, opts.len() >= 2);
        let options = if matches!(qtype.as_str(), "single" | "multiple") && opts.len() >= 2 {
            Some(serde_json::Value::Array(opts))
        } else {
            None
        };
        let analysis = col_analysis.map(get).filter(|s| !s.is_empty());

        questions.push(CreateQuestionInput {
            r#type: qtype,
            content,
            options,
            answer,
            analysis,
        });
    }

    IngestParseResult {
        source_format: source_format.into(),
        questions,
        errors,
    }
}
