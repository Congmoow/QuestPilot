# 数据库迁移机制

## 目标

数据库结构变更必须可追踪、可重复执行且对既有用户数据无损。当前运行时为 **Tauri 2 + `sqlx` SQLite**，所有迁移脚本统一存放在 `crates/qp-store/migrations/` 并由 `sqlx::migrate!("./migrations")` 编译期嵌入。

## 当前迁移清单

| 版本 | 迁移文件 | 含义 |
| --- | --- | --- |
| `0001` | `0001_v2_core_schema.sql` | v2 核心业务表与索引（题库、题目、修订历史、知识点、掌握度、练习记录、作答事件、FSRS 复习状态、Prompt、对话线程、设置、操作日志、`change_log`）。 |
| `0002` | `0002_m6_fts_and_embeddings.sql` | `questions_fts`（FTS5 trigram 虚拟表与同步触发器）及 `question_embeddings` 语义向量缓存表。 |
| `0003` | `0003_attempts_answered_at_index.sql` | `attempts(answered_at)` 索引，优化学习活跃度热力图与时间窗口查询。 |
| `0004` | `0004_chat_attachments_and_change_log_meta.sql` | `chat_attachments` / `chat_thread_attachments` 附件外置表与 `change_log_meta` 游标水位表。 |
| `0005` | `0005_knowledge_point_sources.sql` | 为 `knowledge_points` 与 `question_knowledge_points` 增加 `source` 来源列（`manual` / `auto_ai` / `auto_local`）及联合索引。 |

## 元数据表与校验规则

`sqlx::migrate!` 自动创建并维护 `_sqlx_migrations` 元数据表，记录每条迁移的版本号、描述、执行时间与 **SHA-384 校验和**。

- 启动初始化（`crates/qp-store/src/upgrade.rs`）前先校验 `PRAGMA quick_check` 与旧版 v1.9.x 升级路径，随后执行 `MIGRATOR.run(&pool)`。
- **严禁修改已发布迁移文件**（哪怕空格或注释变更都会改变校验和，导致已有用户数据库启动时报 `VersionMismatch`）。
- 如需修复既有结构，必须追加新版本号文件（例如 `0006_*.sql`）。

## 新增迁移步骤

1. 在 `crates/qp-store/migrations/` 新增单调递增编号的 `.sql` 文件（UTF-8 无 BOM）。
2. 确保迁移 SQL 仅依赖既有结构并在空库与旧库上均可无损升级。
3. 在 `crates/qp-store/tests/` 补充迁移升级与回归集成测试。
4. 运行 `cargo test -p qp-store --locked` 验证全量迁移与业务测试通过，并更新本文档清单表。

## 旧库升级与回滚策略

- 桌面端不提供自动降级迁移；结构变更只向前演进。
- 涉及破坏性结构调整或旧版 Electron 库替换前，通过 `upgrade::create_snapshot`（先写入同目录临时文件并校验再原子替换）保留安全快照于 `<appData>/backups/`。

## 当前测试覆盖

- 全量存储与迁移集成测试：`cargo test -p qp-store --locked`
- 工作区全量 Rust 测试：`pnpm run test:rust`
