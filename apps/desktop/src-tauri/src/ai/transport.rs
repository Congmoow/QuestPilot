//! AI 请求发送、超时和上游错误转换。模型协议与具体业务用例都无需持有 HTTP 客户端。

use std::time::Duration;

use serde_json::Value;

use super::AiRequest;
use super::protocol::build_reqwest_headers;
use super::response::parse_api_response;

pub(super) const DEFAULT_TIMEOUT_SECS: u64 = 60;
pub(super) const VISION_TIMEOUT_SECS: u64 = 120;

fn format_http_error(
    status: reqwest::StatusCode,
    raw_text: &str,
    parsed_json: Option<&Value>,
    redact_body: bool,
) -> String {
    // 连接测试的上游错误正文可能回显请求头或地址。只保留状态码及本地生成的建议。
    if redact_body {
        let help = match status.as_u16() {
            401 | 403 => "请检查 API Key 及模型访问权限",
            404 => "请检查 API 地址及模型名称",
            429 => "请求受限，请检查额度或稍后重试",
            _ => "请检查服务配置或稍后重试",
        };
        return format!("API 请求失败（状态码 {status}），{help}");
    }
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
        return message.to_string();
    }

    let snippet = raw_text.trim();
    if !snippet.is_empty() {
        let preview: String = snippet.chars().take(240).collect();
        return format!("API 请求失败（状态码 {status}）：{preview}");
    }
    format!("API 请求失败，状态码：{status}")
}

pub(crate) async fn send_request(request: &AiRequest) -> Result<Value, String> {
    send_request_with_options(request, DEFAULT_TIMEOUT_SECS, false).await
}

pub(crate) async fn send_request_with_timeout(
    request: &AiRequest,
    timeout_secs: u64,
) -> Result<Value, String> {
    send_request_with_options(request, timeout_secs, false).await
}

pub(crate) async fn send_request_with_options(
    request: &AiRequest,
    timeout_secs: u64,
    redact_error_body: bool,
) -> Result<Value, String> {
    let client = crate::http_client::shared_no_redirect_client()?;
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
        .map_err(|error| format!("网络请求失败: {}", error.without_url()))?;
    let status = response.status();
    let raw_text = response
        .text()
        .await
        .map_err(|error| format!("读取响应内容失败: {}", error.without_url()))?;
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
    parse_api_response(data, request.provider.as_str(), request.expect_json).map_err(|error| {
        if redact_error_body {
            "连接测试未收到有效的模型响应，请检查服务配置".to_string()
        } else {
            error
        }
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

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

        let long_msg = format!("rejected artificial-key-for-error\n\r\t{}", "x".repeat(200));
        let json_err = json!({ "error": { "message": long_msg } });
        let sanitized =
            format_http_error(reqwest::StatusCode::UNAUTHORIZED, "", Some(&json_err), true);
        assert!(!sanitized.contains('\n'));
        assert!(!sanitized.contains('\r'));
        assert!(sanitized.contains("401"));
        assert!(!sanitized.contains("artificial-key-for-error"));
        assert!(sanitized.chars().count() < 160);
    }
}
