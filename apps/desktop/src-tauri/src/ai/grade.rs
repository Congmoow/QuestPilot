//! AI 主观题（填空/简答）语义判卷请求构造与结果规范化。

use serde_json::{Value, json};

use crate::ai::prompts::{default_model, grade_answer_system_prompt};
use crate::ai::protocol::build_provider_request_with_provider;
use crate::ai::transport::send_request;
use crate::ai::{AiConfig, AiGradeAnswerInput, AiGradeAnswerResult, AiRequest};

pub fn build_grade_answer_request(
    config: &AiConfig,
    input: &AiGradeAnswerInput,
) -> Result<AiRequest, String> {
    build_grade_answer_request_with_provider(config, "", input)
}

pub(crate) fn build_grade_answer_request_with_provider(
    config: &AiConfig,
    configured_provider: &str,
    input: &AiGradeAnswerInput,
) -> Result<AiRequest, String> {
    let q_type = input.question_type.trim().to_ascii_lowercase();
    if q_type != "fill" && q_type != "short" {
        return Err("AI 判卷仅支持填空题（fill）和简答题（short）".to_string());
    }

    let user_payload = if q_type == "fill" {
        let ref_blanks = input
            .reference_blanks
            .clone()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| {
                input
                    .reference_answer
                    .split('|')
                    .map(|s| s.trim().to_string())
                    .collect()
            });
        let user_blanks = input
            .user_blanks
            .clone()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| {
                input
                    .user_answer
                    .split('|')
                    .map(|s| s.trim().to_string())
                    .collect()
            });

        let blank_lines = ref_blanks
            .iter()
            .enumerate()
            .map(|(idx, expected)| {
                let actual = user_blanks.get(idx).map(String::as_str).unwrap_or("");
                format!(
                    "- 第 {} 空：参考答案「{}」｜用户作答「{}」",
                    idx + 1,
                    expected,
                    actual
                )
            })
            .collect::<Vec<_>>()
            .join("\n");

        let mut text = format!(
            "题型：填空题（共 {} 空）\n题干：{}\n\n逐空对比：\n{}",
            ref_blanks.len().max(1),
            input.question_content.trim(),
            blank_lines
        );
        if let Some(analysis) = input
            .analysis
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            text.push_str("\n\n题目解析：");
            text.push_str(analysis);
        }
        text
    } else {
        let ref_ans = input.reference_answer.trim();
        let ref_display = if ref_ans.is_empty() {
            "（题库未提供参考答案，请结合题干与学科知识客观评判）"
        } else {
            ref_ans
        };
        let mut text = format!(
            "题型：简答题\n题干：{}\n\n参考答案：{}\n\n用户作答：{}",
            input.question_content.trim(),
            ref_display,
            input.user_answer.trim()
        );
        if let Some(analysis) = input
            .analysis
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            text.push_str("\n\n题目解析：");
            text.push_str(analysis);
        }
        text
    };

    let body = json!({
        "model": default_model(config.model_id.as_str()),
        "messages": [
            { "role": "system", "content": grade_answer_system_prompt() },
            { "role": "user", "content": user_payload }
        ],
        "temperature": 0.1,
        "max_tokens": 1024,
    });

    build_provider_request_with_provider(config, configured_provider, body, true)
}

pub fn normalize_grade_answer_result(
    raw: &Value,
    question_type: &str,
    expected_blank_count: usize,
) -> AiGradeAnswerResult {
    let q_type = question_type.trim().to_ascii_lowercase();
    let mut blank_results = raw
        .get("blankResults")
        .or_else(|| raw.get("blank_results"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|v| {
                    v.as_bool().unwrap_or_else(|| {
                        v.as_str()
                            .map(|s| {
                                matches!(
                                    s.trim().to_ascii_lowercase().as_str(),
                                    "true" | "1" | "对" | "正确"
                                )
                            })
                            .unwrap_or(false)
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let raw_score = raw
        .get("score")
        .and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_f64().map(|f| f.round().clamp(0.0, 100.0) as u64))
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
        })
        .map(|n| n.min(100) as u8);

    let raw_is_correct = raw
        .get("isCorrect")
        .or_else(|| raw.get("is_correct"))
        .or_else(|| raw.get("correct"))
        .and_then(|v| {
            v.as_bool().or_else(|| {
                v.as_str().map(|s| {
                    matches!(
                        s.trim().to_ascii_lowercase().as_str(),
                        "true" | "yes" | "1" | "正确" | "对"
                    )
                })
            })
        });

    let (is_correct, score) = if q_type == "fill" && expected_blank_count > 0 {
        if blank_results.is_empty() {
            let fallback_ok = raw_is_correct.unwrap_or_else(|| raw_score.unwrap_or(0) >= 60);
            blank_results = vec![fallback_ok; expected_blank_count];
        } else {
            blank_results.truncate(expected_blank_count);
            while blank_results.len() < expected_blank_count {
                blank_results.push(false);
            }
        }
        let correct_blanks = blank_results.iter().filter(|ok| **ok).count();
        let all_ok = correct_blanks == expected_blank_count;
        let computed_score = ((correct_blanks * 100) / expected_blank_count) as u8;
        (all_ok, raw_score.unwrap_or(computed_score))
    } else {
        blank_results.clear();
        let final_score = raw_score.unwrap_or_else(|| {
            if raw_is_correct.unwrap_or(false) {
                100
            } else {
                0
            }
        });
        let final_ok = raw_is_correct.unwrap_or(final_score >= 60);
        (final_ok, final_score)
    };

    let feedback = raw
        .get("feedback")
        .or_else(|| raw.get("reason"))
        .or_else(|| raw.get("comment"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if is_correct {
                "语义与参考答案核心要点一致，判定为正确。".to_string()
            } else {
                "作答与参考答案存在偏差或遗漏核心要点，建议对照参考答案巩固。".to_string()
            }
        });

    let extract_points = |primary: &str, secondary: &str| -> Vec<String> {
        raw.get(primary)
            .or_else(|| raw.get(secondary))
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };

    AiGradeAnswerResult {
        is_correct,
        score,
        feedback,
        blank_results,
        matched_points: extract_points("matchedPoints", "matched_points"),
        missing_points: extract_points("missingPoints", "missing_points"),
    }
}

pub async fn grade_answer_with_ai(
    config: &AiConfig,
    input: &AiGradeAnswerInput,
) -> Result<AiGradeAnswerResult, String> {
    grade_answer_with_ai_provider(config, "", input).await
}

pub async fn grade_answer_with_ai_provider(
    config: &AiConfig,
    configured_provider: &str,
    input: &AiGradeAnswerInput,
) -> Result<AiGradeAnswerResult, String> {
    let q_type = input.question_type.trim().to_ascii_lowercase();
    if q_type == "short" && input.user_answer.trim().is_empty() {
        return Ok(AiGradeAnswerResult {
            is_correct: false,
            score: 0,
            feedback: "未填写作答内容，建议先尝试梳理要点再对照参考答案。".to_string(),
            blank_results: Vec::new(),
            matched_points: Vec::new(),
            missing_points: Vec::new(),
        });
    }

    let expected_blank_count = if q_type == "fill" {
        input
            .reference_blanks
            .as_ref()
            .filter(|v| !v.is_empty())
            .map(Vec::len)
            .unwrap_or_else(|| input.reference_answer.split('|').count().max(1))
    } else {
        0
    };

    let request = build_grade_answer_request_with_provider(config, configured_provider, input)?;
    let raw = send_request(&request).await?;
    Ok(normalize_grade_answer_result(
        &raw,
        q_type.as_str(),
        expected_blank_count,
    ))
}
