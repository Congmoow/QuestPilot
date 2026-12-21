//! 统一的宿主级 `reqwest::Client` 池工厂，集中管理连接复用、超时与重定向策略，
//! 避免各命令模块重复维护分散的 `OnceLock<reqwest::Client>` 单例。

use std::sync::OnceLock;
use std::time::Duration;

use qp_domain::AppError;

/// 通用禁重定向客户端（25s 连接超时），供 AI 请求与 AI 安全流式代理共用。
pub fn shared_no_redirect_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(25))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|e| format!("创建 HTTP 客户端失败: {e}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// PTA API 专用客户端（15s 连接超时、25s 总超时、禁止重定向）。
pub fn shared_pta_client() -> Result<&'static reqwest::Client, AppError> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(15))
                .timeout(Duration::from_secs(25))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|e| format!("创建 PTA 请求客户端失败: {e}"))
        })
        .as_ref()
        .map_err(|msg| AppError::network(msg.clone()))
}

/// 语义模型大文件下载客户端（15s 连接超时、600s 总超时、最多 10 跳重定向）。
pub fn shared_model_download_client() -> Result<&'static reqwest::Client, AppError> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(15))
                .timeout(Duration::from_secs(600))
                .redirect(reqwest::redirect::Policy::limited(10))
                .user_agent("QuestPilot/2.0")
                .build()
                .map_err(|e| format!("初始化下载客户端失败: {e}"))
        })
        .as_ref()
        .map_err(|msg| AppError::network(msg.clone()))
}

/// GitHub Release 更新检测客户端（10s 连接超时、禁止重定向）。
pub fn shared_update_api_client() -> Result<&'static reqwest::Client, AppError> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .redirect(reqwest::redirect::Policy::none())
                .user_agent(format!("QuestPilot/{}", env!("CARGO_PKG_VERSION")))
                .build()
                .map_err(|e| format!("初始化更新检测客户端失败: {e}"))
        })
        .as_ref()
        .map_err(|msg| AppError::network(msg.clone()))
}

/// 安装包下载客户端（按是否允许本地回环测试分离单例，并由调用方注入逐跳校验重定向策略）。
pub fn shared_update_download_client(
    allow_local_http: bool,
    build_policy: fn(bool) -> reqwest::redirect::Policy,
) -> Result<&'static reqwest::Client, AppError> {
    let build = |local: bool| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .redirect(build_policy(local))
            .user_agent(format!("QuestPilot/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| format!("初始化下载客户端失败: {e}"))
    };

    if allow_local_http {
        static TEST_CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
        TEST_CLIENT
            .get_or_init(|| build(true))
            .as_ref()
            .map_err(|msg| AppError::network(msg.clone()))
    } else {
        static PROD_CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
        PROD_CLIENT
            .get_or_init(|| build(false))
            .as_ref()
            .map_err(|msg| AppError::network(msg.clone()))
    }
}
