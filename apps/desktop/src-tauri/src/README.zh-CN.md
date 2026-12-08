[English](./README.md) | **中文**

# Tauri 后端源码说明（v3）

基于 Rust（edition 2024）与 Tauri 2.x 的六边形工作区桌面适配层，业务核心拆分为 `qp-domain`、`qp-app` 与 `qp-store` 三个独立 crate。

## 工作区与目录结构

```text
crates/
├── qp-domain/                # 零 IO 领域核心：QuestionKind 判别联合、AppError/ErrorCode、BLAKE3 查重、纯函数判分与 FSRS 复习状态
├── qp-app/                   # 异步 Ports Trait 与 AppServices 用例编排（零 SQL、零 Tauri 依赖）
└── qp-store/                 # sqlx 0.8 WAL 连接池、嵌入式迁移、v1.9 无损升级器、broadcast 实时变更流、OS 密钥库

apps/desktop/src-tauri/src/
├── lib.rs                    # 应用入口：AppState 启动初始化、DragDrop 路径授权钩子、tauri-specta 命令/事件注册
├── main.rs                   # 二进制入口：调用 questpilot_tauri_lib::run()
├── state.rs                  # 全局状态：Arc<SqliteStore>、AppServices、变更广播发送器、AuthorizedPathRegistry
├── security.rs               # 文件路径白名单与快照目录围栏（防御任意路径读写与目录穿越）
├── ai.rs                     # 多服务商 AI HTTP 客户端（reqwest + rustls）
├── csv_tools.rs              # CSV 模板生成 / 解析 / 导出工具
├── toml_tools.rs             # TOML 批量导题解析器
└── commands/                 # 全异步薄层 #[tauri::command] #[specta::specta] 处理器
    ├── mod.rs
    ├── question_bank.rs
    ├── question.rs           # 题目 CRUD、检索、查重、回收站列表/恢复、编辑修订历史
    ├── practice.rs
    ├── wrong_book.rs
    ├── stats.rs              # 看板统计、db_health_status、db_list_changes_since、db_subscribe_changes、db_create_snapshot
    ├── settings.rs           # 主题、语言、错题阈值、脱敏 API 配置与旧版 Electron 数据库迁移
    ├── prompt_chat.rs
    ├── draft.rs
    ├── ai_cmd.rs
    ├── csv.rs
    ├── toml.rs
    └── icon.rs
```

## 类型绑定与验证

- 由 `tauri-specta` 自动导出的 TypeScript 契约位于 `packages/bindings/src/index.ts`。
- 导出与漂移检查：
  ```pwsh
  pnpm run bindings:export
  git diff --exit-code packages/bindings/src/index.ts
  ```
- 运行全工作区测试：
  ```pwsh
  cargo test --workspace
  ```

完整架构约束与设计决策详见 [../ARCHITECTURE.md](../ARCHITECTURE.md) 与 [docs/architecture/target-architecture-v3.md](../../../../docs/architecture/target-architecture-v3.md)。
