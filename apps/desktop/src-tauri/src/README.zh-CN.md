[English](./README.md) | **中文**

# Tauri 后端源码说明（v3）

基于 Rust（edition 2024）与 Tauri 2.x 的六边形工作区桌面适配层，业务核心拆分为 `qp-domain`、`qp-app` 与 `qp-store` 三个独立 crate。

## 工作区与目录结构

```text
crates/
├── qp-domain/                # 零 IO 领域核心：QuestionKind 判别联合、AppError/ErrorCode、BLAKE3 查重、纯函数判分与 FSRS 复习状态
├── qp-app/                   # 异步 Ports Trait 与 AppServices 用例编排（零 SQL、零 Tauri 依赖）
├── qp-store/                 # sqlx 0.8 WAL 连接池、嵌入式迁移、v1.9 无损升级器、broadcast 实时变更流、OS 密钥库
└── qp-ingest/                # 文档提取、CSV 导入导出与 TOML 题库解析

apps/desktop/src-tauri/src/
├── lib.rs                    # 应用入口：AppState 启动初始化、DragDrop 路径授权钩子、tauri-specta 命令/事件注册
├── main.rs                   # 二进制入口：调用 questpilot_tauri_lib::run()
├── state.rs                  # 连接池与应用服务的装配、换库和共享配置锁
├── change_feed.rs            # 分页回放、积压恢复与全量刷新
├── dev_bridge/dispatch.rs    # 基于注册表的开发桥命令分发
├── security.rs               # 文件路径白名单与快照目录围栏（防御任意路径读写与目录穿越）
├── ai/                       # 协议适配、传输、响应解包和导题、对话、判卷用例
├── http_client.rs            # 按用途复用 HTTP 客户端
└── commands/                 # 全异步薄层 #[tauri::command] #[specta::specta] 处理器
    ├── mod.rs
    ├── question_bank.rs
    ├── question.rs           # 题目 CRUD、检索、查重、回收站列表/恢复、编辑修订历史
    ├── knowledge.rs          # 知识点、关联与掌握度
    ├── review.rs             # FSRS 复习与优化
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
  pnpm run bindings:check
  pnpm run test:api-contract
  ```
- 运行全工作区测试：
  ```pwsh
  cargo test --locked --workspace
  pnpm run test:bridge
  ```

完整架构约束与设计决策详见 [../ARCHITECTURE.md](../ARCHITECTURE.md) 与 [docs/architecture/target-architecture-v3.md](../../../../docs/architecture/target-architecture-v3.md)。
