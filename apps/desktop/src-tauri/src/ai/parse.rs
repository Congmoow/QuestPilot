//! AI 文本与图片 OCR 题目解析请求构造、JSON 提取与字段规范化。

use qp_domain::CreateQuestionInput;
use serde_json::{Value, json};

use crate::ai::chunking::split_markdown_into_chunks;
use crate::ai::prompts::{default_model, ocr_parse_system_prompt, parse_system_prompt};
use crate::ai::protocol::{
    MAX_OUTPUT_TOKENS, build_provider_request_with_provider, enrich_vision_error,
    normalize_image_payload, protocol_for_name, send_request, send_request_with_timeout,
};
use crate::ai::{
    AiConfig, AiImageInput, AiParseChunkError, AiParseChunkStats, AiParseResult, AiRequest,
};

const JSON_ERROR_PREVIEW_LENGTH: usize = 500;
const DEFAULT_MAX_CHARS_PER_CHUNK: usize = 3000;
const MAX_IMAGES_PER_OCR_CHUNK: usize = 3;
pub(crate) const OCR_TIMEOUT_SECS: u64 = 120;

pub fn build_parse_request(
    config: &AiConfig,
    content: &str,
    chunk_hint: Option<&str>,
) -> Result<AiRequest, String> {
    build_parse_request_with_provider(config, "", content, chunk_hint)
}

pub(crate) fn build_parse_request_with_provider(
    config: &AiConfig,
    configured_provider: &str,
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

    build_provider_request_with_provider(config, configured_provider, body, true)
}

pub fn build_ocr_parse_request(
    config: &AiConfig,
    images: &[AiImageInput],
    extra_text: Option<&str>,
    chunk_hint: Option<&str>,
) -> Result<AiRequest, String> {
    build_ocr_parse_request_with_provider(config, "", images, extra_text, chunk_hint)
}

pub(crate) fn build_ocr_parse_request_with_provider(
    config: &AiConfig,
    configured_provider: &str,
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

    build_provider_request_with_provider(config, configured_provider, body, true)
}

pub async fn parse_questions_with_ai(config: &AiConfig, content: &str) -> Result<Value, String> {
    parse_questions_with_ai_provider(config, "", content).await
}

pub async fn parse_questions_with_ai_provider(
    config: &AiConfig,
    configured_provider: &str,
    content: &str,
) -> Result<Value, String> {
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
        match build_parse_request_with_provider(
            config,
            configured_provider,
            chunk,
            Some(hint.as_str()),
        ) {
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

pub async fn parse_questions_from_images(
    config: &AiConfig,
    images: &[AiImageInput],
    extra_text: Option<&str>,
) -> Result<Value, String> {
    parse_questions_from_images_provider(config, "", images, extra_text).await
}

pub async fn parse_questions_from_images_provider(
    config: &AiConfig,
    configured_provider: &str,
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
        match build_ocr_parse_request_with_provider(
            config,
            configured_provider,
            batch,
            extra,
            hint.as_deref(),
        ) {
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

    let content = protocol_for_name(provider).extract_content(&response)?;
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

/// 将归一化后的 JSON 解析结果转换为强类型 `AiParseResult`，
/// 对单个格式不完整的题目条目安全跳过（与 `AppServices::extract_ai_response` 保持一致）。
pub fn parse_result_from_value(value: Value) -> AiParseResult {
    let questions = value
        .get("questions")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .cloned()
                .filter_map(|q| serde_json::from_value::<CreateQuestionInput>(q).ok())
                .collect()
        })
        .unwrap_or_default();
    let chunk_errors = value
        .get("chunkErrors")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .cloned()
                .filter_map(|e| serde_json::from_value::<AiParseChunkError>(e).ok())
                .collect()
        })
        .unwrap_or_default();
    let chunks = value
        .get("chunks")
        .cloned()
        .and_then(|c| serde_json::from_value::<AiParseChunkStats>(c).ok());

    AiParseResult {
        questions,
        chunk_errors,
        chunks,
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
        "fill" => format_fill_answer_value(answer),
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

fn format_fill_answer_value(answer: &Value) -> String {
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
