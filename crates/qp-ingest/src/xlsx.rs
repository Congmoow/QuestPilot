//! Excel `.xlsx` 题库表格解析器（支持共享字符串 `sharedStrings.xml` 与内联单元格）。

use std::collections::BTreeMap;

use qp_domain::CreateQuestionInput;
use quick_xml::Reader;
use quick_xml::events::Event;
use serde_json::json;

use crate::IngestParseResult;
use crate::zip_io::ZipArchive;

/// 解析 `.xlsx` 字节流首张工作表为题目草稿列表。
pub fn parse_xlsx_bytes(bytes: &[u8]) -> Result<IngestParseResult, String> {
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
    let rows = parse_sheet_rows(&sheet_xml, &shared_strings);
    Ok(map_rows_to_questions(&rows))
}

fn local_name(raw: &str) -> &str {
    raw.rsplit(':').next().unwrap_or(raw)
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

fn map_rows_to_questions(rows: &[Vec<String>]) -> IngestParseResult {
    if rows.len() < 2 {
        return IngestParseResult {
            source_format: "xlsx".into(),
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
            source_format: "xlsx".into(),
            questions: Vec::new(),
            errors: vec!["表头缺少必需列：题干 / content".into()],
        };
    };
    let Some(answer_idx) = col_answer else {
        return IngestParseResult {
            source_format: "xlsx".into(),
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

        let raw_type = col_type.map(&get).unwrap_or_default();
        let qtype = normalize_question_type(&raw_type, opts.len() >= 2);
        let options = if matches!(qtype.as_str(), "single" | "multiple") && opts.len() >= 2 {
            Some(serde_json::Value::Array(opts))
        } else {
            None
        };
        let analysis = col_analysis.map(&get).filter(|s| !s.is_empty());

        questions.push(CreateQuestionInput {
            r#type: qtype,
            content,
            options,
            answer,
            analysis,
        });
    }

    IngestParseResult {
        source_format: "xlsx".into(),
        questions,
        errors,
    }
}
