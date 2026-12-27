# QuestPilot 架构评审报告

> 评审日期：2026-12-21　｜　评审基线：`c53e119`（main）　｜　性质：只读静态评审，未修改业务代码
> 评审范围：`crates/*`（7 个 crate）、`apps/desktop/src-tauri`（72 个 Rust 文件）、`apps/desktop/src`（136 个 TS/TSX 文件）、`packages/bindings`、迁移与架构文档

## 0. 评审团队与分工

| 角色 | 关注范围 | 核心问题 |
|---|---|---|
| 后端分层与依赖审查员 | `crates/*`、Cargo 依赖图、Ports/Services/Store | 分层是否成立、端口是否可替换、领域规则是否下沉 |
| Tauri 宿主与命令层审查员 | `apps/desktop/src-tauri/src/**` | 命令层是否只是薄适配、状态与重逻辑是否收口 |
| 前端架构与模块边界审查员 | `apps/desktop/src/**` | 分层依赖方向、跨 feature 耦合、Hook/组件职责 |
| 跨层契约与扩展性审查员 | bindings、API、错误模型、迁移、扩展点、测试与文档 | 单一事实源、扩展成本、变更流与可维护性 |

四份独立报告完成后，由主评审对关键证据逐条交叉验证（行号、导入关系、计数均经仓库实查），合并去重后形成本报告。

---

## 1. 总体结论

**架构方向正确，但“形式分层”多于“实质解耦”。** Rust 侧 crate 依赖图单向无环、`qp-domain` 真正零 IO、134 个命令中约 72 个函数体 ≤8 行、tauri-specta 已生成 134 个命令的 TS 绑定——这些都是扎实的基础。但解耦停在 crate 边界：进入 crate 内部后，`SqliteStore` 以单一类型实现全部 13 个 Port（82 个方法、3982 行），`AppServices` 94 个方法多为透传，宿主 `AppState` 持有 9 类职责并直接暴露 `SqliteStore`；前端基础层反向依赖 features 并形成真实模块环，`api/types.ts` 又手写了一套与 bindings 同名的类型。

可以用一句话概括：**依赖方向大体正确，但职责边界没有落到“可独立替换、可独立测试、可独立演进”的粒度上。**

### 六维度评级

| 维度 | 评级 | 判断依据 |
|---|---|---|
| 层次结构解耦 | ★★★☆☆ (3/5) | crate 级无环、domain 零 IO；但宿主→store 存在旁路，前端 shared/components→features 反向依赖 |
| 模块职责边界 | ★★☆☆☆ (2/5) | `SqliteStore`/`AppServices`/`AppState`/`ai.rs`/`useAiImport`/`useAiChat` 均为一域多责的上帝模块 |
| 依赖方向与循环依赖 | ★★☆☆☆ (2/5) | 后端存在 `store.rs ↔ knowledge_auto.rs` 模块互引；前端存在 3 组 feature 环 + Layout 主题环 + `lib↔api` 类型环 |
| 接口抽象 | ★★☆☆☆ (2/5) | `StoreBackend` 聚合 82 方法导致无任何 fake；IPC 仍有 `Value` 泄漏；provider 协议无 trait |
| 扩展性 | ★★☆☆☆ (2/5) | 新增 provider 改 3 处、新增导入格式改 5+ 处、新增题型跨 7+ 处、change_log 靠手工埋点 |
| 可维护性 | ★★★☆☆ (2.5/5) | 文档过期/矛盾、错误模型失真、测试重纯函数轻组件与契约、无分层门禁 |

### 值得保留的正面实践

- `qp-domain` 不依赖 sqlx/tokio/keyring，FSRS-5/BKT/判分/去重为纯函数并带 proptest。
- crate 依赖图 `qp-domain ← qp-app ← qp-store / qp-mcp` 单向无环，`qp-mcp` 通过 `qp-app` 复用应用层。
- `tauri-specta` 自动导出 134 个命令的 TS 绑定，并有 `bindings:check` 漂移检查。
- `AppState` 中命令普遍走 `state.services()`（出现 108 次），宿主内零 `sqlx::`。
- `quizSessionMachine` 仅依赖 xstate + 纯函数，可独立单测；updater 的 `*_with_base` 纯函数拆分是可复用样板。

---

## 2. 问题总览

严重度定义：**P0** = 结构性缺陷，已造成或必然造成回归面/漂移；**P1** = 明确的边界破坏或扩展瓶颈；**P2** = 一致性与治理问题。
来源：A=后端、B=宿主、C=前端、D=跨层契约。

### P0（7 项）

| 编号 | 维度 | 标题 | 来源 |
|---|---|---|---|
| P0-1 | 职责边界/接口抽象 | `SqliteStore` 上帝仓储 + `StoreBackend` 聚合端口，无任何可替换实现 | A |
| P0-2 | 职责边界/依赖方向 | 业务规则下沉到 store 的 SQL 与聚类算法，阈值/默认值两处定义 | A |
| P0-3 | 层次解耦/接口抽象 | `AppState` 上帝对象，命令层绕过 `AppServices` 直连 `SqliteStore`/Port | B |
| P0-4 | 扩展性/可维护性 | `dev_bridge` 与 Tauri 命令双轨分发，行为漂移 | B |
| P0-5 | 层次解耦/循环依赖 | 前端基础层反向依赖 features，形成 `Layout ↔ SettingsDialog ↔ AppearanceSection` 环 | C |
| P0-6 | 层次解耦/循环依赖 | features 横向耦合 18 条边、3 组环，knowledge 成隐性编排层 | C |
| P0-7 | 接口抽象/契约 | bindings 并非唯一事实源：手写类型重复、`ApiConfig` 同名异义、校验失败静默吞掉 | C/D |

### P1（17 项）

| 编号 | 维度 | 标题 | 来源 |
|---|---|---|---|
| P1-1 | 接口抽象 | 跨 Port 写操作无事务边界（profile+密钥库、FSRS 参数优化、练习结算） | A |
| P1-2 | 依赖方向 | `store.rs ↔ knowledge_auto.rs` 模块级双向依赖，`_tx` 后门函数绕过 Port | A |
| P1-3 | 层次解耦 | `qp-ingest` 依赖 `sqlx` + `specta`，Anki 导出与 IPC DTO 归属错误 | A |
| P1-4 | 职责边界 | `AppServices` 94 方法多为透传，读路径带写副作用，时钟不可注入 | A |
| P1-5 | 职责边界 | `ai.rs`（1819 行）AI 全家桶，协议/鉴权/上下文/归一化多处重复 | B/A |
| P1-6 | 职责边界 | `web_collector*.rs`（82KB）窗口/COM/下载/解析混合，不可复用 | B |
| P1-7 | 职责边界/解耦 | `updater.rs`、`semantic_model.rs` 为宿主内下载器；6 处独立 HTTP Client；安全策略分散且元数据阻断重复 | B |
| P1-8 | 接口抽象 | 错误模型失真：`DomainError` 的 Validation/NotFound/Conflict 全标成 `"Database"`，`From<String>` 伪装数据库错误，前端靠 message | D/B |
| P1-9 | 接口抽象 | IPC 返回 `Value` 泄漏（AI/草稿/连接测试）+ `Question` 扁平 DTO 与 `QuestionRecord` 双轨 | D |
| P1-10 | 职责边界 | 前端上帝 Hook（`useAiImport` 1224 行、`useAiChat` 903 行）+ `Dashboard.tsx` 1308 行内嵌 7 个图表配置 | C |
| P1-11 | 接口抽象 | 数据访问未收口：3 处直连 `@tauri-apps/api/webview`、6 个组件直接 `useQuery`、`api/index.ts` 1236 行双导出风格、`browserDevRuntime.ts` 2118 行模拟双轨 | C |
| P1-12 | 扩展性 | Provider 目录两份且已漂移（15 vs 8，设置页把豆包/Kimi 等回退为 custom）；Rust/TS 多处硬编码 | C/D |
| P1-13 | 扩展性 | `change_log` 靠 32 处手工埋点，24 张表仅 9 张有事件来源 | D |
| P1-14 | 扩展性 | 新增导入格式无注册表：ingest 两份 match + 对话框 + 前端正则 + mock 共 5+ 处 | D |
| P1-15 | 扩展性 | 题型枚举跨 Rust/TS 7+ 处硬编码，新增题型无法被编译器完整发现 | D |
| P1-16 | 可维护性 | 测试金字塔断层：无组件测试、api-contract 仅 56 行、无错误映射测试、`integration.rs` 单文件 2466 行 | D/C |
| P1-17 | 可维护性 | 迁移文档与实现完全不符（`schema_migrations` vs `sqlx::migrate!`，引用的测试已不存在） | D |

### P2（10 项，合并简述）

| 编号 | 问题 | 证据 |
|---|---|---|
| P2-1 | `qp-domain` 52 处派生 `specta::Type`、错误含 Database/Migration、时间函数绑定 SQLite 文本格式 | `qp-domain/src/models.rs`、`error.rs:38,53`、`review.rs:194` |
| P2-2 | `study_context.rs` 约 10 次独立读无一致性快照、`unwrap_or_default` 吞错；SQL 列清单与行映射重复 | `qp-app/src/study_context.rs:121-123`、`store.rs:2588-2613` |
| P2-3 | Query key 已集中定义，但 20+ 处仍硬编码前缀失效，`useDbChangeSync` 维护第三份映射 | `useBanks.ts:38`、`useQuestions.ts:88`、`useDbChangeSync.ts:6-16` |
| P2-4 | practice 实际为共享域（wrong-book 复用 machine/判分/Quiz 组件），边界未显式化 | `WrongBookPractice.tsx:1`、`useWrongBook.ts:11-18` |
| P2-5 | 导航表在 `Layout.tsx` 与 `command-palette.tsx` 重复，题型元数据多处重复 | `Layout.tsx:167-180`、`command-palette.tsx:27-80` |
| P2-6 | i18n 仅 60 key、7 个文件使用，约 1499 行硬编码中文；无 import 边界门禁 | `messages/en.json`、`oxlint.json` |
| P2-7 | MCP 工具 `tools/list` 与 `match name` 双清单；Embedding 选择放在宿主命令层；排版模板 3 处 match | `qp-mcp/src/lib.rs:373-511`、`semantic_model.rs:437-466`、`qp-typeset/src/lib.rs:283,399,614` |
| P2-8 | settings key / semantic backend key 魔法字符串分散重复 | `ports.rs:20`、`secrets.rs:8`、`semantic_model.rs:32`、`state.rs:68` |
| P2-9 | 文档过期/矛盾：`release-gate.md` 仍写 `database/*.rs`/npm/1.6.7；`target-architecture-v3.md` 称 qp-ingest 支持 CSV/TOML/JSON，实际在宿主 `csv_tools.rs`/`toml_tools.rs` | `release-gate.md:32,62-80`、`target-architecture-v3.md:25` |
| P2-10 | 命令文件按历史而非领域归属（`review.rs` 21 个命令仅 4 个属 review）；转发类命令无契约测试 | `commands/review.rs`、`lib.rs:49-58` |

---

## 3. 关键发现详述

### P0-1　`SqliteStore` 上帝仓储 + `StoreBackend` 聚合端口

- **证据**：`crates/qp-store/src/store.rs:40-46` 定义 `SqliteStore { pool, health, change_tx, embedder }`；同一文件 13 处 `impl XxxPort for SqliteStore`（`store.rs:444,571,1528,1745,1996,2162,2215,2256,2371,2516,2574,2928,3812`），3982 行、127 处 `sqlx::query`；`crates/qp-app/src/ports.rs:342-377` 定义 `StoreBackend: BankPort + ... + SemanticPort` 及 blanket impl；`services.rs:161-164` 的 `AppServices` 只接受 `Arc<dyn StoreBackend>`；全仓 `impl .*Port for` 仅 `SqliteStore` 命中，没有任何内存 fake。
- **影响**：ISP 被违背——MCP 只需要 5 个只读查询、`study_context` 只需要约 8 个查询，却都拿到 82 个方法；`qp-app` 没有测试目录，所有服务层测试被迫穿透真实 SQLite；想加缓存装饰器或换存储需实现 82 个方法。
- **建议**：按聚合拆 `BankRepo / QuestionRepo / PracticeRepo / ReviewRepo / KnowledgeRepo / SemanticIndex / ChatRepo / MaintenanceRepo` 独立结构体，共用 `SqlitePool` 组合而非一个类型实现全部 Port；删除 `StoreBackend` 聚合，`AppServices` 按用例持有 1~3 个窄 `Arc<dyn XxxPort>`；为 `BankPort/QuestionPort/PracticePort` 在 `qp-app` 提供内存 fake，补首批用例单测；`SqliteStore::pool()` 降为 `pub(crate)`。

### P0-2　业务规则下沉到存储层

- **证据**：`store.rs:252-253` 直接计算 `next_in_wrong_book = !is_correct || (prev_in_wrong_book && next.consecutive_correct < safe_threshold)`；`store.rs:2683-2690` 在事务内重读设置并 `.unwrap_or(3)`；`store.rs:395-439` 内联 `COALESCE(ms.p_mastered, 0.2)`；`knowledge_auto.rs:12` 另定义 `BKT_INITIAL_MASTERY = 0.2`，`:256,329,444` 为约 260 行纯算法 TF-IDF/聚类。
- **影响**：`qp-domain` 已有 `apply_practice_outcome / update_bkt_mastery` 却未被 store 使用；默认阈值 3 在 `services.rs:412-416` 与 `store.rs:2683-2690` 两条解析路径，练习结算与 FSRS 评分可能不一致；纯算法无法在 domain 做属性测试。
- **建议**：领域层新增 `WrongBookPolicy`（`DEFAULT_THRESHOLD` + `decide(...)`）与 `BKT_INITIAL_MASTERY`；TF-IDF/聚类算法上移 `qp-domain::knowledge`（或独立 `qp-classify`），store 只保留事务外壳；`ReviewPort::submit_review_rating` 改为接收已解析的 `ReviewPolicy`，store 内禁止再读配置表。

### P0-3　`AppState` 上帝对象与宿主旁路

- **证据**：`apps/desktop/src-tauri/src/state.rs:20-30` 持有 9 个字段（`db_path`、`store: Arc<RwLock<Arc<SqliteStore>>>`、`secrets`、`change_tx`、`paths`、`mcp`、`ai_proxy_aborts`、`semantic_download_abort`、`last_checked_update`）；`state.rs:14` `use crate::commands::updater::VerifiedUpdateRelease`（状态层反向依赖命令层）；`state.rs:124-147` 暴露 `store_slot()/secrets_handle()/current_store()`；`commands/semantic_model.rs:137,394-396` 直接 `store.set_embedder` 与 `SettingsPort::get_setting`；`commands/stats.rs:102-105` 自行 `AppServices::new(...)`；`commands/settings.rs:5,234-238` 以 `qp_store::LegacyDatabaseStatus` 作为 IPC 返回类型。
- **影响**：文档宣称的"宿主 → AppServices 用例层"存在第二条依赖路径 `宿主 → qp-store → sqlx`；每加一个可取消长任务就要给 `AppState` 加字段与方法；单测需带真实 SQLite + keyring。
- **建议**：`AppState` 只保留 `services: Arc<AppServices>` 与宿主设施；拆出 `LegacyMigration / EmbedderManager / ProxyAbortRegistry / UpdateSession`；`SemanticPort` 增加管理方法或新增 `SemanticModelService`；迁移 DTO 定义在 `qp-app`/`qp-domain`；删除 `current_store()/store_slot()/secrets_handle()`，改为具名能力 `services()/semantic()/migration()/changes()`。

### P0-4　`dev_bridge` 双轨分发

- **证据**：`apps/desktop/src-tauri/src/dev_bridge.rs:360-1134` 的 `dispatch_command` 长 775 行、112 个 match 分支，覆盖 134 个命令中的 113 个；79 处直接 `state.services()` 重写参数解析与分页（如 `dev_bridge.rs:404-418` 重写 `question_get_by_bank_id` 的 clamp/total_pages，对照 `commands/question.rs:70-86`）；CSV/TOML/ingest/web_collector 等 21 个命令缺失或不支持。
- **影响**：命令名是字符串匹配，改名/改校验不触发编译错误；浏览器开发态与桌面态行为漂移，回归面翻倍。
- **建议**：把命令体抽为 `*_with_state`/用例函数，`dispatch_command` 全部委托；至少增加一致性测试断言"dispatch 命令集合 == `collect_commands!` 集合"；中期由注册清单宏或统一用例层生成分发。

### P0-5 / P0-6　前端分层环与横向耦合

- **证据（环 1）**：`shared/theme/ThemeContext.ts:3` 引用 `features/settings/components/SettingsDialog` 的 `SettingsTabId`；`components/Layout.tsx:23-27` 引 settings/updater 并提供 `ThemeContext.Provider`；`features/settings/components/AppearanceSection.tsx:9,11` 反向引用 `components/Layout` 与 `features/updater`；`components/ui/question-detail-sheet.tsx:5` 引用 `features/dashboard/hooks/useDashboard` 的 `parseUtcDate`；`shared/i18n/locale.tsx:2` 直接调 `api`。
- **证据（环 2）**：`features/ai-sdk/importStream.ts:4-8 → features/ai-import/utils/normalize`，而 `useAiImport.ts:25 → ai-sdk/importStream`；`useAiImport.ts:37 → web-collector/utils/normalizeExtracted.ts:3 → ai-import/utils/normalize`；`features/knowledge/aiTaxonomyRunner.ts:4 → ai-sdk/providerFactory`。`autoClassify` 被 ai-import、csv-import、dashboard、question-preview、questions 共 6 处调用；`useDashboard.ts:15` 在查询 hook 内触发知识点同步副作用；`useWrongBook.ts:11-18` 直接复用 practice 的 machine/判分 hook。
- **影响**：基础层无法独立复用与单测；任一模块改动产生连锁回归；`oxlint.json` 无 import 边界规则，分层全靠自觉。
- **建议**：`shared/theme` 自含 `ThemeProvider` 与持久化；`SettingsTabId` 下沉 `types/`；`openSettings/openUpdateDialog` 改为 app 级 UI 状态；`parseUtcDate` 移入 `lib/date`；`question-detail-sheet` 移回 `features/question-preview`；`knowledge` 升格为独立 domain 服务（显式命令入口）；practice 内核（machine + 判分 + Quiz UI）抽为共享 `domain/practice`；`ai-sdk` 只允许依赖 `api/lib`；`normalize` 纯函数下沉 `lib/`。

### P0-7　bindings 不是唯一事实源

- **证据**：`apps/desktop/src/api/types.ts:168-331` 手写 `DueReviewItem/SimilarQuestion/Prompt/ChatHistory/QuestionBank/ImportResult/WrongBookItem` 等，与 bindings 同名导出约 25 个；`types.ts:188` 的 `ApiConfig` 由 `ApiConfigSchema`（`schemas.ts:51-58`，6 字段）推出，而 bindings 的 `ApiConfig`（`packages/bindings/src/index.ts:330-335`）是 4 字段输入，实际对应 `PublicApiConfig`（`index.ts:684`）；`QuestionBankSchema` 同时接受 `questionCount` 与 `question_count`（`schemas.ts:45-46`）；`safeValidate` 失败仅 `console.warn` 并原样返回（`schemas.ts:175-185`）。
- **影响**：Rust 类型变更只要与手写形态"结构兼容"就不触发 TS 报错；Zod 默认剥离未知字段，漂移被静默吞掉；`bindings:check` 只检查生成文件自身。
- **建议**：`types.ts` 只 re-export bindings；确需视图模型用 `Omit<BindingX,...>` 并独立命名；Zod 仅用于不可信外部输入，并用 `satisfies z.ZodType<BindingType>` 约束；CI 增加"api 门面导出 vs bindings 命令清单"覆盖检查。

### P1 重点条目补充

- **P1-1 事务边界**：`services.rs:645-647` 连续三次 `set_setting`；`services.rs:981-983` 先删密钥后写 profiles；`services.rs:1164-1185` 优化 FSRS 参数时 `if let Ok(json_str) = serde_json::to_string(...)` 吞掉序列化失败。建议引入 `UnitOfWork/TxScope` 端口，SQLite 多写收进单事务，密钥库后置写入并显式补偿。
- **P1-2 模块互引**：`knowledge_auto.rs:10` `use crate::store::{SqliteStore, record_change_tx}` 并 `impl SqliteStore`；`store.rs:3144` 调用 `knowledge_auto::replay_bank_bkt_mastery_tx`；`chat_attachments` 以 `_tx` 函数直接吃 `&mut Transaction`。建议 `qp-store` 内部提供 `SqliteTx` 封装，禁止子模块互相 `impl SqliteStore`。
- **P1-3 crate 依赖失配**：`crates/qp-ingest/Cargo.toml` 含 `sqlx`、`specta`；`apkg.rs:7` 用 sqlx 生成 Anki `collection.anki2`；`lib.rs:30,38,48` 的 DTO 派生 `specta::Type`。建议 Anki 导出迁到 `qp-store`（或 `qp-export-anki`），IPC DTO 移至 `qp-app`/宿主。
- **P1-5 `ai.rs`**：1819 行内含供应商检测/协议转换（`691`、`825-877`、`1053`、`1090`）、HTTP 客户端与脱敏（`904-970`）、提示词（`105`、`1714-1758`）、输出解析与归一化（`733`、`1359-1630`）、判分（`384-608`）、分块（`787`）。`ai_proxy.rs:420-443` 另写一套鉴权头映射；`ai_cmd.rs:109-128` 与 `ai_proxy.rs:141-155` 复制上下文准备；`ai.rs:1559` 的 `normalize_fill_answer` 与 `qp-domain/src/grading.rs:112` 同名同义。建议拆 `ai/{protocol,prompt,parse,grade,http}.rs`，以 `trait ChatProtocol` 统一三协议供 `ai.rs` 与 `ai_proxy.rs` 共用。
- **P1-7 安全策略分散**：`ai_proxy.rs:259` 的 `FORBIDDEN_METADATA_HOSTS` 与 `web_collector.rs:163` 的 `BLOCKED_METADATA_HOSTS` 逐字重复并各自实现 IPv4/IPv6 阻断；另有 `updater.rs:302-381`、`media.rs:33-106`、`toml.rs:73-103`、`security.rs`；6 个位置各自维护 `OnceLock<Result<reqwest::Client, String>>`（`ai.rs:949`、`ai_proxy.rs:350`、`semantic_model.rs:291`、`updater.rs:487,505,518`、`web_collector_pta.rs:61`）；`web_collector.rs:43` 以进程级 `static COLLECTOR_ALLOW_CLOSE: AtomicBool` 控制窗口关闭。建议收敛为 `security::net` 与统一 HTTP Client 工厂。
- **P1-8 错误模型**：`qp-domain/src/error.rs:174-178` 把 `Validation/NotFound/Conflict` 全映射为 `"Database"`；`error.rs:188-192` `From<String> for AppError` 映射为 `DatabaseError`；命令层 `AppError::config` 约 120 处（`ingest.rs:67`、`typeset.rs:44` 等）；前端 `shared/i18n/locale.tsx:127-144` 的 `translateAppError` 用 `code.includes(...)` 且 `src` 内无调用点，各 hook 直接展示 `error.message`。
- **P1-10/11 前端**：`useAiImport.ts` 1224 行、`useAiChat.ts` 903 行，`return` 暴露 40+ 字段；拖拽逻辑在 `useAiChat.ts:461`、`useAiImport.ts:1055`、`useCsvImport.ts:66` 三处重复；`pages/Dashboard.tsx` 1308 行含 7 个图表 option 构建（`182-780` 行）；`api/index.ts` 1236 行、139 个导出且命名导出与默认聚合混用；`lib/browserDevRuntime.ts` 2118 行、142 个 case 模拟全部命令。
- **P1-12 Provider 漂移**：`features/ai-chat/utils/providers.ts` 定义 15 个 key（含 doubao/minimax/groq/together/siliconflow/baichuan/yi），`features/settings/utils/providers.ts` 仅 8 个模板；`useApiConfig.ts:30` 的 `resolveSelectableProvider` 与 `ApiConfigSection.tsx:258` 下拉只认 8 个，其余回退 `custom`；Rust 侧 `ai.rs:691-706`、`ai_proxy.rs:85,150,200` 按 URL 探测协议，配置中的 `provider` 字段不生效；`MinimalIcons.tsx:476-532`、`providerFactory.ts:52-75`、`services.rs:104-115` 各有一份列表。
- **P1-13 变更流**：无触发器写 `change_log`，仅 `store.rs:149-170` 的 `record_change_tx`（32 处调用），覆盖 9 张表；24 张表中 `question_revisions/question_knowledge_points/attempts/assets/question_embeddings/chat_attachments/...` 无独立事件。建议改为表级触发器或注册表，并加"每张业务表都有变更事件来源"测试。
- **P1-14 导入格式**：`qp-ingest/src/lib.rs:75-82` 与 `102-109` 两份 `match ext`；`commands/ingest.rs:34` 对话框扩展名数组；`lib/documentUpload.ts:11-18` 前端正则与 accept；`useAiImport.ts:849,1113`、`CsvImport.tsx:50,135` 文案；`browserDevRuntime.ts:1818` mock。建议 `DocumentHandler` 注册表 + `supported_extensions()` 下发前端。
- **P1-16 测试**：`package.json` 的 `test:api-contract` 仅运行 56 行的 `runtime-adapters.test.ts`；`apps/desktop/tests` 21 个单测文件全为纯函数/api/流式解析，无组件/hook 测试（vitest `environment: 'node'`）；`crates/qp-store/tests/integration.rs` 单文件 2466 行；`bindings:check` 与 CI 只对生成文件做 `git diff`。

---

## 4. 目标架构与依赖规则

### 4.1 Rust 分层

```text
qp-domain（纯计算：模型/值对象、判分、FSRS-5、BKT、WrongBookPolicy、
           KnowledgeClustering、时间纯函数；零 IO；specta 仅 feature 可选）
   ▲            ▲                 ▲                 ▲
qp-app       qp-embed          qp-ingest         qp-typeset
(用例 + 窄 Ports；    (EmbeddingProvider，  (纯字节→领域结构，  (领域模型→排版，
 每用例 1~3 个 Port；   只依赖领域 DTO)       无 sqlx、无 specta) 模板表驱动)
 Clock/IdGen 注入；
 内存 fake 单测)
   ▲
qp-store（独立 Repo 结构体 + 内部 SqliteTx；只做映射与事务；
          不含阈值/BKT/聚类规则；Anki 导出归此；
          对宿主只暴露工厂/管理接口，不暴露 SqlitePool）
   ▲
qp-mcp（依赖 qp-app 只读 QueryFacade）
   ▲
宿主 src-tauri（只做 IPC 参数校验、路径白名单、Channel 转发；
                只持有 Arc<AppServices>；不 use qp_store::SqliteStore；
                不直调 SettingsPort；不做判分/上下文拼装；安全策略统一 security::net）
```

### 4.2 前端分层

```text
app/        路由、导航表、根 Provider、跨 feature 的 UI 编排（打开设置/更新）
pages/      路由参数 → feature 容器组合，不含图表配置/格式化/数据请求
features/*  只依赖 entities、shared、lib、api、types；禁止互相 import
entities/*  领域查询/变更 hook 与纯领域服务，只依赖 api、types、lib
api/        唯一 IPC/平台能力门面（按域拆子模块），只依赖 bindings、types、schemas
shared/     平台无关 UI 原语、theme、i18n；禁止依赖 features、api、components/Layout
lib/        纯函数/工具，只依赖 types；禁止依赖 api、features、components
platform/   desktopRuntime/webview/window/drag 统一抽象 + 可替换 browser mock 适配器
```

依赖方向：`app → pages → features → entities → api → bindings`；`shared/lib/types` 为叶子层。唯一允许的反向形式是 `import type` 且只指向 `types/`。

### 4.3 跨层契约原则

1. `@questpilot/bindings` 是唯一类型事实源；前端只做 re-export、`Omit` 派生或独立命名的视图模型。
2. 业务字段禁止 `serde_json::Value`；AI/草稿/连接测试返回具名 `specta::Type` 结构。
3. `ErrorCode` 枚举驱动前端文案，`kind` 枚举化或删除；禁止 `From<String>` 隐式转换。
4. 每张业务表的变更事件来源可验证；新增表必须登记触发器/生产者。

---

## 5. 改进路线图

### 阶段 0：快速止血（1~3 天，低风险，可独立合并）

| 动作 | 对应问题 |
|---|---|
| 修正 `From<DomainError>` 的 `kind` 映射，统一 `AppError::validation/not_found/network` 构造器，移除 `From<String>` | P1-8 |
| 删除 `ai.rs:1559` 的 `normalize_fill_answer` 副本，统一调用 `qp_domain::grading::normalize_fill_answer` | P1-5 |
| 合并 `FORBIDDEN_METADATA_HOSTS` / `BLOCKED_METADATA_HOSTS` 与 IP 阻断到 `security::net` | P1-7 |
| 抽取单一 `shared/providers` 目录供 ai-chat 与 settings 共用（先修 15 vs 8 漂移） | P1-12 |
| `api/types.ts` 中与 bindings 同名的类型改为 re-export；`ApiConfig` 改名消除碰撞 | P0-7 |
| 增加"`dispatch_command` 覆盖 == `collect_commands!`"测试 | P0-4 |
| 重写 `docs/architecture/database-migrations.md`，修正 `release-gate.md`/`runtime-acceptance.md`/`target-architecture-v3.md` 中过期描述 | P1-17、P2-9 |

### 阶段 1：结构解耦（1~2 周，中期改造）

1. **后端**：按聚合拆 `SqliteStore` → 删除 `StoreBackend` → `AppServices` 持有窄 Port → 补 `qp-app` 内存 fake 与用例单测。
2. **领域**：新增 `WrongBookPolicy`、`BKT_INITIAL_MASTERY`；TF-IDF/聚类上移 `qp-domain`；统一阈值解析入口。
3. **事务**：引入 `UnitOfWork/TxScope`，改造 `save_api_profile / delete_api_profile / optimize_fsrs_parameters` 与练习结算。
4. **宿主**：`AppState` 拆分为 `services + 4 个宿主设施`；移除 `current_store()/store_slot()/secrets_handle()`；`pool()` 降为 `pub(crate)`；迁移状态 DTO 上移。
5. **前端拆环**：`ThemeProvider` 迁入 `shared/theme`，设置/更新弹窗状态迁入 `app/`；`SettingsTabId`/`parseUtcDate` 下沉；`knowledge` 与 `practice` 显式化为共享域；`ai-sdk` 只依赖 `api/lib`。

### 阶段 2：扩展性与契约收口（2~4 周）

1. **AI 协议层**：`trait ChatProtocol` + 三实现，`ai.rs` 与 `ai_proxy.rs` 共用；合并 `chat_with_state`/`prepare_chat_context_with_state` 的上下文准备。
2. **导入注册表**：`qp-ingest` 引入 `DocumentHandler` 注册表并下发 `supported_extensions()`；`csv_tools.rs`/`toml_tools.rs` 迁入 `qp-ingest` 并接入分派。
3. **题型与错误契约**：`QuestionKind` 成为跨语言唯一来源；TS 侧 `QUESTION_TYPES` 常量表 + `Record<ErrorCode, MessageFn>` 穷尽映射；清理 IPC `Value`。
4. **变更流自动化**：`change_log` 改为表级触发器或注册表 + 覆盖测试。
5. **Embedding/MCP/模板**：Embedding 选择上移 `qp-app`；MCP 工具单表注册；`qp-typeset` 模板 `TemplateSpec` 表驱动。
6. **前端 IO 收口**：`api/` 按域拆分并统一导出风格；webview 拖拽/窗口能力收进 `platform/`；`useAiChat`/`useAiImport` 拆分为流式/附件/历史/解析子 hook；图表 option 抽为纯函数；`queryKeys` 工厂替换 20+ 处硬编码失效。

### 阶段 3：治理门禁（与阶段 1 并行建立）

- 前端：`dependency-cruiser` 或 oxlint import 规则进 CI（features 禁互相 import、shared/lib 禁引 features/api、组件禁引 `@tauri-apps/*`）。
- 契约：扩展 `test:api-contract` 为"门面覆盖 bindings 命令 + 错误码映射穷尽 + 关键响应形状"，并纳入 CI。
- 后端：`From<DomainError>` 表驱动测试；"迁移表 ↔ change_log 来源"一致性测试；`cargo tree` 依赖白名单检查（如 qp-ingest 不得出现 sqlx）。
- 前端测试：引入 jsdom + Testing Library 覆盖关键 hook/页面，复用现有 Tauri mock harness；拆分 `integration.rs` 按领域组织。

---

## 6. 建议跟踪的量化指标

| 指标 | 现状 | 目标 |
|---|---|---|
| `SqliteStore` 行数 / 实现 Port 数 | 3982 行 / 13 | ≤ 400 行 / 0（拆分到各 Repo） |
| `StoreBackend` 聚合 trait 方法数 | 82 | 0（窄 Port，单用例 ≤ 3 依赖） |
| `qp-app` 内存 fake 数量 | 0 | 覆盖核心 5 个 Port |
| 宿主直接 `use qp_store::SqliteStore` 的命令文件数 | ≥ 4 | 0 |
| `dev_bridge` 手工重写分支数 | 79 | 0（全部委托用例函数） |
| 前端跨 feature import 边数 / 模块环数 | 18 / 3 | 0 / 0 |
| `api/types.ts` 与 bindings 同名类型数 | ~25 | 0（仅 re-export） |
| `record_change_tx` 手工埋点数 / 有事件表数 | 32 / 9（共 24 表） | 0 / 24（表级自动） |
| 前端组件/hook 测试文件数 | 0 | 关键 feature 全覆盖 |

---

## 7. 附：评审方法与局限

- 方法：静态阅读源码与配置、`cargo tree` 依赖核对、Grep 导入/调用计数、前端 import 图脚本分析、文档与代码交叉比对。
- 局限：未运行完整构建与测试套件；前端模块环为静态 import 分析结果，未做运行时打包验证；个别行为影响（如 provider 回退是否改写已保存配置）标注为待确认。
- 所有引用行号基于评审基线 `c53e119`，后续提交可能偏移。
