use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

const MAX_OUTPUT_TOKENS: u64 = 8192;
const JSON_ERROR_PREVIEW_LENGTH: usize = 500;
const DEFAULT_MAX_CHARS_PER_CHUNK: usize = 3000;
const MAX_IMAGES_PER_OCR_CHUNK: usize = 3;
const MAX_CHAT_FILE_CHARS: usize = 120_000;
const OCR_TIMEOUT_SECS: u64 = 120;

#[derive(Debug, Clone)]
pub struct AiConfig {
    pub api_key: String,
    pub api_url: String,
    pub model_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiFileAttachment {
    pub name: String,
    pub content: String,
    #[serde(default)]
    #[specta(optional)]
    pub size: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiMessage {
    pub role: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub images: Option<Vec<AiImageInput>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub files: Option<Vec<AiFileAttachment>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiImageInput {
    pub mime_type: String,
    pub data: String,
    #[serde(default)]
    #[specta(optional)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiGradeAnswerInput {
    /// 题型："fill" | "short"
    pub question_type: String,
    pub question_content: String,
    pub reference_answer: String,
    pub user_answer: String,
    #[serde(default)]
    #[specta(optional)]
    pub user_blanks: Option<Vec<String>>,
    #[serde(default)]
    #[specta(optional)]
    pub reference_blanks: Option<Vec<String>>,
    #[serde(default)]
    #[specta(optional)]
    pub analysis: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiGradeAnswerResult {
    pub is_correct: bool,
    pub score: u8,
    pub feedback: String,
    #[serde(default)]
    pub blank_results: Vec<bool>,
    #[serde(default)]
    pub matched_points: Vec<String>,
    #[serde(default)]
    pub missing_points: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct AiRequest {
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub body: Value,
    pub provider: String,
    pub expect_json: bool,
}

pub fn build_chat_request(
    config: &AiConfig,
    messages: Vec<AiMessage>,
    custom_prompt: Option<String>,
) -> Result<AiRequest, String> {
    build_chat_request_with_context(config, messages, custom_prompt, None)
}

pub fn compose_chat_system_prompt(
    model_id: &str,
    custom_prompt: Option<String>,
    study_context: Option<&str>,
) -> String {
    let model_name = default_model(model_id);
    let base_prompt = custom_prompt
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| {
            format!(
                "你是 {model_name} 大语言模型，是 QuestPilot 内置的智能学习助手，专门帮助用户结合本地题库与做题情况解答学习问题。\n\n请用简洁清晰的语言回答，必要时结合示例与错题规律给出具体建议。"
            )
        });
    match study_context.map(str::trim).filter(|s| !s.is_empty()) {
        Some(ctx) => format!("{base_prompt}\n\n{ctx}"),
        None => base_prompt,
    }
}

pub fn build_chat_request_with_context(
    config: &AiConfig,
    messages: Vec<AiMessage>,
    custom_prompt: Option<String>,
    study_context: Option<&str>,
) -> Result<AiRequest, String> {
    let model_name = default_model(config.model_id.as_str());
    let system_prompt =
        compose_chat_system_prompt(config.model_id.as_str(), custom_prompt, study_context);

    let mut final_messages = vec![json!({
        "role": "system",
        "content": system_prompt,
    })];
    for message in messages {
        let content_value = compose_chat_message_content(&message)?;
        final_messages.push(json!({
            "role": message.role,
            "content": content_value,
        }));
    }

    let body = json!({
        "model": model_name,
        "messages": final_messages,
        "temperature": 0.7,
        "max_tokens": MAX_OUTPUT_TOKENS,
    });

    build_provider_request(config, body, false)
}

pub fn build_parse_request(
    config: &AiConfig,
    content: &str,
    chunk_hint: Option<&str>,
) -> Result<AiRequest, String> {
    let system_prompt = parse_system_prompt();
    let hint = chunk_hint
        .filter(|value| !value.trim().is_empty())
        .map(|value| {
            format!("\n\n当前输入分块：{value}。请只解析本块中的题目，不要编造其他分块内容。")
        })
        .unwrap_or_default();
    let user_content = format!("请解析以下题目：{hint}\n\n{content}");
    let body = json!({
        "model": default_model(config.model_id.as_str()),
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_content }
        ],
        "temperature": 0.1,
        "max_tokens": MAX_OUTPUT_TOKENS,
    });

    build_provider_request(config, body, true)
}

pub fn build_ocr_parse_request(
    config: &AiConfig,
    images: &[AiImageInput],
    extra_text: Option<&str>,
    chunk_hint: Option<&str>,
) -> Result<AiRequest, String> {
    if images.is_empty() {
        return Err("请先上传至少一张题目图片".to_string());
    }

    let system_prompt = ocr_parse_system_prompt();
    let hint = chunk_hint
        .filter(|value| !value.trim().is_empty())
        .map(|value| format!("（当前分批：{value}）"))
        .unwrap_or_default();
    let mut instruction = format!(
        "请对以下图片进行高精度 OCR 文字与公式识别{hint}，并将识别出的所有题目严格按 JSON 格式输出。"
    );
    if let Some(extra) = extra_text.map(str::trim).filter(|s| !s.is_empty()) {
        instruction.push_str("\n\n用户补充说明或附带文本：\n");
        instruction.push_str(extra);
    }

    let mut content_parts = vec![json!({
        "type": "text",
        "text": instruction,
    })];

    for image in images {
        let (mime, b64) = normalize_image_payload(&image.mime_type, &image.data)?;
        content_parts.push(json!({
            "type": "image_url",
            "image_url": {
                "url": format!("data:{mime};base64,{b64}")
            }
        }));
    }

    let body = json!({
        "model": default_model(config.model_id.as_str()),
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": content_parts }
        ],
        "temperature": 0.1,
        "max_tokens": MAX_OUTPUT_TOKENS,
    });

    build_provider_request(config, body, true)
}

pub async fn parse_questions_from_images(
    config: &AiConfig,
    images: &[AiImageInput],
    extra_text: Option<&str>,
) -> Result<Value, String> {
    if images.is_empty() {
        return Err("请先上传至少一张题目图片".to_string());
    }

    let batches: Vec<&[AiImageInput]> = images.chunks(MAX_IMAGES_PER_OCR_CHUNK).collect();
    let total = batches.len();
    let mut questions = Vec::new();
    let mut chunk_errors = Vec::new();
    let mut success = 0usize;

    for (index, batch) in batches.iter().enumerate() {
        let hint = if total > 1 {
            Some(format!(
                "第 {}/{} 批，共 {} 张图",
                index + 1,
                total,
                batch.len()
            ))
        } else {
            None
        };
        let extra = if index == 0 { extra_text } else { None };
        match build_ocr_parse_request(config, batch, extra, hint.as_deref()) {
            Ok(request) => match send_request_with_timeout(&request, OCR_TIMEOUT_SECS).await {
                Ok(result) => {
                    if let Some(items) = result.get("questions").and_then(Value::as_array) {
                        questions.extend(items.iter().cloned());
                    }
                    success += 1;
                }
                Err(error) => {
                    chunk_errors.push(json!({
                        "chunkIndex": index,
                        "message": enrich_vision_error(&error),
                    }));
                }
            },
            Err(error) => {
                chunk_errors.push(json!({
                    "chunkIndex": index,
                    "message": error,
                }));
            }
        }
    }

    Ok(normalize_ai_parse_result(json!({
        "questions": questions,
        "chunkErrors": chunk_errors,
        "chunks": {
            "total": total,
            "success": success,
        }
    })))
}

pub async fn test_connection(config: &AiConfig) -> Result<Value, String> {
    let body = json!({
        "model": default_model(config.model_id.as_str()),
        "messages": [
            { "role": "user", "content": "你好" }
        ],
        "max_tokens": 32,
    });
    let request = build_provider_request(config, body, false)?;
    send_request_with_options(&request, 60, true).await
}

fn compose_chat_message_content(message: &AiMessage) -> Result<Value, String> {
    let mut text_parts = Vec::new();
    let trimmed = message.content.trim();
    if !trimmed.is_empty() {
        text_parts.push(trimmed.to_string());
    }

    if let Some(files) = &message.files {
        for file in files {
            let file_name = if file.name.trim().is_empty() {
                "未命名文件"
            } else {
                file.name.trim()
            };
            let raw = file.content.trim();
            let char_count = raw.chars().count();
            let snippet = if char_count > MAX_CHAT_FILE_CHARS {
                let prefix: String = raw.chars().take(MAX_CHAT_FILE_CHARS).collect();
                format!("{prefix}\n…（文件内容较长，已截断至前 {MAX_CHAT_FILE_CHARS} 字符）")
            } else {
                raw.to_string()
            };
            text_parts.push(format!("【附件文件：{file_name}】\n{snippet}"));
        }
    }

    let images = message.images.as_deref().unwrap_or(&[]);
    let mut combined_text = text_parts.join("\n\n");
    if combined_text.is_empty() {
        if !images.is_empty() {
            combined_text = "请结合我上传的图片内容进行分析与解答。".to_string();
        } else if message.files.as_ref().is_some_and(|f| !f.is_empty()) {
            combined_text = "请阅读我上传的文件内容并进行分析与解答。".to_string();
        }
    }

    if images.is_empty() {
        return Ok(Value::String(combined_text));
    }

    let mut content_parts = vec![json!({
        "type": "text",
        "text": combined_text,
    })];
    for image in images {
        let (mime, b64) = normalize_image_payload(&image.mime_type, &image.data)?;
        content_parts.push(json!({
            "type": "image_url",
            "image_url": {
                "url": format!("data:{mime};base64,{b64}")
            }
        }));
    }
    Ok(Value::Array(content_parts))
}

pub async fn chat_with_ai(
    config: &AiConfig,
    messages: Vec<AiMessage>,
    custom_prompt: Option<String>,
    study_context: Option<&str>,
) -> Result<Value, String> {
    if messages.is_empty() {
        return Err("请输入问题".to_string());
    }
    let has_images = messages
        .iter()
        .any(|m| m.images.as_ref().is_some_and(|imgs| !imgs.is_empty()));
    let request = build_chat_request_with_context(config, messages, custom_prompt, study_context)?;
    if has_images {
        send_request_with_timeout(&request, OCR_TIMEOUT_SECS)
            .await
            .map_err(|err| enrich_vision_error(&err))
    } else {
        send_request(&request).await
    }
}

pub fn build_grade_answer_request(
    config: &AiConfig,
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

    build_provider_request(config, body, true)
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

    let request = build_grade_answer_request(config, input)?;
    let raw = send_request(&request).await?;
    Ok(normalize_grade_answer_result(
        &raw,
        q_type.as_str(),
        expected_blank_count,
    ))
}

pub async fn parse_questions_with_ai(config: &AiConfig, content: &str) -> Result<Value, String> {
    let chunks = split_markdown_into_chunks(content, DEFAULT_MAX_CHARS_PER_CHUNK);
    if chunks.is_empty() {
        return Err("请输入要解析的题目内容".to_string());
    }

    let total = chunks.len();
    let mut questions = Vec::new();
    let mut chunk_errors = Vec::new();
    let mut success = 0usize;

    for (index, chunk) in chunks.iter().enumerate() {
        let hint = format!("第 {}/{} 块", index + 1, total);
        match build_parse_request(config, chunk, Some(hint.as_str())) {
            Ok(request) => match send_request(&request).await {
                Ok(result) => {
                    if let Some(items) = result.get("questions").and_then(Value::as_array) {
                        questions.extend(items.iter().cloned());
                    }
                    success += 1;
                }
                Err(error) => {
                    chunk_errors.push(json!({
                        "chunkIndex": index,
                        "message": error,
                    }));
                }
            },
            Err(error) => {
                chunk_errors.push(json!({
                    "chunkIndex": index,
                    "message": error,
                }));
            }
        }
    }

    Ok(normalize_ai_parse_result(json!({
        "questions": questions,
        "chunkErrors": chunk_errors,
        "chunks": {
            "total": total,
            "success": success,
        }
    })))
}

pub fn detect_provider(base_url: &str) -> &'static str {
    let host = Url::parse(base_url.trim())
        .ok()
        .and_then(|url| {
            url.host_str()
                .map(|h| h.trim_end_matches('.').to_ascii_lowercase())
        })
        .unwrap_or_default();
    if host == "anthropic.com" || host.ends_with(".anthropic.com") {
        "anthropic"
    } else if host == "generativelanguage.googleapis.com" {
        "gemini"
    } else {
        "openai"
    }
}

pub fn parse_api_response(
    response: Value,
    provider: &str,
    expect_json: bool,
) -> Result<Value, String> {
    if let Some(error) = response.get("error") {
        return Err(error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("API 调用失败")
            .to_string());
    }

    let content = extract_response_content(&response, provider)?;
    if !expect_json {
        return Ok(json!({
            "success": true,
            "message": content,
            "content": content,
        }));
    }

    parse_json_from_ai_content(content.as_str())
}

pub fn parse_json_from_ai_content(content: &str) -> Result<Value, String> {
    let candidates = extract_json_candidates(content);
    let mut last_error = None;

    for candidate in &candidates {
        match serde_json::from_str::<Value>(candidate) {
            Ok(value) => return Ok(value),
            Err(error) => last_error = Some(error.to_string()),
        }
    }

    if is_likely_truncated_json(content)
        || candidates
            .iter()
            .any(|candidate| is_likely_truncated_json(candidate))
    {
        return Err(format!(
            "AI 输出疑似被截断，请减少单次粘贴内容或提高 max_tokens。原始返回内容：{}",
            preview_content(content)
        ));
    }

    if let Some(error) = last_error {
        return Err(format!(
            "AI 返回非合法 JSON: {error}。原始返回内容：{}",
            preview_content(content)
        ));
    }

    Err(format!(
        "AI 返回非合法 JSON，未找到可解析的 JSON 内容。原始返回内容：{}",
        preview_content(content)
    ))
}

pub fn normalize_ai_parse_result(result: Value) -> Value {
    let questions = result
        .get("questions")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(normalize_ai_question)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let mut output = result;
    if let Some(object) = output.as_object_mut() {
        object.insert("questions".to_string(), Value::Array(questions));
    }
    output
}

pub fn split_markdown_into_chunks(content: &str, max_chars_per_chunk: usize) -> Vec<String> {
    let max_chars = max_chars_per_chunk.max(1);
    let text = content
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim()
        .to_string();
    if text.is_empty() {
        return Vec::new();
    }
    if text.chars().count() <= max_chars {
        return vec![text];
    }

    let boundaries = collect_boundaries(&text);
    let chars = text.chars().collect::<Vec<_>>();
    let mut chunks = Vec::new();
    let mut start = 0usize;

    while start < chars.len() {
        let remaining = chars.len() - start;
        if remaining <= max_chars {
            push_chunk(&mut chunks, chars[start..].iter().collect::<String>());
            break;
        }

        let limit = start + max_chars;
        let split_at = choose_boundary(&boundaries, start, limit).unwrap_or(limit);
        push_chunk(
            &mut chunks,
            chars[start..split_at].iter().collect::<String>(),
        );
        start = skip_leading_whitespace(&chars, split_at);
    }

    chunks
}

fn build_provider_request(
    config: &AiConfig,
    body: Value,
    expect_json: bool,
) -> Result<AiRequest, String> {
    if config.api_key.trim().is_empty() {
        return Err("请先配置 API Key".to_string());
    }

    let provider = detect_provider(config.api_url.as_str()).to_string();
    let (url, final_body, auth_header, auth_value) = match provider.as_str() {
        "anthropic" => (
            anthropic_messages_url(config.api_url.as_str())?,
            format_anthropic_body(body),
            "x-api-key".to_string(),
            config.api_key.clone(),
        ),
        "gemini" => (
            join_url(
                config.api_url.as_str(),
                format!(
                    "/v1beta/models/{}:generateContent",
                    default_model(config.model_id.as_str())
                )
                .as_str(),
            )?,
            format_gemini_body(body),
            "x-goog-api-key".to_string(),
            config.api_key.clone(),
        ),
        _ => (
            openai_chat_url(config.api_url.as_str())?,
            body,
            "Authorization".to_string(),
            format!("Bearer {}", config.api_key),
        ),
    };

    let mut headers = BTreeMap::new();
    headers.insert("Content-Type".to_string(), "application/json".to_string());
    headers.insert(auth_header, auth_value);
    if provider == "anthropic" {
        headers.insert("anthropic-version".to_string(), "2023-06-01".to_string());
    }

    Ok(AiRequest {
        url,
        headers,
        body: final_body,
        provider,
        expect_json,
    })
}

pub fn build_reqwest_headers(
    headers: &BTreeMap<String, String>,
) -> Result<reqwest::header::HeaderMap, String> {
    use reqwest::header::{CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};

    let mut map = HeaderMap::new();
    map.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

    for (key, value) in headers {
        let name = HeaderName::from_bytes(key.trim().as_bytes())
            .map_err(|error| format!("无效的请求头名称 {key}: {error}"))?;
        let val = HeaderValue::from_str(value.trim())
            .map_err(|error| format!("无效的请求头值 ({key}): {error}"))?;
        // 使用 insert 而非 append，确保 Content-Type 等请求头严格只出现一次，
        // 避免 Axum / DeepSeek / 严格网关因重复 Content-Type 报 415 拒绝请求。
        map.insert(name, val);
    }

    Ok(map)
}

async fn send_request(request: &AiRequest) -> Result<Value, String> {
    send_request_with_options(request, 60, false).await
}

fn format_http_error(
    status: reqwest::StatusCode,
    raw_text: &str,
    parsed_json: Option<&Value>,
    redact_body: bool,
) -> String {
    if let Some(data) = parsed_json
        && let Some(message) = data
            .get("error")
            .and_then(|error| {
                error
                    .get("message")
                    .or_else(|| error.as_str().map(|_| error))
            })
            .and_then(Value::as_str)
            .or_else(|| data.get("message").and_then(Value::as_str))
    {
        if redact_body {
            let clean: String = message
                .chars()
                .filter(|ch| !ch.is_control())
                .take(120)
                .collect();
            let clean = clean.trim();
            if !clean.is_empty() {
                return format!("API 请求失败（状态码 {status}）：{clean}");
            }
            return format!("API 请求失败，状态码：{status}");
        }
        return message.to_string();
    }

    if redact_body {
        return format!("API 请求失败（状态码 {status}）：上游返回非 JSON 响应（已隐藏响应正文）");
    }

    let snippet = raw_text.trim();
    if !snippet.is_empty() {
        let preview: String = snippet.chars().take(240).collect();
        return format!("API 请求失败（状态码 {status}）：{preview}");
    }
    format!("API 请求失败，状态码：{status}")
}

fn shared_ai_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: std::sync::OnceLock<Result<reqwest::Client, String>> =
        std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(25))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|error| format!("创建 AI 请求客户端失败: {error}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

async fn send_request_with_timeout(
    request: &AiRequest,
    timeout_secs: u64,
) -> Result<Value, String> {
    send_request_with_options(request, timeout_secs, false).await
}

async fn send_request_with_options(
    request: &AiRequest,
    timeout_secs: u64,
    redact_error_body: bool,
) -> Result<Value, String> {
    let client = shared_ai_client()?;
    let payload_bytes = serde_json::to_vec(&request.body)
        .map_err(|error| format!("序列化 AI 请求体失败: {error}"))?;
    let headers = build_reqwest_headers(&request.headers)?;

    let response = client
        .post(request.url.as_str())
        .timeout(Duration::from_secs(timeout_secs))
        .headers(headers)
        .body(payload_bytes)
        .send()
        .await
        .map_err(|error| format!("网络请求失败: {error}"))?;
    let status = response.status();
    let raw_text = response
        .text()
        .await
        .map_err(|error| format!("读取响应内容失败: {error}"))?;
    let parsed_json = serde_json::from_str::<Value>(&raw_text);

    if !status.is_success() {
        return Err(format_http_error(
            status,
            &raw_text,
            parsed_json.as_ref().ok(),
            redact_error_body,
        ));
    }

    let data = parsed_json.map_err(|error| format!("解析响应失败: {error}"))?;
    parse_api_response(data, request.provider.as_str(), request.expect_json)
}

fn ends_with_api_version_segment(trimmed: &str) -> bool {
    let Some(last) = trimmed.rsplit('/').next() else {
        return false;
    };
    let mut chars = last.chars();
    matches!(chars.next(), Some('v' | 'V'))
        && chars.clone().next().is_some()
        && chars.all(|ch| ch.is_ascii_digit())
}

fn openai_chat_url(base_url: &str) -> Result<String, String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/chat/completions") {
        validate_url(trimmed)
    } else if ends_with_api_version_segment(trimmed) {
        join_url(trimmed, "/chat/completions")
    } else {
        join_url(trimmed, "/v1/chat/completions")
    }
}

fn anthropic_messages_url(base_url: &str) -> Result<String, String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/messages") {
        validate_url(trimmed)
    } else if ends_with_api_version_segment(trimmed) {
        join_url(trimmed, "/messages")
    } else {
        join_url(trimmed, "/v1/messages")
    }
}

fn join_url(base_url: &str, path: &str) -> Result<String, String> {
    let full = format!("{}{}", base_url.trim().trim_end_matches('/'), path);
    validate_url(full.as_str())
}

fn validate_url(value: &str) -> Result<String, String> {
    let parsed = Url::parse(value).map_err(|_| format!("无效的 API URL: {value}"))?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err(format!("无效的 API URL（仅支持 HTTP/HTTPS）: {value}"));
    }
    Ok(value.to_string())
}

fn format_anthropic_body(body: Value) -> Value {
    let messages = body
        .get("messages")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let system = messages
        .iter()
        .find(|message| message.get("role").and_then(Value::as_str) == Some("system"))
        .and_then(|message| message.get("content").and_then(Value::as_str))
        .unwrap_or_default()
        .to_string();
    let filtered = messages
        .into_iter()
        .filter(|message| message.get("role").and_then(Value::as_str) != Some("system"))
        .map(|message| {
            let role = if message.get("role").and_then(Value::as_str) == Some("assistant") {
                "assistant"
            } else {
                "user"
            };
            let content = convert_content_for_anthropic(message.get("content"));
            json!({
                "role": role,
                "content": content,
            })
        })
        .collect::<Vec<_>>();

    json!({
        "model": body.get("model").cloned().unwrap_or_else(|| json!("minimax-m2")),
        "max_tokens": body.get("max_tokens").cloned().unwrap_or_else(|| json!(MAX_OUTPUT_TOKENS)),
        "messages": filtered,
        "system": system,
    })
}

fn format_gemini_body(body: Value) -> Value {
    let messages = body
        .get("messages")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let system = messages
        .iter()
        .find(|message| message.get("role").and_then(Value::as_str) == Some("system"))
        .and_then(|message| message.get("content").and_then(Value::as_str))
        .map(str::to_string);
    let contents = messages
        .into_iter()
        .filter(|message| message.get("role").and_then(Value::as_str) != Some("system"))
        .map(|message| {
            let role = if message.get("role").and_then(Value::as_str) == Some("assistant") {
                "model"
            } else {
                "user"
            };
            let parts = convert_content_for_gemini(message.get("content"));
            json!({
                "role": role,
                "parts": parts,
            })
        })
        .collect::<Vec<_>>();
    let mut result = json!({
        "contents": contents,
        "generationConfig": {
            "maxOutputTokens": body.get("max_tokens").cloned().unwrap_or_else(|| json!(MAX_OUTPUT_TOKENS)),
            "temperature": body.get("temperature").cloned().unwrap_or_else(|| json!(0.7)),
        }
    });

    if let Some(system) = system {
        result["systemInstruction"] = json!({
            "parts": [{ "text": system }]
        });
    }

    result
}

fn parse_data_url(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("data:")?;
    let (meta, b64) = rest.split_once(";base64,")?;
    let mime = meta.trim();
    let data = b64.trim();
    if mime.is_empty() || data.is_empty() {
        return None;
    }
    Some((mime.to_string(), data.to_string()))
}

fn normalize_image_payload(mime_type: &str, raw_data: &str) -> Result<(String, String), String> {
    let trimmed = raw_data.trim();
    if let Some((parsed_mime, b64)) = parse_data_url(trimmed) {
        return Ok((parsed_mime, b64));
    }
    if trimmed.is_empty() {
        return Err("图片数据为空".to_string());
    }
    let clean_mime = mime_type.trim();
    let final_mime = if clean_mime.starts_with("image/") {
        clean_mime.to_string()
    } else {
        "image/png".to_string()
    };
    Ok((final_mime, trimmed.to_string()))
}

fn convert_content_for_anthropic(content: Option<&Value>) -> Value {
    if let Some(parts) = content.and_then(Value::as_array) {
        let mapped: Vec<Value> = parts
            .iter()
            .filter_map(|part| {
                let kind = part.get("type").and_then(Value::as_str).unwrap_or_default();
                if kind == "text" {
                    let text = part.get("text").and_then(Value::as_str).unwrap_or_default();
                    return Some(json!({ "type": "text", "text": text }));
                }
                if kind == "image_url" {
                    let url = part
                        .get("image_url")
                        .and_then(|v| v.get("url"))
                        .and_then(Value::as_str)?;
                    let (mime, b64) = parse_data_url(url)?;
                    return Some(json!({
                        "type": "image",
                        "source": {
                            "type": "base64",
                            "media_type": mime,
                            "data": b64,
                        }
                    }));
                }
                None
            })
            .collect();
        return Value::Array(mapped);
    }
    json!(content.and_then(Value::as_str).unwrap_or_default())
}

fn convert_content_for_gemini(content: Option<&Value>) -> Vec<Value> {
    if let Some(parts) = content.and_then(Value::as_array) {
        return parts
            .iter()
            .filter_map(|part| {
                let kind = part.get("type").and_then(Value::as_str).unwrap_or_default();
                if kind == "text" {
                    let text = part.get("text").and_then(Value::as_str).unwrap_or_default();
                    return Some(json!({ "text": text }));
                }
                if kind == "image_url" {
                    let url = part
                        .get("image_url")
                        .and_then(|v| v.get("url"))
                        .and_then(Value::as_str)?;
                    let (mime, b64) = parse_data_url(url)?;
                    return Some(json!({
                        "inline_data": {
                            "mime_type": mime,
                            "data": b64,
                        }
                    }));
                }
                None
            })
            .collect();
    }
    vec![json!({
        "text": content.and_then(Value::as_str).unwrap_or_default()
    })]
}

fn enrich_vision_error(raw: &str) -> String {
    let lower = raw.to_lowercase();
    if lower.contains("image")
        || lower.contains("vision")
        || lower.contains("multimodal")
        || lower.contains("unsupported")
    {
        format!(
            "{raw}\n提示：请确认当前配置的模型支持图片视觉识别（如 GPT-4o、Claude 3.5/4、Gemini 2.0/2.5 或 Qwen-VL / GLM-4V）。"
        )
    } else {
        raw.to_string()
    }
}

fn extract_response_content(response: &Value, provider: &str) -> Result<String, String> {
    match provider {
        "anthropic" => response
            .get("content")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .and_then(|item| item.get("text"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "Claude API 返回格式异常".to_string()),
        "gemini" => response
            .get("candidates")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .and_then(|item| item.get("content"))
            .and_then(|content| content.get("parts"))
            .and_then(Value::as_array)
            .and_then(|parts| parts.first())
            .and_then(|part| part.get("text"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| "Gemini API 返回格式异常".to_string()),
        _ => response
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .and_then(|item| item.get("message"))
            .and_then(|message| {
                message
                    .get("content")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .or_else(|| message.get("reasoning_content").and_then(Value::as_str))
                    .or_else(|| message.get("content").and_then(Value::as_str))
            })
            .map(str::to_string)
            .ok_or_else(|| "API 返回格式异常".to_string()),
    }
}

fn extract_json_candidates(content: &str) -> Vec<String> {
    let mut candidates = Vec::new();
    if let Some(fenced) = extract_json_fence(content) {
        candidates.push(fenced);
    }

    if let (Some(first), Some(last)) = (content.find('{'), content.rfind('}'))
        && last > first
    {
        let braced = content[first..=last].trim().to_string();
        if !braced.is_empty() && !candidates.contains(&braced) {
            candidates.push(braced);
        }
    }

    let trimmed = content.trim().to_string();
    if !trimmed.is_empty() && !candidates.contains(&trimmed) {
        candidates.push(trimmed);
    }

    candidates
}

fn extract_json_fence(content: &str) -> Option<String> {
    let marker = content
        .find("```json")
        .or_else(|| content.find("```JSON"))?;
    let after_marker = &content[marker..];
    let first_newline = after_marker.find('\n')?;
    let body_start = marker + first_newline + 1;
    let body = &content[body_start..];
    let end = body.rfind("```")?;
    let fenced = body[..end].trim().to_string();
    if fenced.is_empty() {
        None
    } else {
        Some(fenced)
    }
}

fn is_likely_truncated_json(content: &str) -> bool {
    let value = content.trim();
    if value.is_empty() {
        return false;
    }
    value.ends_with(',') || has_unclosed_json_string(value)
}

fn has_unclosed_json_string(value: &str) -> bool {
    let mut in_string = false;
    let mut escaped = false;

    for char in value.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if char == '\\' {
            escaped = true;
            continue;
        }
        if char == '"' {
            in_string = !in_string;
        }
    }

    in_string
}

fn preview_content(content: &str) -> String {
    content
        .trim()
        .chars()
        .take(JSON_ERROR_PREVIEW_LENGTH)
        .collect()
}

fn normalize_ai_question(question: &Value) -> Option<Value> {
    let object = question.as_object()?;
    let mut normalized = object.clone();
    let question_type = normalize_ai_type(
        object
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    );
    normalized.insert("type".to_string(), Value::String(question_type.clone()));

    let options = object.get("options").cloned().unwrap_or(Value::Null);
    if matches!(question_type.as_str(), "single" | "multiple") {
        normalized.insert("options".to_string(), normalize_ai_options(options.clone()));
    }

    let answer = object.get("answer").cloned().unwrap_or(Value::Null);
    let option_ids = normalized
        .get("options")
        .and_then(Value::as_array)
        .map(|items| option_ids(items.as_slice()))
        .unwrap_or_default();
    normalized.insert(
        "answer".to_string(),
        Value::String(normalize_ai_answer(
            question_type.as_str(),
            &answer,
            &option_ids,
        )),
    );

    Some(Value::Object(normalized))
}

fn normalize_ai_type(value: &str) -> String {
    match value.trim() {
        "单选题" | "单选" | "single" => "single",
        "多选题" | "多选" | "multiple" => "multiple",
        "判断题" | "判断" | "boolean" => "boolean",
        "填空题" | "填空" | "fill" => "fill",
        "简答题" | "简答" | "short" => "short",
        other => other,
    }
    .to_string()
}

fn normalize_ai_options(options: Value) -> Value {
    let Some(items) = options.as_array() else {
        return options;
    };

    Value::Array(
        items
            .iter()
            .enumerate()
            .filter_map(normalize_ai_option)
            .collect(),
    )
}

fn normalize_ai_option((index, option): (usize, &Value)) -> Option<Value> {
    let fallback_id = ((b'A' + index as u8) as char).to_string();
    if let Some(raw) = option
        .as_str()
        .or_else(|| option.as_i64().map(|_| "").filter(|_| false))
    {
        let value = raw.trim();
        if value.is_empty() {
            return None;
        }
        if let Some((id, text)) = split_option_text(value) {
            return Some(json!({ "id": id, "text": text }));
        }
        return Some(json!({ "id": fallback_id, "text": value }));
    }

    if let Some(number) = option.as_i64() {
        return Some(json!({ "id": fallback_id, "text": number.to_string() }));
    }

    let object = option.as_object()?;
    let id = object
        .get("id")
        .and_then(Value::as_str)
        .and_then(extract_option_letter)
        .unwrap_or(fallback_id);
    let text = object
        .get("text")
        .or_else(|| object.get("content"))
        .or_else(|| object.get("label"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();
    Some(json!({ "id": id, "text": text }))
}

fn split_option_text(value: &str) -> Option<(String, String)> {
    let mut chars = value.chars();
    let first = chars.next()?.to_ascii_uppercase();
    if !first.is_ascii_alphabetic() {
        return None;
    }
    let rest = chars.as_str().trim_start();
    let separators = ['.', '、', '．', ':', '：', ')'];
    if separators
        .iter()
        .any(|separator| rest.starts_with(*separator))
    {
        let text = rest[1..].trim().to_string();
        return Some((first.to_string(), text));
    }
    None
}

fn normalize_ai_answer(question_type: &str, answer: &Value, option_ids: &[String]) -> String {
    match question_type {
        "single" => normalize_single_answer(answer, option_ids),
        "multiple" => normalize_multiple_answer(answer, option_ids),
        "boolean" => normalize_boolean_answer(answer),
        "fill" => normalize_fill_answer(answer),
        _ => value_to_string(answer),
    }
}

fn normalize_single_answer(answer: &Value, option_ids: &[String]) -> String {
    let value = value_to_string(answer);
    if value.trim().is_empty() {
        return value;
    }
    extract_option_letter_with_allowed(value.as_str(), option_ids)
        .unwrap_or_else(|| value.to_uppercase())
}

fn normalize_multiple_answer(answer: &Value, option_ids: &[String]) -> String {
    let parts = if let Some(items) = answer.as_array() {
        items.iter().map(value_to_string).collect::<Vec<_>>()
    } else {
        split_answer_parts(value_to_string(answer).as_str())
    };
    let mut letters = Vec::new();

    for part in parts {
        let value = part.trim();
        if value.is_empty() {
            continue;
        }
        let compact = value.to_ascii_uppercase();
        if compact.chars().all(|char| char.is_ascii_alphabetic()) && compact.len() > 1 {
            for char in compact.chars() {
                let id = char.to_string();
                if option_ids.is_empty() || option_ids.contains(&id) {
                    letters.push(id);
                }
            }
            continue;
        }
        if let Some(letter) = extract_option_letter_with_allowed(value, option_ids) {
            letters.push(letter);
        }
    }

    let mut seen = Vec::<String>::new();
    letters
        .into_iter()
        .filter(|letter| {
            if seen.contains(letter) {
                false
            } else {
                seen.push(letter.clone());
                true
            }
        })
        .collect::<Vec<_>>()
        .join("|")
}

fn normalize_boolean_answer(answer: &Value) -> String {
    if answer.as_bool() == Some(true) {
        return "正确".to_string();
    }
    if answer.as_bool() == Some(false) {
        return "错误".to_string();
    }

    let value = value_to_string(answer);
    let lower = value.to_lowercase();
    if ["正确", "对", "是", "√", "true", "t", "yes", "y", "1"].contains(&value.as_str())
        || ["true", "t", "yes", "y", "1"].contains(&lower.as_str())
    {
        return "正确".to_string();
    }
    if ["错误", "错", "否", "×", "false", "f", "no", "n", "0"].contains(&value.as_str())
        || ["false", "f", "no", "n", "0"].contains(&lower.as_str())
    {
        return "错误".to_string();
    }
    value
}

fn normalize_fill_answer(answer: &Value) -> String {
    if let Some(items) = answer.as_array() {
        return items
            .iter()
            .map(value_to_string)
            .map(|value| value.trim().to_string())
            .collect::<Vec<_>>()
            .join("|");
    }
    value_to_string(answer)
}

fn split_answer_parts(value: &str) -> Vec<String> {
    value
        .replace(['，', ',', '、', ';', '；', ' '], "|")
        .split('|')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

fn option_ids(options: &[Value]) -> Vec<String> {
    options
        .iter()
        .filter_map(|option| option.get("id").and_then(Value::as_str))
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_ascii_uppercase)
        .collect()
}

fn extract_option_letter(value: &str) -> Option<String> {
    extract_option_letter_with_allowed(value, &[])
}

fn extract_option_letter_with_allowed(value: &str, allowed_ids: &[String]) -> Option<String> {
    let trimmed = value.trim().to_ascii_uppercase();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.len() == 1
        && trimmed.chars().all(|char| char.is_ascii_alphabetic())
        && (allowed_ids.is_empty() || allowed_ids.contains(&trimmed))
    {
        return Some(trimmed);
    }

    let first = trimmed.chars().next()?;
    if first.is_ascii_alphabetic() {
        let id = first.to_string();
        if allowed_ids.is_empty() || allowed_ids.contains(&id) {
            return Some(id);
        }
    }

    for id in allowed_ids {
        if trimmed.contains(id) {
            return Some(id.clone());
        }
    }

    None
}

fn value_to_string(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.trim().to_string();
    }
    if let Some(boolean) = value.as_bool() {
        return boolean.to_string();
    }
    if let Some(number) = value.as_i64() {
        return number.to_string();
    }
    if value.is_null() {
        return String::new();
    }
    value.to_string()
}

fn collect_boundaries(text: &str) -> Vec<(usize, u8)> {
    let mut boundaries = Vec::new();
    let mut offset = 0usize;
    let lines = text.lines().collect::<Vec<_>>();

    for (index, line) in lines.iter().enumerate() {
        if is_top_heading(line) {
            boundaries.push((offset, 1));
        }
        if is_question_line(line) {
            boundaries.push((offset, 2));
            if index > 0 && lines[index - 1].trim().is_empty() {
                let blank_start = offset.saturating_sub(lines[index - 1].chars().count() + 1);
                boundaries.push((blank_start, 3));
            }
        }
        offset += line.chars().count() + 1;
    }

    boundaries
        .into_iter()
        .filter(|(position, _)| *position > 0)
        .collect()
}

fn choose_boundary(boundaries: &[(usize, u8)], start: usize, limit: usize) -> Option<usize> {
    let mut candidates = boundaries
        .iter()
        .copied()
        .filter(|(position, _)| *position > start && *position <= limit)
        .collect::<Vec<_>>();
    candidates.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)));
    candidates.first().map(|(position, _)| *position)
}

fn push_chunk(chunks: &mut Vec<String>, chunk: String) {
    let value = chunk.trim().to_string();
    if !value.is_empty() {
        chunks.push(value);
    }
}

fn skip_leading_whitespace(chars: &[char], mut index: usize) -> usize {
    while index < chars.len() && chars[index].is_whitespace() {
        index += 1;
    }
    index
}

fn is_top_heading(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("# ") || trimmed.starts_with("## ")
}

fn is_question_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with('q')
        || lower.starts_with('第')
        || lower.starts_with('【')
        || lower.starts_with('(')
        || lower.starts_with('（')
        || trimmed.chars().next().is_some_and(|ch| ch.is_ascii_digit())
}

pub fn default_model(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        "minimax-m2".to_string()
    } else {
        trimmed.to_string()
    }
}

fn parse_system_prompt() -> &'static str {
    r#"你是一个专业的题目解析助手。用户会给你一段包含多道题目的文本，你需要将其解析为结构化的 JSON 格式。

请严格按照以下 JSON 格式输出，不要输出任何其他内容：
{
  "questions": [
    {
      "type": "single|multiple|boolean|fill|short",
      "content": "题干内容",
      "options": [
        {"id": "A", "text": "选项A内容"},
        {"id": "B", "text": "选项B内容"}
      ],
      "answer": "答案",
      "analysis": "解析（如果有）"
    }
  ]
}

题型说明：
- single: 单选题，answer 为单个选项如 "A"
- multiple: 多选题，answer 为多个选项用|分隔如 "A|B|C"
- boolean: 判断题，answer 为 "正确" 或 "错误"，不需要 options
- fill: 填空题，题干中用 ___、_、＿＿、（ ）或( ) 表示空，answer 为答案用|分隔（多个空时），不需要 options
- short: 简答题，answer 为参考答案，不需要 options

注意事项：
1. 选择题必须有 options 数组
2. 判断题、填空题、简答题不需要 options
3. 不确定题型时优先保留题干并按 short 输出，answer 可为空字符串
4. 只输出 JSON，不要有任何解释文字"#
}

fn ocr_parse_system_prompt() -> String {
    format!(
        "{}\n\n图片 OCR 专项识别要求：\n\
        1. 逐字精准 OCR 识别图片中的印刷体与清晰手写体题目、选项、答案与解析，保留原始题干语义。\n\
        2. 数学公式、分式、根号、上下标、矩阵与希腊字母统一转为标准 LaTeX 语法（行内用 $...$，独立公式用 $$...$$）。\n\
        3. 自动忽略试卷页眉页脚、水印、边角遮挡与无关草稿涂鸦；若图片中已标出标准答案或红笔批改答案则准确提取，未标明答案时可结合学科知识给出准确参考答案并在解析中说明。\n\
        4. 多张图片按顺序提取全部题目并合并到同一个 questions 数组中。",
        parse_system_prompt()
    )
}

fn grade_answer_system_prompt() -> &'static str {
    r#"你是 QuestPilot 的专业智能阅卷老师，负责对「填空题」和「简答题」进行公平、客观的语义判卷。

核心判分原则：
1. 按语义与核心知识点判分，严禁因为无关格式判错：
   - 忽略多余空格、换行、全角/半角差异、中英文标点差异、英文字母大小写差异（区分大小写的特定专有代码标识符除外）。
   - 认可常见同义表达、中英文全称与标准缩写等价（如 TCP 与 传输控制协议、FIFO 与 先进先出、二分查找 与 折半查找）、合理语序调整以及等价数学/数值写法（如 0.5 与 1/2）。
2. 填空题（fill）：
   - 逐空判断用户作答是否与参考答案语义等价，返回与总空数严格等长的 blankResults 布尔数组。
   - 只有所有空都语义正确时 isCorrect 才为 true；score 按正确空数比例计算（0-100）。
   - 若用户该空留空、答非所问或概念相反，该空必须判 false。
3. 简答题（short）：
   - 结合题干、参考答案与解析提炼核心得分要点；只要用户抓住了主要结论与关键要点（即便措辞精简或表述方式不同），应给予合理高分，score >= 60 且无原则性概念错误时 isCorrect 为 true。
   - 若遗漏核心要点、结论错误或答非所问，isCorrect 为 false，并在 missingPoints 中简明列出缺失要点，matchedPoints 列出答对要点（每条不超过 24 字，最多各 4 条）。
4. 点评 feedback 用 1-2 句简洁、鼓励且直击要害的中文说明判定理由。

请严格只输出以下 JSON 对象，不要输出任何额外说明或 Markdown 以外的文字：
{
  "isCorrect": true,
  "score": 95,
  "feedback": "核心概念准确，仅标点/措辞与参考答案略有差异，判定为正确。",
  "blankResults": [],
  "matchedPoints": ["要点1"],
  "missingPoints": []
}"#
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_http_error_redacts_non_json_and_sanitizes_json_for_test_connection() {
        let secret_html = "<html><title>Internal Admin Token: sk-internal-123</title></html>";
        let redacted = format_http_error(
            reqwest::StatusCode::INTERNAL_SERVER_ERROR,
            secret_html,
            None,
            true,
        );
        assert!(!redacted.contains("sk-internal-123"));
        assert!(!redacted.contains("<html>"));
        assert!(redacted.contains("500"));

        let unredacted = format_http_error(
            reqwest::StatusCode::INTERNAL_SERVER_ERROR,
            secret_html,
            None,
            false,
        );
        assert!(unredacted.contains("sk-internal-123"));

        let long_msg = format!("bad\n\r\t{}", "x".repeat(200));
        let json_err = json!({ "error": { "message": long_msg } });
        let sanitized = format_http_error(
            reqwest::StatusCode::UNAUTHORIZED,
            "",
            Some(&json_err),
            true,
        );
        assert!(!sanitized.contains('\n'));
        assert!(!sanitized.contains('\r'));
        assert!(sanitized.contains("401"));
        assert!(sanitized.chars().count() < 160);
    }
}
