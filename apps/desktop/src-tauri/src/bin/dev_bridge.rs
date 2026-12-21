//! QuestPilot 开发态本地 HTTP 桥启动入口。
//!
//! 启动后监听 `127.0.0.1:38422`（可通过 `--port` 或 `QP_DEV_BRIDGE_PORT` 覆盖），
//! 供 `pnpm run dev` 在普通浏览器 / IDE 内置浏览器中直连真实 SQLite 与 Rust 后端。

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use qp_store::legacy_database_candidates;
use questpilot_tauri_lib::dev_bridge::{
    DEFAULT_DEV_BRIDGE_PORT, build_router, resolve_default_db_path,
};
use questpilot_tauri_lib::state::AppState;
use tokio::net::TcpListener;

struct CliOptions {
    port: u16,
    db_path: PathBuf,
}

fn parse_cli_options() -> CliOptions {
    let mut port = std::env::var("QP_DEV_BRIDGE_PORT")
        .ok()
        .and_then(|v| v.parse::<u16>().ok())
        .unwrap_or(DEFAULT_DEV_BRIDGE_PORT);
    let mut db_path = resolve_default_db_path();

    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--port" => {
                if let Some(val) = args.next()
                    && let Ok(parsed) = val.parse::<u16>()
                {
                    port = parsed;
                }
            }
            "--db" => {
                if let Some(val) = args.next()
                    && !val.trim().is_empty()
                {
                    db_path = PathBuf::from(val);
                }
            }
            _ => {}
        }
    }

    CliOptions { port, db_path }
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let opts = parse_cli_options();
    if let Some(parent) = opts.db_path.parent()
        && let Err(err) = std::fs::create_dir_all(parent)
    {
        eprintln!("创建数据库目录 {} 失败: {err}", parent.display());
        std::process::exit(1);
    }

    let candidates = legacy_database_candidates(&opts.db_path);
    let state = match AppState::initialize(opts.db_path.clone(), &candidates).await {
        Ok(state) => Arc::new(state),
        Err(err) => {
            eprintln!("初始化 QuestPilot 开发态 HTTP 桥数据库失败: {err}");
            std::process::exit(1);
        }
    };

    let addr = SocketAddr::from(([127, 0, 0, 1], opts.port));
    let listener = match TcpListener::bind(addr).await {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("绑定本地回环端口 {addr} 失败: {err}");
            std::process::exit(1);
        }
    };

    tracing::info!(
        endpoint = %format!("http://{addr}"),
        db_path = %opts.db_path.display(),
        local_bert = cfg!(feature = "local-bert"),
        embedded_typst = cfg!(feature = "embedded-typst"),
        "QuestPilot 开发态本地 HTTP 桥已就绪"
    );

    let router = build_router(state);
    if let Err(err) = axum::serve(listener, router)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
            tracing::info!("收到 Ctrl+C，正在关闭 QuestPilot 开发态 HTTP 桥...");
        })
        .await
    {
        eprintln!("开发态 HTTP 桥运行异常: {err}");
        std::process::exit(1);
    }
}
