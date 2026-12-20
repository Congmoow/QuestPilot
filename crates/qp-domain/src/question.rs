use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{DomainError, ErrorCode};
use crate::grading::count_fill_blanks;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct QuestionOption {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FillBlankSpec {
    pub acceptable_answers: Vec<String>,
}

/// 强类型题型载荷，杜绝非法组合状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum QuestionKind {
    Single {
        options: Vec<QuestionOption>,
        #[serde(rename = "answerId")]
        answer_id: String,
    },
    Multiple {
        options: Vec<QuestionOption>,
        #[serde(rename = "answerIds")]
        answer_ids: Vec<String>,
    },
    Boolean {
        answer: bool,
    },
    Fill {
        blanks: Vec<FillBlankSpec>,
    },
    Short {
        #[serde(rename = "referenceAnswer")]
        reference_answer: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        rubric: Option<String>,
    },
}

impl QuestionKind {
    pub fn kind_str(&self) -> &'static str {
        match self {
            Self::Single { .. } => "single",
            Self::Multiple { .. } => "multiple",
            Self::Boolean { .. } => "boolean",
            Self::Fill { .. } => "fill",
            Self::Short { .. } => "short",
        }
    }

    /// 从兼容旧版扁平 DTO 解析并校验领域不变量。
    pub fn from_legacy(
        qtype: &str,
        content: &str,
        options: Option<&Value>,
        answer: &str,
    ) -> Result<Self, DomainError> {
        if content.trim().is_empty() {
            return Err(DomainError::validation(
                ErrorCode::EmptyQuestionContent,
                "题干内容不能为空",
            ));
        }

        match qtype {
            "single" => {
                let parsed_options = parse_choice_options(options)?;
                let trimmed = answer.trim();
                if trimmed.is_empty() {
                    return Err(DomainError::validation(
                        ErrorCode::InvalidAnswer,
                        "单选题必须设置正确答案",
                    ));
                }
                if !parsed_options.iter().any(|opt| opt.id == trimmed) {
                    return Err(DomainError::validation(
                        ErrorCode::InvalidAnswer,
                        "答案必须是有效的选项",
                    ));
                }
                Ok(Self::Single {
                    options: parsed_options,
                    answer_id: trimmed.to_string(),
                })
            }
            "multiple" => {
                let parsed_options = parse_choice_options(options)?;
                if answer.trim().is_empty() {
                    return Err(DomainError::validation(
                        ErrorCode::InvalidAnswer,
                        "多选题必须设置正确答案",
                    ));
                }
                let mut seen_ans = std::collections::HashSet::<&str>::new();
                let answer_ids: Vec<String> = answer
                    .split('|')
                    .map(str::trim)
                    .filter(|v| !v.is_empty())
                    .filter(|v| seen_ans.insert(*v))
                    .map(ToString::to_string)
                    .collect();
                if answer_ids.is_empty() {
                    return Err(DomainError::validation(
                        ErrorCode::InvalidAnswer,
                        "多选题必须至少选择一个正确答案",
                    ));
                }
                for id in &answer_ids {
                    if !parsed_options.iter().any(|opt| &opt.id == id) {
                        return Err(DomainError::validation(
                            ErrorCode::InvalidAnswer,
                            format!("答案 \"{id}\" 不是有效的选项"),
                        ));
                    }
                }
                Ok(Self::Multiple {
                    options: parsed_options,
                    answer_ids,
                })
            }
            "boolean" => {
                let normalized = answer.trim();
                match normalized {
                    "正确" | "true" | "True" | "TRUE" => Ok(Self::Boolean { answer: true }),
                    "错误" | "false" | "False" | "FALSE" => Ok(Self::Boolean { answer: false }),
                    _ => Err(DomainError::validation(
                        ErrorCode::InvalidAnswer,
                        "判断题答案必须是\"正确\"或\"错误\"",
                    )),
                }
            }
            "fill" => {
                let blank_count = count_fill_blanks(content);
                if blank_count == 0 {
                    return Err(DomainError::validation(
                        ErrorCode::BlankCountMismatch,
                        "填空题题干中必须包含至少一个空栏标记（_、___、＿＿、（ ）或( )）",
                    ));
                }
                if answer.trim().is_empty() {
                    return Err(DomainError::validation(
                        ErrorCode::InvalidAnswer,
                        "填空题必须设置答案",
                    ));
                }
                let parts: Vec<&str> = answer.split('|').collect();
                if parts.len() != blank_count {
                    return Err(DomainError::validation_with_details(
                        ErrorCode::BlankCountMismatch,
                        format!("答案数量({})与空栏数量({blank_count})不匹配", parts.len()),
                        json!({ "expected": blank_count, "actual": parts.len() }),
                    ));
                }
                let mut blanks = Vec::with_capacity(parts.len());
                for (index, part) in parts.iter().enumerate() {
                    let trimmed = part.trim();
                    if trimmed.is_empty() {
                        return Err(DomainError::validation(
                            ErrorCode::InvalidAnswer,
                            format!("第 {} 个空的答案不能为空", index + 1),
                        ));
                    }
                    blanks.push(FillBlankSpec {
                        acceptable_answers: vec![trimmed.to_string()],
                    });
                }
                Ok(Self::Fill { blanks })
            }
            "short" => {
                if !answer.is_empty() && answer.trim().is_empty() {
                    return Err(DomainError::validation(
                        ErrorCode::InvalidAnswer,
                        "答案必须是字符串",
                    ));
                }
                Ok(Self::Short {
                    reference_answer: answer.to_string(),
                    rubric: None,
                })
            }
            _ => Err(DomainError::validation(
                ErrorCode::InvalidQuestionType,
                "无效的题型",
            )),
        }
    }

    /// 宽松解析旧库历史行（迁移阶段容忍历史上可能绕过校验的旧数据）。
    pub fn from_legacy_lenient(qtype: &str, options: Option<&Value>, answer: &str) -> Self {
        let fallback_options = || -> Vec<QuestionOption> {
            options
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .enumerate()
                        .map(|(i, item)| {
                            let id = item
                                .get("id")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_string();
                            let text = item
                                .get("text")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_string();
                            QuestionOption {
                                id: if id.is_empty() {
                                    format!("{}", (b'A' + (i as u8 % 26)) as char)
                                } else {
                                    id
                                },
                                text,
                            }
                        })
                        .collect()
                })
                .unwrap_or_default()
        };

        match qtype {
            "single" => Self::Single {
                options: fallback_options(),
                answer_id: answer.trim().to_string(),
            },
            "multiple" => Self::Multiple {
                options: fallback_options(),
                answer_ids: answer
                    .split('|')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToString::to_string)
                    .collect(),
            },
            "boolean" => Self::Boolean {
                answer: matches!(answer.trim(), "正确" | "true" | "True" | "TRUE"),
            },
            "fill" => Self::Fill {
                blanks: answer
                    .split('|')
                    .map(|part| FillBlankSpec {
                        acceptable_answers: vec![part.trim().to_string()],
                    })
                    .collect(),
            },
            _ => Self::Short {
                reference_answer: answer.to_string(),
                rubric: None,
            },
        }
    }

    /// 投影回旧版扁平字段 `(type, options, answer)`，保持向后兼容。
    pub fn to_legacy_fields(&self) -> (String, Option<Value>, String) {
        match self {
            Self::Single { options, answer_id } => (
                "single".to_string(),
                serde_json::to_value(options).ok(),
                answer_id.clone(),
            ),
            Self::Multiple {
                options,
                answer_ids,
            } => (
                "multiple".to_string(),
                serde_json::to_value(options).ok(),
                answer_ids.join("|"),
            ),
            Self::Boolean { answer } => (
                "boolean".to_string(),
                None,
                if *answer { "正确" } else { "错误" }.to_string(),
            ),
            Self::Fill { blanks } => {
                let answer = blanks
                    .iter()
                    .map(|b| b.acceptable_answers.first().cloned().unwrap_or_default())
                    .collect::<Vec<_>>()
                    .join("|");
                ("fill".to_string(), None, answer)
            }
            Self::Short {
                reference_answer, ..
            } => ("short".to_string(), None, reference_answer.clone()),
        }
    }
}

fn parse_choice_options(options: Option<&Value>) -> Result<Vec<QuestionOption>, DomainError> {
    let items = options.and_then(Value::as_array).ok_or_else(|| {
        DomainError::validation(ErrorCode::InvalidOptions, "选择题至少需要2个选项")
    })?;

    if items.len() < 2 {
        return Err(DomainError::validation(
            ErrorCode::InvalidOptions,
            "选择题至少需要2个选项",
        ));
    }

    let mut result = Vec::with_capacity(items.len());
    let mut seen_ids = std::collections::HashSet::<&str>::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let id = item
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let text = item
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        if id.is_empty() || text.is_empty() {
            return Err(DomainError::validation(
                ErrorCode::InvalidOptions,
                format!("选项 {} 格式无效", index + 1),
            ));
        }
        if !seen_ids.insert(id) {
            return Err(DomainError::validation(
                ErrorCode::InvalidOptions,
                format!("选项 ID \"{id}\" 重复"),
            ));
        }
        result.push(QuestionOption {
            id: id.to_string(),
            text: text.to_string(),
        });
    }
    Ok(result)
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct QuestionRecord {
    pub id: i64,
    pub bank_id: i64,
    pub kind: QuestionKind,
    pub stem_md: String,
    pub analysis_md: Option<String>,
    pub content_hash: String,
    pub version: i64,
    pub deleted_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct QuestionRevision {
    pub id: i64,
    pub question_id: i64,
    pub version: i64,
    pub snapshot: Value,
    pub created_at: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::json;

    #[test]
    fn single_choice_roundtrip_legacy() {
        let opts = json!([
            { "id": "A", "text": "Rust" },
            { "id": "B", "text": "Go" }
        ]);
        let kind = QuestionKind::from_legacy("single", "主力语言?", Some(&opts), "A").unwrap();
        let (qtype, back_opts, back_ans) = kind.to_legacy_fields();
        assert_eq!(qtype, "single");
        assert_eq!(back_ans, "A");
        assert_eq!(back_opts, Some(opts));
    }

    #[test]
    fn fill_blank_mismatch_returns_structured_error() {
        let err = QuestionKind::from_legacy("fill", "___ 和 ___", None, "只有一空").unwrap_err();
        assert_eq!(err.code(), ErrorCode::BlankCountMismatch);
        assert!(err.details().is_some());
    }

    #[test]
    fn duplicate_option_ids_are_rejected_and_multiple_answers_deduplicated() {
        let dup_opts = json!([
            { "id": "A", "text": "One" },
            { "id": "A", "text": "Two" }
        ]);
        let err = QuestionKind::from_legacy("single", "题干", Some(&dup_opts), "A").unwrap_err();
        assert_eq!(err.code(), ErrorCode::InvalidOptions);

        let opts = json!([
            { "id": "A", "text": "One" },
            { "id": "B", "text": "Two" }
        ]);
        let multi = QuestionKind::from_legacy("multiple", "题干", Some(&opts), "A|B|A").unwrap();
        assert_eq!(
            multi,
            QuestionKind::Multiple {
                options: vec![
                    QuestionOption {
                        id: "A".into(),
                        text: "One".into()
                    },
                    QuestionOption {
                        id: "B".into(),
                        text: "Two".into()
                    },
                ],
                answer_ids: vec!["A".into(), "B".into()],
            }
        );
    }

    #[test]
    fn boolean_accepts_zh_and_rejects_invalid() {
        assert_eq!(
            QuestionKind::from_legacy("boolean", "地球是圆的", None, "正确").unwrap(),
            QuestionKind::Boolean { answer: true }
        );
        assert_eq!(
            QuestionKind::from_legacy("boolean", "地球是平的", None, "yes")
                .unwrap_err()
                .code(),
            ErrorCode::InvalidAnswer
        );
    }

    proptest! {
        #[test]
        fn legacy_and_json_roundtrip_preserves_fill_blanks(
            a1 in "[a-zA-Z0-9]{1,12}",
            a2 in "[a-zA-Z0-9]{1,12}",
        ) {
            let stem = "第一空 ___ 与第二空 ___";
            let raw_answer = format!("{a1}|{a2}");
            let kind = QuestionKind::from_legacy("fill", stem, None, &raw_answer).unwrap();
            let serialized = serde_json::to_string(&kind).unwrap();
            let deserialized: QuestionKind = serde_json::from_str(&serialized).unwrap();
            prop_assert_eq!(&kind, &deserialized);

            let (qtype, opts, back_answer) = deserialized.to_legacy_fields();
            prop_assert_eq!(qtype, "fill");
            prop_assert!(opts.is_none());
            prop_assert_eq!(back_answer, raw_answer);
        }
    }
}
