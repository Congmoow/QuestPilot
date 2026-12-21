use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

use qp_domain::{AppError, ErrorCode};
use reqwest::header::{ACCEPT, ACCEPT_LANGUAGE, COOKIE, REFERER, USER_AGENT};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::WebviewWindow;
use url::Url;

use super::web_collector::{
    COLLECTOR_USER_AGENT, ScriptImageItem, WebCollectorRawOption, WebCollectorRawQuestion,
    validate_collector_url,
};

pub const DEFAULT_PTA_URL: &str = "https://pintia.cn/problem-sets/dashboard";
const PTA_ORIGIN: &str = "https://pintia.cn";
const CONNECT_TIMEOUT_SECS: u64 = 15;
const REQUEST_TIMEOUT_SECS: u64 = 20;
const PAGE_LIMIT: u32 = 100;
const MAX_PAGES_PER_TYPE: u32 = 20;
const MAX_TOTAL_PROBLEMS: usize = 500;
const MAX_PROGRAMMING_DETAILS: usize = 80;
const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

const KNOWN_PTA_TYPES: &[&str] = &[
    "TRUE_OR_FALSE",
    "MULTIPLE_CHOICE",
    "MULTIPLE_CHOICE_MORE_THAN_ONE_ANSWER",
    "FILL_IN_THE_BLANK",
    "FILL_IN_THE_BLANKS",
    "PROGRAMMING",
    "FUNCTION",
    "CODE_COMPLETION",
    "SUBJECTIVE",
];

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PtaProblemSetSummary {
    pub id: String,
    pub name: String,
    pub problem_set_type: String,
    pub status: String,
}

pub(super) struct PtaExtractOutput {
    pub title: String,
    pub questions: Vec<WebCollectorRawQuestion>,
    pub images: Vec<ScriptImageItem>,
    pub raw_page_text: String,
    pub warnings: Vec<String>,
}

fn pta_network_error(message: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::InternalError, "Network", message)
}

fn shared_pta_client() -> Result<&'static reqwest::Client, AppError> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(CONNECT_TIMEOUT_SECS))
                .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|e| format!("创建 PTA 请求客户端失败: {e}"))
        })
        .as_ref()
        .map_err(|msg| pta_network_error(msg.clone()))
}

fn is_numeric_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= 24 && value.bytes().all(|b| b.is_ascii_digit())
}

pub fn is_pintia_host(host: &str) -> bool {
    let normalized = host.trim_end_matches('.').to_ascii_lowercase();
    normalized == "pintia.cn" || normalized.ends_with(".pintia.cn")
}

pub fn extract_pta_problem_set_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_numeric_id(trimmed) {
        return Some(trimmed.to_string());
    }
    let parsed = Url::parse(trimmed).ok()?;
    if !matches!(parsed.scheme(), "https" | "http") {
        return None;
    }
    let host = parsed.host_str()?;
    if !is_pintia_host(host) {
        return None;
    }
    let segments: Vec<&str> = parsed
        .path_segments()
        .map(|it| it.collect())
        .unwrap_or_default();
    for pair in segments.windows(2) {
        if matches!(pair[0], "problem-sets" | "exams") && is_numeric_id(pair[1]) {
            return Some(pair[1].to_string());
        }
    }
    None
}

async fn read_pta_cookie_header(win: &WebviewWindow) -> Result<String, AppError> {
    let win_clone = win.clone();
    let origin =
        Url::parse(PTA_ORIGIN).map_err(|e| AppError::config(format!("PTA 地址无效: {e}")))?;
    let cookies = tokio::task::spawn_blocking(move || win_clone.cookies_for_url(origin))
        .await
        .map_err(|e| AppError::config(format!("读取 PTA 登录会话任务异常: {e}")))?
        .map_err(|e| AppError::config(format!("读取 PTA 登录会话失败: {e}")))?;

    let pairs: Vec<String> = cookies
        .into_iter()
        .filter(|c| !c.name().trim().is_empty() && !c.value().contains(['\r', '\n']))
        .map(|c| format!("{}={}", c.name(), c.value()))
        .collect();
    if pairs.is_empty() {
        return Err(AppError::config(
            "未检测到 PTA 登录 Cookie，请先在网页采集窗口中完成登录",
        ));
    }
    Ok(pairs.join("; "))
}

async fn fetch_pta_json(
    client: &reqwest::Client,
    url: &str,
    cookie_header: &str,
    referer: &str,
) -> Result<(reqwest::StatusCode, Option<Value>), AppError> {
    let parsed = Url::parse(url).map_err(|_| AppError::config("PTA 请求地址无效"))?;
    if parsed.scheme() != "https" || !parsed.host_str().is_some_and(is_pintia_host) {
        return Err(AppError::config("仅允许请求 pintia.cn 官方接口"));
    }

    let mut resp = client
        .get(parsed)
        .header(COOKIE, cookie_header)
        .header(ACCEPT, "application/json;charset=UTF-8")
        .header(ACCEPT_LANGUAGE, "zh-CN")
        .header(USER_AGENT, COLLECTOR_USER_AGENT)
        .header(REFERER, referer)
        .send()
        .await
        .map_err(|e| pta_network_error(format!("请求 PTA 接口失败: {e}")))?;

    let status = resp.status();
    if status.is_redirection() {
        return Err(pta_network_error(
            "PTA 接口返回重定向，可能登录已失效，请在采集窗口重新登录后重试",
        ));
    }
    if let Some(len) = resp.content_length()
        && len > MAX_RESPONSE_BYTES as u64
    {
        return Err(pta_network_error("PTA 接口响应超过 8 MB 安全上限"));
    }

    let mut body = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| pta_network_error(format!("读取 PTA 响应失败: {e}")))?
    {
        if body.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
            return Err(pta_network_error("PTA 接口响应超过 8 MB 安全上限"));
        }
        body.extend_from_slice(&chunk);
    }

    if !status.is_success() {
        return Ok((status, None));
    }
    Ok((status, serde_json::from_slice::<Value>(&body).ok()))
}

fn first_non_empty_str<'a>(obj: &'a Value, keys: &[&str]) -> Option<&'a str> {
    for key in keys {
        if let Some(s) = obj.get(*key).and_then(Value::as_str) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

fn extract_problem_types(summary_json: &Value) -> Vec<String> {
    let mut types = Vec::new();
    let summaries = summary_json
        .get("summaries")
        .or_else(|| summary_json.get("data").and_then(|d| d.get("summaries")));
    if let Some(obj) = summaries.and_then(Value::as_object) {
        for (key, meta) in obj {
            let count = meta
                .get("total")
                .or_else(|| meta.get("count"))
                .and_then(Value::as_u64)
                .unwrap_or(1);
            if count > 0 && KNOWN_PTA_TYPES.contains(&key.as_str()) {
                types.push(key.clone());
            }
        }
    }
    if types.is_empty() {
        KNOWN_PTA_TYPES.iter().map(|s| (*s).to_string()).collect()
    } else {
        types
    }
}

fn extract_problems_array(payload: &Value) -> Option<&Vec<Value>> {
    payload
        .get("problemSetProblems")
        .and_then(Value::as_array)
        .or_else(|| {
            payload
                .get("data")
                .and_then(|d| d.get("problemSetProblems"))
                .and_then(Value::as_array)
        })
        .or_else(|| payload.get("problems").and_then(Value::as_array))
        .or_else(|| {
            payload
                .get("data")
                .and_then(|d| d.get("problems"))
                .and_then(Value::as_array)
        })
}

fn option_id_for_index(idx: usize) -> String {
    if idx < 26 {
        ((b'A' + idx as u8) as char).to_string()
    } else {
        format!("OPT{}", idx + 1)
    }
}

fn normalize_choice_answer(raw: &Value, is_multiple: bool) -> String {
    if let Some(arr) = raw.as_array() {
        let mut ids: Vec<String> = arr
            .iter()
            .filter_map(|v| {
                if let Some(s) = v.as_str() {
                    let trimmed = s.trim().to_ascii_uppercase();
                    if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed)
                    }
                } else {
                    v.as_u64().map(|n| option_id_for_index(n as usize))
                }
            })
            .collect();
        ids.sort();
        ids.dedup();
        return if is_multiple {
            ids.join("|")
        } else {
            ids.into_iter().next().unwrap_or_default()
        };
    }
    if let Some(idx) = raw.as_u64() {
        return option_id_for_index(idx as usize);
    }
    if let Some(s) = raw.as_str() {
        let cleaned = s.trim().to_ascii_uppercase();
        if is_multiple && cleaned.len() > 1 && !cleaned.contains(['|', ',']) {
            let parts: Vec<String> = cleaned
                .chars()
                .filter(|c| c.is_ascii_alphabetic())
                .map(|c| c.to_string())
                .collect();
            if !parts.is_empty() {
                return parts.join("|");
            }
        }
        return if is_multiple {
            cleaned.replace(',', "|")
        } else {
            cleaned
        };
    }
    String::new()
}

fn normalize_boolean_answer(raw: &Value) -> String {
    if let Some(b) = raw.as_bool() {
        return if b { "正确" } else { "错误" }.to_string();
    }
    if let Some(s) = raw.as_str() {
        let upper = s.trim().to_ascii_uppercase();
        return match upper.as_str() {
            "TRUE" | "T" | "1" | "YES" | "正确" | "对" | "√" => "正确".to_string(),
            "FALSE" | "F" | "0" | "NO" | "错误" | "错" | "×" => "错误".to_string(),
            _ => String::new(),
        };
    }
    String::new()
}

/// 将 PTA 填空题 `problemConfig.fillInTheBlankProblemConfig.blanks[].index`
/// 按字符位置回插为 `___` 占位符，兼容旧式 `@@@@` 标记。
fn insert_fill_blank_markers(stem: &str, item: &Value) -> String {
    if stem.contains("@@@@") {
        return stem.replace("@@@@", "___");
    }
    let Some(blanks) = item
        .get("problemConfig")
        .and_then(|c| c.get("fillInTheBlankProblemConfig"))
        .and_then(|f| f.get("blanks"))
        .and_then(Value::as_array)
    else {
        return stem.to_string();
    };
    let mut indices: Vec<usize> = blanks
        .iter()
        .filter_map(|b| b.get("index").and_then(Value::as_u64).map(|n| n as usize))
        .collect();
    if indices.is_empty() {
        return stem.to_string();
    }
    indices.sort_unstable();
    indices.dedup();

    let mut chars: Vec<char> = stem.chars().collect();
    for idx in indices.into_iter().rev() {
        let insert_at = idx.min(chars.len());
        let marker = [' ', '_', '_', '_', ' '];
        for (offset, ch) in marker.into_iter().enumerate() {
            chars.insert(insert_at + offset, ch);
        }
    }
    chars.into_iter().collect::<String>().trim().to_string()
}

fn extract_submission_detail_answer(detail: &Value, pta_type: &str) -> String {
    match pta_type {
        "TRUE_OR_FALSE" => detail
            .get("trueOrFalseSubmissionDetail")
            .and_then(|d| d.get("answer"))
            .map(normalize_boolean_answer)
            .unwrap_or_default(),
        "MULTIPLE_CHOICE" => detail
            .get("multipleChoiceSubmissionDetail")
            .and_then(|d| d.get("answer"))
            .map(|v| normalize_choice_answer(v, false))
            .unwrap_or_default(),
        "MULTIPLE_CHOICE_MORE_THAN_ONE_ANSWER" => detail
            .get("multipleChoiceMoreThanOneAnswerSubmissionDetail")
            .and_then(|d| d.get("answers"))
            .map(|v| normalize_choice_answer(v, true))
            .unwrap_or_default(),
        "FILL_IN_THE_BLANK" | "FILL_IN_THE_BLANKS" => detail
            .get("fillInTheBlankSubmissionDetail")
            .and_then(|d| d.get("answers"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .collect::<Vec<_>>()
                    .join("|")
            })
            .unwrap_or_default(),
        "PROGRAMMING" | "FUNCTION" | "CODE_COMPLETION" => detail
            .get("programmingSubmissionDetail")
            .and_then(|d| {
                let prog = d.get("program").and_then(Value::as_str)?.trim();
                if prog.is_empty() {
                    return None;
                }
                let compiler = d
                    .get("compiler")
                    .and_then(Value::as_str)
                    .unwrap_or("text")
                    .to_ascii_lowercase();
                Some(format!("```{compiler}\n{prog}\n```"))
            })
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn parse_standard_answers_map(payload: &Value, pta_type: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Some(entries) = payload
        .get("submissionDetailByProblemSetProblemId")
        .and_then(Value::as_object)
    else {
        return map;
    };
    for (problem_id, detail) in entries {
        let answer = extract_submission_detail_answer(detail, pta_type);
        if !answer.trim().is_empty() {
            map.insert(problem_id.clone(), answer);
        }
    }
    map
}

fn judge_status_is_accepted(judge: &Value) -> bool {
    let status = judge
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_uppercase();
    if status == "ACCEPTED" {
        return true;
    }
    if let Some(fill) = judge.get("fillInTheBlankJudgeResponseContent")
        && let Some(contents) = fill.get("contents").and_then(Value::as_array)
        && !contents.is_empty()
        && contents.iter().all(|c| {
            c.get("status")
                .and_then(Value::as_str)
                .is_some_and(|s| s.eq_ignore_ascii_case("ACCEPTED"))
        })
    {
        return true;
    }
    false
}

/// 仅提取判题明确为 `ACCEPTED` 的个人提交作为兜底答案，严格避免把错答混入题库。
fn parse_verified_submissions_map(payload: &Value, pta_type: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Some(submission) = payload.get("submission") else {
        return map;
    };
    let overall_accepted = submission
        .get("status")
        .and_then(Value::as_str)
        .is_some_and(|s| s.eq_ignore_ascii_case("ACCEPTED"));

    let mut accepted_ids: HashMap<String, bool> = HashMap::new();
    if let Some(judges) = submission
        .get("judgeResponseContents")
        .and_then(Value::as_array)
    {
        for judge in judges {
            if let Some(pid) = judge.get("problemSetProblemId").and_then(Value::as_str) {
                accepted_ids.insert(pid.to_string(), judge_status_is_accepted(judge));
            }
        }
    }

    let Some(details) = submission
        .get("submissionDetails")
        .and_then(Value::as_array)
    else {
        return map;
    };
    for detail in details {
        let Some(problem_id) = detail.get("problemSetProblemId").and_then(Value::as_str) else {
            continue;
        };
        let verified = accepted_ids
            .get(problem_id)
            .copied()
            .unwrap_or(overall_accepted);
        if !verified {
            continue;
        }
        let answer = extract_submission_detail_answer(detail, pta_type);
        if !answer.trim().is_empty() {
            map.insert(problem_id.to_string(), answer);
        }
    }
    map
}

fn parse_pta_choices(item: &Value) -> Vec<WebCollectorRawOption> {
    let Some(raw_choices) = item
        .get("problemConfig")
        .and_then(|c| c.get("multipleChoiceProblemConfig"))
        .and_then(|m| m.get("choices"))
        .or_else(|| {
            item.get("problemConfig")
                .and_then(|c| c.get("multipleChoiceMoreThanOneAnswerProblemConfig"))
                .and_then(|m| m.get("choices"))
        })
        .or_else(|| item.get("choices"))
        .or_else(|| item.get("options"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };

    raw_choices
        .iter()
        .enumerate()
        .map(|(idx, choice)| {
            if let Some(text) = choice.as_str() {
                WebCollectorRawOption {
                    id: option_id_for_index(idx),
                    text: text.trim().to_string(),
                }
            } else {
                let id = choice
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| option_id_for_index(idx));
                let text = choice
                    .get("content")
                    .or_else(|| choice.get("text"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                WebCollectorRawOption { id, text }
            }
        })
        .collect()
}

fn parse_pta_fill_answer(item: &Value) -> String {
    if let Some(blanks) = item
        .get("problemConfig")
        .and_then(|c| c.get("fillInTheBlankProblemConfig"))
        .and_then(|f| f.get("blanks"))
        .and_then(Value::as_array)
    {
        let answers: Vec<String> = blanks
            .iter()
            .filter_map(|b| {
                b.as_str().map(str::trim).or_else(|| {
                    b.get("answer")
                        .or_else(|| b.get("standardAnswer"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                })
            })
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        if !answers.is_empty() {
            return answers.join("|");
        }
    }
    if let Some(ans) = item.get("answer").or_else(|| item.get("standardAnswer")) {
        if let Some(arr) = ans.as_array() {
            let parts: Vec<String> = arr
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            if !parts.is_empty() {
                return parts.join("|");
            }
        }
        if let Some(s) = ans.as_str() {
            return s.trim().to_string();
        }
    }
    String::new()
}

fn append_code_metadata(content: &mut String, item: &Value) {
    let Some(cfg) = item.get("problemConfig") else {
        return;
    };
    let judge = cfg
        .get("programmingProblemConfig")
        .or_else(|| cfg.get("functionProblemConfig"))
        .or_else(|| cfg.get("codeCompletionProblemConfig"));
    let Some(judge_cfg) = judge else {
        return;
    };

    if let (Some(t), Some(m)) = (
        judge_cfg.get("timeLimit").and_then(Value::as_u64),
        judge_cfg.get("memoryLimit").and_then(Value::as_u64),
    ) {
        let memory_mb = if m >= 1024 { m / 1024 } else { m };
        content.push_str(&format!("\n\n> 时间限制：{t} ms，内存限制：{memory_mb} MB"));
    }

    if let Some(examples) = judge_cfg.get("exampleTestDatas").and_then(Value::as_array) {
        for (idx, ex) in examples.iter().enumerate() {
            let input = ex.get("input").and_then(Value::as_str).unwrap_or("");
            let output = ex.get("output").and_then(Value::as_str).unwrap_or("");
            if !input.is_empty() || !output.is_empty() {
                content.push_str(&format!(
                    "\n\n#### 样例 {}\n输入：\n```text\n{input}\n```\n输出：\n```text\n{output}\n```",
                    idx + 1
                ));
            }
        }
    }

    if let Some(template) = first_non_empty_str(judge_cfg, &["codeTemplate", "initialCode"]) {
        content.push_str(&format!("\n\n```text\n{template}\n```"));
    }
}

/// 将 Markdown 远程图片 `![alt](https://...)` 抽取为 `[[QP_IMG:{idx}]]` 占位符，
/// 复用 `web_collector::download_and_localize_images` 落盘为本地 `qp-media://`。
pub(super) fn extract_markdown_image_placeholders(
    text: &str,
    images: &mut Vec<ScriptImageItem>,
) -> (String, u32) {
    if !text.contains("![") {
        return (text.to_string(), 0);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut count = 0u32;

    while let Some(start) = rest.find("![") {
        out.push_str(&rest[..start]);
        let after_bang = &rest[start + 2..];
        let Some(alt_end) = after_bang.find("](") else {
            out.push_str(&rest[start..]);
            return (out, count);
        };
        let alt = &after_bang[..alt_end];
        let after_paren = &after_bang[alt_end + 2..];
        let Some(url_end) = after_paren.find(')') else {
            out.push_str(&rest[start..]);
            return (out, count);
        };
        let url_part = after_paren[..url_end].trim();
        let clean_url = url_part
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_matches(['<', '>']);
        let normalized_src = if let Some(stripped) = clean_url.strip_prefix("//") {
            format!("https://{stripped}")
        } else if clean_url.starts_with('/') {
            format!("{PTA_ORIGIN}{clean_url}")
        } else {
            clean_url.to_string()
        };

        if validate_collector_url(&normalized_src).is_ok() {
            let idx = images.len();
            images.push(ScriptImageItem {
                index: idx,
                src: normalized_src,
                alt: alt.trim().to_string(),
                inline_data_url: None,
            });
            out.push_str(&format!("[[QP_IMG:{idx}]]"));
            count += 1;
        } else {
            out.push_str(&rest[start..start + 2 + alt_end + 2 + url_end + 1]);
        }
        rest = &after_paren[url_end + 1..];
    }
    out.push_str(rest);
    (out, count)
}

pub(super) fn parse_pta_problem_to_raw(
    item: &Value,
    fallback_type: &str,
    standard_answers: &HashMap<String, String>,
    verified_submissions: &HashMap<String, String>,
    images: &mut Vec<ScriptImageItem>,
) -> Option<(WebCollectorRawQuestion, &'static str)> {
    let pta_type = first_non_empty_str(item, &["type", "problemType"])
        .unwrap_or(fallback_type)
        .to_ascii_uppercase();
    let psp_id = first_non_empty_str(item, &["id"]).unwrap_or("");
    let title = first_non_empty_str(item, &["title", "name"]).unwrap_or("");
    let desc = first_non_empty_str(item, &["description", "content"]).unwrap_or("");

    let mut stem = if desc.is_empty() {
        title.to_string()
    } else if !title.is_empty() && !desc.contains(title) {
        format!("**{title}**\n\n{desc}")
    } else {
        desc.to_string()
    };
    if stem.trim().is_empty() {
        return None;
    }

    let analysis_raw =
        first_non_empty_str(item, &["analysis", "explanation", "solution"]).unwrap_or("");
    let raw_answer = item
        .get("answer")
        .or_else(|| item.get("standardAnswer"))
        .or_else(|| item.get("referenceAnswer"));

    let (qtype, mut options, inline_answer) = match pta_type.as_str() {
        "TRUE_OR_FALSE" => (
            "boolean",
            Vec::new(),
            raw_answer.map(normalize_boolean_answer).unwrap_or_default(),
        ),
        "MULTIPLE_CHOICE" => (
            "single",
            parse_pta_choices(item),
            raw_answer
                .map(|v| normalize_choice_answer(v, false))
                .unwrap_or_default(),
        ),
        "MULTIPLE_CHOICE_MORE_THAN_ONE_ANSWER" => (
            "multiple",
            parse_pta_choices(item),
            raw_answer
                .map(|v| normalize_choice_answer(v, true))
                .unwrap_or_default(),
        ),
        "FILL_IN_THE_BLANK" | "FILL_IN_THE_BLANKS" => {
            stem = insert_fill_blank_markers(&stem, item);
            ("fill", Vec::new(), parse_pta_fill_answer(item))
        }
        "PROGRAMMING" | "FUNCTION" | "CODE_COMPLETION" | "SUBJECTIVE" => {
            append_code_metadata(&mut stem, item);
            let ans = raw_answer
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            ("short", Vec::new(), ans)
        }
        _ => return None,
    };

    let (content, mut img_count) = extract_markdown_image_placeholders(&stem, images);
    for opt in &mut options {
        let (opt_text, opt_imgs) = extract_markdown_image_placeholders(&opt.text, images);
        opt.text = opt_text;
        img_count = img_count.saturating_add(opt_imgs);
    }
    let (analysis, ana_imgs) = extract_markdown_image_placeholders(analysis_raw, images);
    img_count = img_count.saturating_add(ana_imgs);

    let (answer, source, answer_uncertain) = if !inline_answer.trim().is_empty() {
        (inline_answer, "standard", false)
    } else if let Some(std_ans) = standard_answers
        .get(psp_id)
        .filter(|s| !s.trim().is_empty())
    {
        (std_ans.clone(), "standard", false)
    } else if let Some(sub_ans) = verified_submissions
        .get(psp_id)
        .filter(|s| !s.trim().is_empty())
    {
        (sub_ans.clone(), "submission", false)
    } else {
        (String::new(), "none", true)
    };

    Some((
        WebCollectorRawQuestion {
            question_type: qtype.to_string(),
            content,
            options,
            answer,
            analysis,
            answer_uncertain,
            image_count: img_count,
        },
        source,
    ))
}

pub(super) async fn fetch_pta_problem_sets(
    win: &WebviewWindow,
) -> Result<Vec<PtaProblemSetSummary>, AppError> {
    let cookie_header = read_pta_cookie_header(win).await?;
    let client = shared_pta_client()?;
    let url = format!(
        "{PTA_ORIGIN}/api/problem-sets?filter=%7B%7D&page=0&limit=50&order_by=END_AT&asc=false"
    );
    let (code, maybe_json) = fetch_pta_json(client, &url, &cookie_header, DEFAULT_PTA_URL).await?;
    if code.as_u16() == 401 || code.as_u16() == 403 {
        return Err(pta_network_error(
            "PTA 登录状态已失效，请在采集窗口重新登录后重试",
        ));
    }
    let Some(json) = maybe_json else {
        return Err(pta_network_error("获取 PTA 题集列表失败：响应非 JSON"));
    };
    let items = json
        .get("problemSets")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    Ok(items
        .into_iter()
        .filter_map(|ps| {
            let id = first_non_empty_str(&ps, &["id"])?.to_string();
            let name = first_non_empty_str(&ps, &["name", "title"])
                .unwrap_or(&id)
                .to_string();
            Some(PtaProblemSetSummary {
                id,
                name,
                problem_set_type: first_non_empty_str(&ps, &["type"])
                    .unwrap_or("")
                    .to_string(),
                status: first_non_empty_str(&ps, &["status"])
                    .unwrap_or("")
                    .to_string(),
            })
        })
        .collect())
}

pub(super) async fn extract_pta_problem_set(
    win: &WebviewWindow,
    problem_set_id: &str,
) -> Result<PtaExtractOutput, AppError> {
    let cookie_header = read_pta_cookie_header(win).await?;
    let client = shared_pta_client()?;
    let referer = format!("{PTA_ORIGIN}/problem-sets/{problem_set_id}/exam/overview");
    let mut warnings = Vec::new();
    let mut questions = Vec::new();
    let mut images = Vec::new();
    let mut verified_sub_count = 0usize;
    let mut missing_answer_count = 0usize;

    let (title, exam_id) = match fetch_pta_json(
        client,
        &format!("{PTA_ORIGIN}/api/problem-sets/{problem_set_id}/exams"),
        &cookie_header,
        &referer,
    )
    .await?
    {
        (code, Some(json)) if code.is_success() => {
            let t = json
                .get("problemSet")
                .and_then(|ps| first_non_empty_str(ps, &["name", "title"]))
                .map(str::to_string);
            let eid = json
                .get("exam")
                .and_then(|ex| first_non_empty_str(ex, &["id"]))
                .map(str::to_string);
            (t, eid)
        }
        (code, _) if code.as_u16() == 401 || code.as_u16() == 403 => {
            return Err(pta_network_error(format!(
                "PTA 拒绝访问题集 {problem_set_id}（HTTP {code}），请先在采集窗口确认已登录且有权限访问"
            )));
        }
        _ => (None, None),
    };

    let problem_types = match fetch_pta_json(
        client,
        &format!("{PTA_ORIGIN}/api/problem-sets/{problem_set_id}/problem-summaries"),
        &cookie_header,
        &referer,
    )
    .await?
    {
        (code, Some(json)) if code.is_success() => extract_problem_types(&json),
        (code, _) if code.as_u16() == 401 || code.as_u16() == 403 => {
            return Err(pta_network_error(format!(
                "PTA 拒绝访问题集 {problem_set_id}（HTTP {code}），请先在采集窗口打开该题集或完成安全验证"
            )));
        }
        (code, _) if code.as_u16() == 429 => {
            return Err(pta_network_error(
                "PTA 接口触发频率限制（HTTP 429），请稍后再试",
            ));
        }
        _ => KNOWN_PTA_TYPES.iter().map(|s| (*s).to_string()).collect(),
    };

    let mut prog_details_fetched = 0usize;
    for ptype in problem_types {
        if questions.len() >= MAX_TOTAL_PROBLEMS {
            warnings.push(format!(
                "已达到单次采集上限 {MAX_TOTAL_PROBLEMS} 题，其余已截断"
            ));
            break;
        }

        let standard_url = format!(
            "{PTA_ORIGIN}/api/problem-sets/{problem_set_id}/standard-answers?problem_type={ptype}"
        );
        let standard_answers =
            match fetch_pta_json(client, &standard_url, &cookie_header, &referer).await {
                Ok((code, Some(json))) if code.is_success() => {
                    parse_standard_answers_map(&json, &ptype)
                }
                _ => HashMap::new(),
            };

        let is_code_list_type = matches!(
            ptype.as_str(),
            "PROGRAMMING" | "FUNCTION" | "CODE_COMPLETION"
        );
        let verified_submissions = if let Some(eid) = exam_id.as_deref()
            && !is_code_list_type
        {
            let sub_url = format!(
                "{PTA_ORIGIN}/api/exams/{eid}/problem-sets/{problem_set_id}/last-submissions?problem_type={ptype}"
            );
            match fetch_pta_json(client, &sub_url, &cookie_header, &referer).await {
                Ok((code, Some(json))) if code.is_success() => {
                    parse_verified_submissions_map(&json, &ptype)
                }
                _ => HashMap::new(),
            }
        } else {
            HashMap::new()
        };

        let exam_query = exam_id
            .as_deref()
            .map(|eid| format!("exam_id={eid}&"))
            .unwrap_or_default();

        for page in 0..MAX_PAGES_PER_TYPE {
            let list_url = if is_code_list_type {
                format!(
                    "{PTA_ORIGIN}/api/problem-sets/{problem_set_id}/exam-problem-list?{exam_query}problem_type={ptype}&page={page}&limit={PAGE_LIMIT}"
                )
            } else {
                format!(
                    "{PTA_ORIGIN}/api/problem-sets/{problem_set_id}/exam-problems?{exam_query}problem_type={ptype}&page={page}&limit={PAGE_LIMIT}"
                )
            };

            let (code, maybe_json) =
                fetch_pta_json(client, &list_url, &cookie_header, &referer).await?;
            let json = if code.is_success() {
                match maybe_json {
                    Some(v) => v,
                    None => {
                        warnings.push(format!("题型 {ptype} 返回非 JSON 响应，可能需完成人机校验"));
                        break;
                    }
                }
            } else if code.as_u16() == 401 || code.as_u16() == 403 || code.as_u16() == 429 {
                warnings.push(format!(
                    "题型 {ptype} 请求受限（HTTP {code}），已停止继续拉取"
                ));
                break;
            } else {
                break;
            };

            let Some(items) = extract_problems_array(&json) else {
                break;
            };
            if items.is_empty() {
                break;
            }
            let item_count = items.len();
            for raw_item in items {
                if questions.len() >= MAX_TOTAL_PROBLEMS {
                    break;
                }
                let mut detail_owned = None;
                let mut per_item_sub = HashMap::new();
                if is_code_list_type
                    && raw_item.get("description").is_none()
                    && let Some(psp_id) = first_non_empty_str(raw_item, &["id"])
                    && prog_details_fetched < MAX_PROGRAMMING_DETAILS
                {
                    prog_details_fetched += 1;
                    let detail_url = format!(
                        "{PTA_ORIGIN}/api/problem-sets/{problem_set_id}/exam-problems/{psp_id}"
                    );
                    if let Ok((dcode, Some(djson))) =
                        fetch_pta_json(client, &detail_url, &cookie_header, &referer).await
                        && dcode.is_success()
                    {
                        detail_owned = djson.get("problemSetProblem").cloned();
                    }
                    if let Some(eid) = exam_id.as_deref() {
                        let sub_url = format!(
                            "{PTA_ORIGIN}/api/exams/{eid}/problem-sets/{problem_set_id}/last-submissions?problem_set_problem_id={psp_id}"
                        );
                        if let Ok((scode, Some(sjson))) =
                            fetch_pta_json(client, &sub_url, &cookie_header, &referer).await
                            && scode.is_success()
                        {
                            per_item_sub = parse_verified_submissions_map(&sjson, &ptype);
                        }
                    }
                }

                let target_item = detail_owned.as_ref().unwrap_or(raw_item);
                let active_sub = if per_item_sub.is_empty() {
                    &verified_submissions
                } else {
                    &per_item_sub
                };
                if let Some((q, source)) = parse_pta_problem_to_raw(
                    target_item,
                    &ptype,
                    &standard_answers,
                    active_sub,
                    &mut images,
                ) {
                    if source == "submission" {
                        verified_sub_count += 1;
                    } else if q.answer_uncertain {
                        missing_answer_count += 1;
                    }
                    questions.push(q);
                }
            }
            if !is_code_list_type || item_count < PAGE_LIMIT as usize {
                break;
            }
        }
    }

    if verified_sub_count > 0 {
        warnings.push(format!(
            "其中 {verified_sub_count} 道题因 PTA 未公开标准答案，已自动回填你判题通过（ACCEPTED）的个人提交。"
        ));
    }
    if missing_answer_count > 0 {
        warnings.push(format!(
            "有 {missing_answer_count} 道题未公开标准答案且无满分提交，已留空防止误导入错答，请在右侧预览区补全。"
        ));
    }

    let raw_page_text = questions
        .iter()
        .enumerate()
        .map(|(idx, q)| {
            let mut block = format!("{}. {}", idx + 1, q.content);
            for opt in &q.options {
                block.push_str(&format!("\n{}. {}", opt.id, opt.text));
            }
            if !q.answer.is_empty() {
                block.push_str(&format!("\n答案：{}", q.answer));
            }
            block
        })
        .collect::<Vec<_>>()
        .join("\n\n");

    Ok(PtaExtractOutput {
        title: title.unwrap_or_else(|| format!("PTA 题集 {problem_set_id}")),
        questions,
        images,
        raw_page_text,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn extracts_pta_problem_set_id_strictly_from_pintia_or_digits() {
        assert_eq!(
            extract_pta_problem_set_id("1000000000000000001").as_deref(),
            Some("1000000000000000001")
        );
        assert_eq!(
            extract_pta_problem_set_id(
                "https://pintia.cn/problem-sets/1000000000000000001/exam/problems/type/7"
            )
            .as_deref(),
            Some("1000000000000000001")
        );
        assert!(extract_pta_problem_set_id("https://evil.example/problem-sets/123456").is_none());
        assert!(extract_pta_problem_set_id("https://pintia.cn/problem-sets/dashboard").is_none());
    }

    #[test]
    fn parses_live_pta_schemas_only_trusts_accepted_submissions_and_extracts_images() {
        let std_empty = HashMap::new();
        let mut images = Vec::new();

        // 1. 判题通过（ACCEPTED）的个人提交会被采纳；未通过（WRONG_ANSWER）的提交必须留空
        let subs = parse_verified_submissions_map(
            &json!({
                "submission": {
                    "submissionDetails": [
                        {
                            "problemSetProblemId": "fb-ok",
                            "fillInTheBlankSubmissionDetail": { "answers": ["math", "m"] }
                        },
                        {
                            "problemSetProblemId": "mc-wrong",
                            "multipleChoiceSubmissionDetail": { "answer": "A" }
                        }
                    ],
                    "judgeResponseContents": [
                        {
                            "problemSetProblemId": "fb-ok",
                            "fillInTheBlankJudgeResponseContent": {
                                "contents": [
                                    { "status": "ACCEPTED" },
                                    { "status": "ACCEPTED" }
                                ]
                            }
                        },
                        {
                            "problemSetProblemId": "mc-wrong",
                            "status": "WRONG_ANSWER"
                        }
                    ]
                }
            }),
            "FILL_IN_THE_BLANK",
        );

        let (fill, src) = parse_pta_problem_to_raw(
            &json!({
                "id": "fb-ok",
                "type": "FILL_IN_THE_BLANK",
                "description": "“import math as m”中是模块，是别名。",
                "problemConfig": {
                    "fillInTheBlankProblemConfig": {
                        "blanks": [{ "index": 19 }, { "index": 23 }]
                    }
                }
            }),
            "",
            &std_empty,
            &subs,
            &mut images,
        )
        .unwrap();
        assert_eq!(src, "submission");
        assert_eq!(fill.question_type, "fill");
        assert_eq!(
            fill.content,
            "“import math as m”中 ___ 是模块， ___ 是别名。"
        );
        assert_eq!(fill.answer, "math|m");
        assert!(!fill.answer_uncertain);

        let (wrong_mc, wrong_src) = parse_pta_problem_to_raw(
            &json!({
                "id": "mc-wrong",
                "type": "MULTIPLE_CHOICE",
                "description": "图示如下：![结构图](https://images.ptausercontent.com/sample.png)",
                "problemConfig": {
                    "multipleChoiceProblemConfig": {
                        "choices": ["A选项", "B选项"]
                    }
                }
            }),
            "",
            &std_empty,
            &subs,
            &mut images,
        )
        .unwrap();
        assert_eq!(wrong_src, "none");
        assert!(wrong_mc.answer_uncertain);
        assert!(wrong_mc.answer.is_empty());
        assert_eq!(wrong_mc.image_count, 1);
        assert!(wrong_mc.content.contains("[[QP_IMG:0]]"));
        assert_eq!(images.len(), 1);
        assert_eq!(
            images[0].src,
            "https://images.ptausercontent.com/sample.png"
        );

        // 2. 编程题 KB->MB 换算与样例附带
        let (prog, _) = parse_pta_problem_to_raw(
            &json!({
                "id": "pg-1",
                "type": "PROGRAMMING",
                "title": "数组倒序输出",
                "description": "读取整数序列并逆序输出",
                "problemConfig": {
                    "programmingProblemConfig": {
                        "timeLimit": 400,
                        "memoryLimit": 65536,
                        "exampleTestDatas": [{ "input": "1 2 3", "output": "3 2 1" }]
                    }
                }
            }),
            "",
            &std_empty,
            &std_empty,
            &mut images,
        )
        .unwrap();
        assert_eq!(prog.question_type, "short");
        assert!(prog.content.contains("400 ms"));
        assert!(prog.content.contains("64 MB"));
        assert!(prog.content.contains("3 2 1"));
    }
}
