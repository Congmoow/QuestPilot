use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Duration;

use qp_domain::{AppError, CreateQuestionInput, ErrorCode};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use url::Url;

use super::SuccessResult;

pub const PTA_WINDOW_LABEL: &str = "pta-browser";
const PTA_ORIGIN: &str = "https://pintia.cn";
const PTA_DASHBOARD_URL: &str = "https://pintia.cn/problem-sets/dashboard";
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

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PtaWindowStatus {
    pub is_open: bool,
    pub current_url: Option<String>,
    pub problem_set_id: Option<String>,
    pub has_session: bool,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PtaProblemSetSummary {
    pub id: String,
    pub name: String,
    pub problem_set_type: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PtaImportedQuestion {
    pub question: CreateQuestionInput,
    pub pta_type: String,
    pub label: String,
    pub missing_answer: bool,
    pub answer_source: String,
}

#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PtaFetchResult {
    pub problem_set_id: String,
    pub title: Option<String>,
    pub questions: Vec<PtaImportedQuestion>,
    pub warnings: Vec<String>,
    pub skipped_count: u32,
}

fn pta_network_error(message: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::InternalError, "network", message)
}

fn pta_internal_error(message: impl Into<String>) -> AppError {
    AppError::new(ErrorCode::InternalError, "internal", message)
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

fn is_pintia_host(host: &str) -> bool {
    let normalized = host.trim_end_matches('.').to_ascii_lowercase();
    normalized == "pintia.cn" || normalized.ends_with(".pintia.cn")
}

pub(crate) fn extract_problem_set_id(raw: &str) -> Option<String> {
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

fn inspect_pta_window(app: &AppHandle) -> PtaWindowStatus {
    let Some(win) = app.get_webview_window(PTA_WINDOW_LABEL) else {
        return PtaWindowStatus {
            is_open: false,
            current_url: None,
            problem_set_id: None,
            has_session: false,
        };
    };
    let current_url = win.url().ok().map(|u| u.to_string());
    let problem_set_id = current_url.as_deref().and_then(extract_problem_set_id);
    let has_session = Url::parse(PTA_ORIGIN)
        .ok()
        .and_then(|url| win.cookies_for_url(url).ok())
        .is_some_and(|cookies| {
            cookies.iter().any(|c| {
                let name = c.name().to_ascii_lowercase();
                !c.value().trim().is_empty() && (name == "ptasession" || name.contains("session"))
            })
        });

    PtaWindowStatus {
        is_open: true,
        current_url,
        problem_set_id,
        has_session,
    }
}

fn build_cookie_header(app: &AppHandle) -> Result<String, AppError> {
    let win = app
        .get_webview_window(PTA_WINDOW_LABEL)
        .ok_or_else(|| AppError::config("请先打开 PTA 登录窗口并完成登录"))?;
    let origin =
        Url::parse(PTA_ORIGIN).map_err(|e| AppError::config(format!("PTA 地址无效: {e}")))?;
    let cookies = win
        .cookies_for_url(origin)
        .map_err(|e| AppError::config(format!("读取 PTA 登录会话失败: {e}")))?;
    let pairs: Vec<String> = cookies
        .into_iter()
        .filter(|c| !c.name().trim().is_empty() && !c.value().contains(['\r', '\n']))
        .map(|c| format!("{}={}", c.name(), c.value()))
        .collect();
    if pairs.is_empty() {
        return Err(AppError::config(
            "未检测到 PTA 登录 Cookie，请先在登录窗口中完成登录",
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
        .header("Cookie", cookie_header)
        .header("Accept", "application/json;charset=UTF-8")
        .header("Accept-Language", "zh-CN")
        .header("Referer", referer)
        .send()
        .await
        .map_err(|e| pta_network_error(format!("请求 PTA 接口失败: {e}")))?;

    let status = resp.status();
    if status.is_redirection() {
        return Err(pta_network_error(
            "PTA 接口返回重定向，可能登录已失效，请在 PTA 登录窗口重新登录后重试",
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
    let value = serde_json::from_slice::<Value>(&body).ok();
    Ok((status, value))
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
            ids.join(",")
        } else {
            ids.into_iter().next().unwrap_or_default()
        };
    }
    if let Some(idx) = raw.as_u64() {
        return option_id_for_index(idx as usize);
    }
    if let Some(s) = raw.as_str() {
        let cleaned = s.trim().to_ascii_uppercase();
        if is_multiple && cleaned.len() > 1 && !cleaned.contains(',') {
            let parts: Vec<String> = cleaned
                .chars()
                .filter(|c| c.is_ascii_alphabetic())
                .map(|c| c.to_string())
                .collect();
            if !parts.is_empty() {
                return parts.join(",");
            }
        }
        return cleaned;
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
                    .join(" | ")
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

fn parse_last_submissions_map(payload: &Value, pta_type: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Some(submission) = payload.get("submission") else {
        return map;
    };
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
        let answer = extract_submission_detail_answer(detail, pta_type);
        if !answer.trim().is_empty() {
            map.insert(problem_id.to_string(), answer);
        }
    }
    map
}

fn parse_pta_choices(item: &Value) -> Option<Value> {
    let raw_choices = item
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
        .and_then(Value::as_array)?;

    if raw_choices.is_empty() {
        return None;
    }

    let options: Vec<Value> = raw_choices
        .iter()
        .enumerate()
        .map(|(idx, choice)| {
            if let Some(text) = choice.as_str() {
                json!({ "id": option_id_for_index(idx), "text": text.trim() })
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
                    .trim();
                json!({ "id": id, "text": text })
            }
        })
        .collect();
    Some(Value::Array(options))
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
            return answers.join(" | ");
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
                return parts.join(" | ");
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
        // PTA 实测 memoryLimit 单位为 KB（如 65536 = 64 MB）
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

pub(crate) fn parse_pta_problem_value(
    item: &Value,
    fallback_type: &str,
    standard_answers: &HashMap<String, String>,
    submission_answers: &HashMap<String, String>,
) -> Option<PtaImportedQuestion> {
    let pta_type = first_non_empty_str(item, &["type", "problemType"])
        .unwrap_or(fallback_type)
        .to_ascii_uppercase();
    let psp_id = first_non_empty_str(item, &["id"]).unwrap_or("");
    let label = first_non_empty_str(item, &["label"])
        .unwrap_or("")
        .to_string();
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

    let analysis =
        first_non_empty_str(item, &["analysis", "explanation", "solution"]).map(str::to_string);
    let raw_answer = item
        .get("answer")
        .or_else(|| item.get("standardAnswer"))
        .or_else(|| item.get("referenceAnswer"));

    let (qtype, options, inline_answer) = match pta_type.as_str() {
        "TRUE_OR_FALSE" => (
            "boolean",
            None,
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
            ("fill", None, parse_pta_fill_answer(item))
        }
        "PROGRAMMING" | "FUNCTION" | "CODE_COMPLETION" | "SUBJECTIVE" => {
            append_code_metadata(&mut stem, item);
            let ans = raw_answer
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            ("short", None, ans)
        }
        _ => return None,
    };

    let (answer, answer_source) = if !inline_answer.trim().is_empty() {
        (inline_answer, "standard")
    } else if let Some(std_ans) = standard_answers
        .get(psp_id)
        .filter(|s| !s.trim().is_empty())
    {
        (std_ans.clone(), "standard")
    } else if let Some(sub_ans) = submission_answers
        .get(psp_id)
        .filter(|s| !s.trim().is_empty())
    {
        (sub_ans.clone(), "submission")
    } else {
        (String::new(), "none")
    };

    let missing_answer = answer.trim().is_empty();
    Some(PtaImportedQuestion {
        question: CreateQuestionInput {
            r#type: qtype.to_string(),
            content: stem,
            options,
            answer,
            analysis,
        },
        pta_type,
        label,
        missing_answer,
        answer_source: answer_source.to_string(),
    })
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
pub async fn pta_open_login_window(app: AppHandle) -> Result<PtaWindowStatus, AppError> {
    if let Some(win) = app.get_webview_window(PTA_WINDOW_LABEL) {
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(inspect_pta_window(&app));
    }

    let url = Url::parse(PTA_DASHBOARD_URL)
        .map_err(|e| AppError::config(format!("PTA 登录地址无效: {e}")))?;
    WebviewWindowBuilder::new(&app, PTA_WINDOW_LABEL, WebviewUrl::External(url))
        .title("PTA 登录与题集浏览 - QuestPilot")
        .inner_size(1160.0, 820.0)
        .center()
        .on_navigation(|target| matches!(target.scheme(), "http" | "https"))
        .build()
        .map_err(|e| pta_internal_error(format!("打开 PTA 登录窗口失败: {e}")))?;

    Ok(inspect_pta_window(&app))
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
pub async fn pta_get_session_status(app: AppHandle) -> Result<PtaWindowStatus, AppError> {
    Ok(inspect_pta_window(&app))
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
pub async fn pta_close_login_window(app: AppHandle) -> Result<SuccessResult, AppError> {
    if let Some(win) = app.get_webview_window(PTA_WINDOW_LABEL) {
        let _ = win.close();
    }
    Ok(SuccessResult::ok())
}

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
pub async fn pta_list_problem_sets(app: AppHandle) -> Result<Vec<PtaProblemSetSummary>, AppError> {
    let cookie_header = build_cookie_header(&app)?;
    let client = shared_pta_client()?;
    let url = format!(
        "{PTA_ORIGIN}/api/problem-sets?filter=%7B%7D&page=0&limit=50&order_by=END_AT&asc=false"
    );
    let (code, maybe_json) =
        fetch_pta_json(client, &url, &cookie_header, PTA_DASHBOARD_URL).await?;
    if code.as_u16() == 401 || code.as_u16() == 403 {
        return Err(pta_network_error(
            "PTA 登录状态已失效，请在登录窗口重新登录后重试",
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

#[tauri::command(rename_all = "camelCase")]
#[specta::specta]
pub async fn pta_fetch_problem_set(
    app: AppHandle,
    problem_set_url_or_id: Option<String>,
) -> Result<PtaFetchResult, AppError> {
    let status = inspect_pta_window(&app);
    let problem_set_id = problem_set_url_or_id
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .and_then(extract_problem_set_id)
        .or(status.problem_set_id)
        .ok_or_else(|| {
            AppError::config(
                "未识别到有效的 PTA 题集 ID，请在登录窗口打开目标题集，或粘贴 pintia.cn 题集链接/数字 ID",
            )
        })?;

    let cookie_header = build_cookie_header(&app)?;
    let client = shared_pta_client()?;
    let referer = format!("{PTA_ORIGIN}/problem-sets/{problem_set_id}/exam/overview");
    let mut warnings = Vec::new();
    let mut questions = Vec::new();
    let mut skipped_count: u32 = 0;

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
                "PTA 拒绝访问题集 {problem_set_id}（HTTP {code}），请先在登录窗口打开该题集确认有访问权限或完成安全验证"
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
                "PTA 拒绝访问题集 {problem_set_id}（HTTP {code}），请先在登录窗口打开该题集确认有访问权限或完成安全验证"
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
                "已达到单次导入上限 {MAX_TOTAL_PROBLEMS} 题，其余已截断"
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
        let submission_answers = if let Some(eid) = exam_id.as_deref()
            && !is_code_list_type
        {
            match fetch_pta_json(
                client,
                &format!(
                    "{PTA_ORIGIN}/api/exams/{eid}/problem-sets/{problem_set_id}/last-submissions?problem_type={ptype}"
                ),
                &cookie_header,
                &referer,
            )
            .await
            {
                Ok((code, Some(json))) if code.is_success() => {
                    parse_last_submissions_map(&json, &ptype)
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
                            per_item_sub = parse_last_submissions_map(&sjson, &ptype);
                        }
                    }
                }

                let target_item = detail_owned.as_ref().unwrap_or(raw_item);
                let active_sub = if per_item_sub.is_empty() {
                    &submission_answers
                } else {
                    &per_item_sub
                };
                if let Some(parsed) =
                    parse_pta_problem_value(target_item, &ptype, &standard_answers, active_sub)
                {
                    questions.push(parsed);
                } else {
                    skipped_count = skipped_count.saturating_add(1);
                }
            }
            if !is_code_list_type || item_count < PAGE_LIMIT as usize {
                break;
            }
        }
    }

    let sub_filled = questions
        .iter()
        .filter(|q| q.answer_source == "submission")
        .count();
    if sub_filled > 0 {
        warnings.push(format!(
            "其中 {sub_filled} 道题因 PTA 未公开标准答案，已暂填你的最近提交记录，请核对正误后导入"
        ));
    }
    let missing_count = questions.iter().filter(|q| q.missing_answer).count();
    if missing_count > 0 {
        warnings.push(format!(
            "有 {missing_count} 道题暂无答案（PTA 未开放且无提交记录），可在导入前手动补全"
        ));
    }

    Ok(PtaFetchResult {
        problem_set_id,
        title,
        questions,
        warnings,
        skipped_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_numeric_id_only_from_valid_ids_or_pintia_urls() {
        assert_eq!(
            extract_problem_set_id("1910154753397223424").as_deref(),
            Some("1910154753397223424")
        );
        assert_eq!(
            extract_problem_set_id(
                "https://pintia.cn/problem-sets/1910154753397223424/exam/problems/type/7"
            )
            .as_deref(),
            Some("1910154753397223424")
        );
        assert_eq!(
            extract_problem_set_id("https://www.pintia.cn/exams/123456/overview").as_deref(),
            Some("123456")
        );
        assert!(extract_problem_set_id("https://evil.example/problem-sets/123456").is_none());
        assert!(extract_problem_set_id("abc-123").is_none());
        assert!(extract_problem_set_id("").is_none());
    }

    #[test]
    fn parses_live_pta_schemas_including_blank_indices_kb_memory_and_last_submissions() {
        let std_empty = HashMap::new();

        let tf_sub = parse_last_submissions_map(
            &json!({
                "submission": {
                    "submissionDetails": [{
                        "problemSetProblemId": "tf-1",
                        "trueOrFalseSubmissionDetail": { "answer": "TRUE" }
                    }]
                }
            }),
            "TRUE_OR_FALSE",
        );
        let tf = parse_pta_problem_value(
            &json!({
                "id": "tf-1",
                "type": "TRUE_OR_FALSE",
                "content": "使用函数，能够减少重复代码。",
                "description": "使用函数，能够减少重复代码。"
            }),
            "",
            &std_empty,
            &tf_sub,
        )
        .unwrap();
        assert_eq!(tf.question.r#type, "boolean");
        assert_eq!(tf.question.answer, "正确");
        assert_eq!(tf.answer_source, "submission");

        let single_std = parse_standard_answers_map(
            &json!({
                "submissionDetailByProblemSetProblemId": {
                    "mc-1": { "multipleChoiceSubmissionDetail": { "answer": "C" } }
                }
            }),
            "MULTIPLE_CHOICE",
        );
        let single = parse_pta_problem_value(
            &json!({
                "id": "mc-1",
                "type": "MULTIPLE_CHOICE",
                "description": "使用matplotlib绘制条形图，使用的函数是（）。",
                "problemConfig": {
                    "multipleChoiceProblemConfig": {
                        "choices": ["scatter()", "plot()", "bar()", "grid()"]
                    }
                }
            }),
            "",
            &single_std,
            &std_empty,
        )
        .unwrap();
        assert_eq!(single.question.r#type, "single");
        assert_eq!(single.question.answer, "C");
        assert_eq!(single.answer_source, "standard");
        assert_eq!(
            single.question.options.unwrap().as_array().unwrap().len(),
            4
        );

        let multi_sub = parse_last_submissions_map(
            &json!({
                "submission": {
                    "submissionDetails": [{
                        "problemSetProblemId": "mm-1",
                        "multipleChoiceMoreThanOneAnswerSubmissionDetail": { "answers": ["C", "A"] }
                    }]
                }
            }),
            "MULTIPLE_CHOICE_MORE_THAN_ONE_ANSWER",
        );
        let multi = parse_pta_problem_value(
            &json!({
                "id": "mm-1",
                "type": "MULTIPLE_CHOICE_MORE_THAN_ONE_ANSWER",
                "description": "下列关于ndarray的说法正确的是：",
                "problemConfig": {
                    "multipleChoiceMoreThanOneAnswerProblemConfig": {
                        "choices": ["a", "b", "c", "d"]
                    }
                }
            }),
            "",
            &std_empty,
            &multi_sub,
        )
        .unwrap();
        assert_eq!(multi.question.r#type, "multiple");
        assert_eq!(multi.question.answer, "A,C");

        let fill_sub = parse_last_submissions_map(
            &json!({
                "submission": {
                    "submissionDetails": [{
                        "problemSetProblemId": "fb-1",
                        "fillInTheBlankSubmissionDetail": { "answers": ["numpy", "np"] }
                    }]
                }
            }),
            "FILL_IN_THE_BLANK",
        );
        let fill = parse_pta_problem_value(
            &json!({
                "id": "fb-1",
                "type": "FILL_IN_THE_BLANK",
                "description": "“>>> import numpy as np“中是模块，是别名。",
                "problemConfig": {
                    "fillInTheBlankProblemConfig": {
                        "blanks": [
                            { "index": 25 },
                            { "index": 29 }
                        ]
                    }
                }
            }),
            "",
            &std_empty,
            &fill_sub,
        )
        .unwrap();
        assert_eq!(fill.question.r#type, "fill");
        assert_eq!(
            fill.question.content,
            "“>>> import numpy as np“中 ___ 是模块， ___ 是别名。"
        );
        assert_eq!(fill.question.answer, "numpy | np");

        let prog = parse_pta_problem_value(
            &json!({
                "id": "pg-1",
                "type": "PROGRAMMING",
                "title": "布尔索引使用测试",
                "description": "输出数组切片",
                "problemConfig": {
                    "programmingProblemConfig": {
                        "timeLimit": 400,
                        "memoryLimit": 65536,
                        "exampleTestDatas": [
                            { "input": "BABA", "output": "[177 170]" }
                        ]
                    }
                }
            }),
            "",
            &std_empty,
            &std_empty,
        )
        .unwrap();
        assert_eq!(prog.question.r#type, "short");
        assert!(prog.question.content.contains("400 ms"));
        assert!(prog.question.content.contains("64 MB"));
        assert!(prog.question.content.contains("BABA"));
        assert_eq!(prog.answer_source, "none");
        assert!(prog.missing_answer);
    }

    #[test]
    fn parses_problem_summaries_types_with_fallback() {
        let types = extract_problem_types(&json!({
            "summaries": {
                "TRUE_OR_FALSE": { "total": 5, "totalScore": 5 },
                "MULTIPLE_CHOICE": { "total": 0, "totalScore": 0 },
                "PROGRAMMING": { "total": 2, "totalScore": 10 }
            }
        }));
        assert!(types.contains(&"TRUE_OR_FALSE".to_string()));
        assert!(types.contains(&"PROGRAMMING".to_string()));
        assert!(!types.contains(&"MULTIPLE_CHOICE".to_string()));

        let fallback = extract_problem_types(&json!({}));
        assert_eq!(fallback.len(), KNOWN_PTA_TYPES.len());
    }
}
