//! 供应商响应解包与模型文本中的 JSON 提取，不依赖导题或对话用例。

use serde_json::{Value, json};

use super::protocol::protocol_for_name;

const JSON_ERROR_PREVIEW_LENGTH: usize = 500;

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
