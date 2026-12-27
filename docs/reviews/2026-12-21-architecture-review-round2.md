# QuestPilot 架构评审 · 第二轮复审报告（改进验证）

> 复审日期：2026-12-21　｜　基线：`c53e119` → `2a9f18a`（9 个改进提交）　｜　上一轮报告：[2026-12-21-architecture-review.md](./2026-12-21-architecture-review.md)
> 方式：原 4 人评审组按原分工逐项复核 + 主评审交叉验证；只读，未修改业务代码

## 1. 本轮验证结果（实测）

| 检查 | 结果 |
|---|---|
| `node scripts/check-arch-boundaries.mjs` | ✅ 通过：172 文件、0 运行时环、0 类型环、0 边界违规 |
| `node scripts/check-rust-arch.mjs` | ✅ 通过：7/7（qp-ingest 无 sqlx、qp-store 无直接 specta、domain 零 IO、无 StoreBackend、commands 无 store 旁路、repo 拆分、安全/HTTP 统一） |
| `pnpm --filter @questpilot/desktop typecheck` | ✅ 通过 |
| `pnpm --filter @questpilot/desktop test:unit` | ✅ 23 文件 / 110 测试通过 |
| Rust 测试（`cargo test --workspace`） | ⏸ 未运行：本机无 `target/` 缓存，冷编译成本过高；仅静态核对测试文件 |

> 门禁与测试全绿，但**绿灯不等于规则成立**：两位评审员分别找到了可绕过门禁的路径，且当前代码中已有「通过检查但违背检查意图」的实例（见 §5）。

## 2. 总体结论

**这是一轮真实、有含量的改进，不是做样子。** 上一轮 34 项问题中：**7 项已解决、22 项部分解决、5 项未解决**；同时改造引入了 **6 项新问题**（其中 4 项 P1）。

最扎实的成果：
- `SqliteStore`（3982 行）确实拆成了 13 个独立 Repo 结构体（`repos/*.rs`），`store.rs` 仅剩 145 行门面；`StoreBackend` 聚合 trait 已删除；`qp-app` 首次拥有 909 行、88 个测试的**纯内存 fake** 单测。
- 领域策略上移：`WrongBookPolicy`、`BKT_INITIAL_MASTERY`、`qp-domain/src/knowledge.rs`（523 行纯 TF-IDF/聚类）、`Clock` 可注入；`unwrap_or(3)` 与重复的 `normalize_fill_answer` 已消失。
- 前端模块环全部拆掉：跨 feature 边为 0，`entities/ai`、`entities/practice`、`entities/knowledge` 下沉，`ThemeProvider` 自含，`queryKeys` 工厂落地，Provider 目录统一为 15 家，`api/index.ts` 从 1236 行降到 216 行。
- 契约与文档：`DomainError → AppError` 映射修正并带表驱动测试，`From<String>` 移除；MCP 工具与 Typst 模板改为单表注册；迁移文档、发布文档与代码一致；两道架构门禁接入 CI。

但存在三类系统性落差：
1. **「聚合壳」换名不换责**：`StoreBackend` 变成 `AppPorts`（仍是 13 个 `Arc<dyn Port>` 的聚合），`AppState` 仍是 9 字段/29 个 pub 方法并继续持有 `SqliteStore`，`AppServices` 从 1381 行涨到 1705 行；`tx.rs`（674 行）承接了原 `SqliteStore` 的跨实体逻辑，成为新的核心 helper。
2. **修复未接线**：`AppError::validation/not_found` 全仓 0 调用（`config` 仍 139 处）；前端 `errorMessages.ts` 穷尽且有测试，但 `translateAppError` 在生产代码中 **0 调用点**；声称 IPC `Value` 转具名结构，实际 134 个命令只改了 4 个。
3. **门禁可绕过**：前端脚本跳过非相对路径（`@/` 别名直接逃逸）；Rust 脚本按行解析 Cargo.toml、只扫 `commands/`、以「`store.rs` ≤ 400 行 + repo 文件 ≥ 10」作为拆分判据——把逻辑堆进 `tx.rs` 或新建 `repos/misc.rs` 即可通过。

### 六维度评级变化

| 维度 | 上一轮 | 本轮 | 变化说明 |
|---|---|---|---|
| 层次结构解耦 | 3.0 | **3.5** | 前端环清零、crate 依赖干净；宿主仍持有 `SqliteStore`，`entities` 层变重 |
| 模块职责边界 | 2.0 | **2.5** | 拆出 13 Repo/7 个 ai 模块/多个 hook；但 `AppServices`、`AppState`、`tx.rs`、`useAiImport`、`updater`、`web_collector` 仍过重 |
| 依赖方向与循环依赖 | 2.0 | **3.5** | 前端 0 环、`store.rs ↔ knowledge_auto.rs` 消除；新增 `protocol ↔ parse` 双向引用与 `entities/knowledge → entities/ai` |
| 接口抽象 | 2.0 | **2.5** | `AppPorts` 仍 13 合 1，IPC `Value` 大量残留，Embedding 未上移 |
| 扩展性 | 2.0 | **3.0** | 注册表/SSOT 多处落地；题型、导入格式、变更流仍未闭环 |
| 可维护性 | 2.5 | **3.5** | 文档修正、测试与门禁补齐；组件测试仍为 0，门禁与契约测试偏浅 |

## 3. 上一轮条目逐项状态

图例：✅ 已解决　🟡 部分解决　❌ 未解决　⚠️ 回归

### P0

| 编号 | 条目 | 状态 | 关键证据 |
|---|---|---|---|
| P0-1 | `SqliteStore` 上帝仓储 + `StoreBackend` | 🟡 | 13 个独立结构体 `repos/*.rs` 各自 `impl XxxPort`；`store.rs:66-89` 仅作门面与 `ports()`；`StoreBackend` 全仓 0 命中。但 `ports.rs:401-417` 的 `AppPorts` 仍聚合 13 个 `Arc`，`services.rs:149-164` 整体持有；`store.rs:128-131` `pool()` 仍 `pub` |
| P0-2 | 业务规则下沉 store | 🟡 | `qp-domain/src/review.rs:7-34` 新增 `WrongBookPolicy`/`BKT_INITIAL_MASTERY`；`knowledge.rs` 纯计算；`unwrap_or(3)` 消失。但 `repos/semantic.rs:51-350,476-506` 仍有显式题号识别/词法打分/权重 0.55/0.45；`tx.rs:346-355` 仍实现错题时间戳状态机；`repos/knowledge.rs:906-978` 仍做增量质心归类 |
| P0-3 | `AppState` 上帝对象 + 宿主旁路 | 🟡 | `current_store/store_slot/secrets_handle` 全仓 0 命中，`VerifiedUpdateRelease` 反向依赖消除。但 `state.rs:22-32` 仍 9 字段、29 个 pub 方法、338 行；`host_services.rs:11-121` 仅包装 3 个字段；`state.rs:131-174` 每次重建服务并暴露 `get_setting/set_setting`；`semantic_model.rs:381-448` 仍直写设置 |
| P0-4 | `dev_bridge` 双轨分发 | 🟡 | 125/134 命令有分支，约 88 个委托 `*_with_state`；但 12 处仍直接 `services()`，9 个命令在 `DEDICATED_OR_DESKTOP_ONLY` 白名单，`web_collector_*` 7 个分支直接报错，`csv_export` 等返回占位值；parity 测试（`dev_bridge.rs:1160-1200`）只比对命令名与错误串 |
| P0-5 | 前端主题环 / 基础层反向依赖 | ✅ | `ThemeContext.ts:1-2` 仅依赖 `lib/appearance`；`ThemeProvider.tsx` 自含持久化；`Layout.tsx` 不再静态引 settings/updater；`AppearanceSection.tsx` 不再引 Layout；`question-detail-sheet` 移回 `features/question-preview` |
| P0-6 | features 横向耦合 / knowledge 隐式编排 | 🟡 | import 图验证跨 feature 边 0、`entities/practice` 不引任何 feature；但 `autoClassify` 仍被 5 个 feature hook 后台调用（`useAiImport.ts:29`、`useCsvImport.ts:19`、`useDashboard.ts:17`、`useBankKnowledgeTags.ts:5`、`useManualEntryForm.ts:11`）；新增 `entities/knowledge → entities/ai` 依赖 |
| P0-7 | bindings 唯一事实源 | 🟡 | `ApiConfig` 碰撞消除、`types.ts` 前 105 行为 re-export + `satisfies` 约束；但 `types.ts` 仍手写 11 个 interface，`CreateQuestionInput`/`DashboardStats`/`ImportResult`/`ChatHistory` 4 个与 bindings **同名异义**；`safeValidate` 仍 `console.warn` 后原样返回（`schemas.ts:196-203`，21 处调用）；`QuestionBankSchema` 仍双键 |

### P1

| 编号 | 条目 | 状态 | 关键证据 |
|---|---|---|---|
| P1-1 | 跨 Port 事务边界 | 🟡 | `SettingsRepo::apply_settings_batch` 真事务（`repos/settings.rs:39-78`）；profile 保存/删除有回滚与顺序调整（`services.rs:1057-1096,1246-1262`）；FSRS 优化不再 `if let Ok`。但无 `UnitOfWork/TxScope`；主密钥写入在 DB 提交之后且无补偿；`profile_lock` 因服务每次重建而失效（见 §5-N1） |
| P1-2 | 模块级双向依赖 | ✅ | 全仓 `impl SqliteStore` 仅 `store.rs:33`；`tx.rs` 不反向引用 repos；`_tx` helper 收敛为 `pub(crate)` |
| P1-3 | `qp-ingest` 依赖 `sqlx`+`specta` | 🟡 | `sqlx/tempfile/tokio` 已移除，`apkg.rs` → `qp-store/src/anki_export.rs`（463 行，新增依赖均被使用）；但 `qp-ingest/Cargo.toml:21` 仍有 `specta`，DTO 仍派生 `specta::Type`（`lib.rs:27,35,45`） |
| P1-4 | `AppServices` 过胖 / 时钟不可注入 | 🟡 | `Clock`/`SecretStore` 可注入，读路径写副作用改为显式迁移（`services.rs:566`）；但仍是 1705 行单文件、95 个 pub 方法；`Clock` 仅用于 profile id，Repo 仍在 SQL 里 `datetime('now')`（`repos/review.rs:43,128`、`practice.rs:98`） |
| P1-5 | `ai.rs` 全家桶 | 🟡 | 拆为 `ai/{mod,protocol,parse,grade,prompts,chunking,chat}.rs`；`ChatProtocol`（`protocol.rs:49-65`）已被 `ai_proxy.rs:343` 复用；上下文准备共享（`ai/chat.rs:24-64`）；`normalize_fill_answer` 副本删除。但 `protocol.rs:376 ↔ parse.rs:8` 双向引用；`auth_header_pair` 与 `apply_auth_headers` 两套头注入；`minimax-m2` 在 `protocol.rs:500` 与 `prompts.rs:8` 重复；`parse.rs` 725 行、`protocol.rs` 674 行 |
| P1-6 | `web_collector*.rs` 职责混合 | ❌ | `web_collector.rs` 1076 行 + `web_collector_pta.rs` 1191 行；`web_collector.rs:42` 仍是进程级 `static COLLECTOR_ALLOW_CLOSE`；直接 `use crate::commands::media`、`crate::commands::app_data_dir`；`:433` 每次抓图新建 `reqwest::Client::builder()` 绕过 `http_client` |
| P1-7 | updater/semantic/安全/HTTP | 🟡 | 安全策略统一到 `security.rs:216-301`（`CLOUD_METADATA_HOSTS` 单一来源），HTTP 单例集中 `http_client.rs`；但 `updater.rs` 1398 行（检查/下载/SHA/安装器启动全在宿主，无 `*_with_state`）、`semantic_model.rs` 555 行（加载 BERT、断点下载、后端切换）仍在宿主 |
| P1-8 | 错误模型失真 | 🟡 | 领域侧修好：`error.rs:201-223` 逐变体映射、`From<String>` 删除、10 变体表驱动测试。宿主侧未动：`AppError::validation/not_found/conflict/io/internal` 全仓 **0 调用**，`config` 139 处；前端 `translateAppError` **0 调用点**，页面仍展示 `error.message` |
| P1-9 | IPC `Value` 泄漏 | 🟡 | 仅 4 个命令转正（`test_api_connection`、`ai_parse_questions×2`、`ai_chat`）；仍为 `Value`：`draft_save/load`（`bindings:79-80`）、`chat_history_update`（`:88`）、`AiImportResult.chunkErrors`（`:230`）、`AppError.details`（`:374`）、`ChatHistory.messages`（`:415,423`）、`CreateQuestionInput.options`（`:440`）、`Question.type:string/options`（`:734-746`）、`QuestionRevision.snapshot`（`:788`） |
| P1-10 | 上帝 Hook / Dashboard | 🟡 | `Dashboard.tsx` 1307→574，`chartOptions.ts` 575 行纯函数；但页面仍含 reduce/filter/sort 派生，`chartOptions.ts:8` 反向引 `useDashboard`；`useAiChat.ts` 903→462 仍返回 43 个字段；`useAiImport.ts` 1224→816 仍承担三路解析与入库；`AiChat.tsx` 727 行、`AiImport.tsx` 802 行**零实质改动**（仅改 import） |
| P1-11 | 数据访问未收口 | 🟡 | `api/index.ts` 1236→216 + 10 个 module；6 个组件查询全部收进 hook；拖拽统一到 `platform/webviewDragDrop.ts`（全 src 唯一 `@tauri-apps/api/webview` 引用）。但 `browserDevRuntime.ts` 2118 行**完全未动**；`QuestionMediaStrip`、`ThresholdSection`、`DuplicateCheckDialog`、`ExamExportDialog` 4 个组件仍直调 `api.*`；modules 仍含 Zod 校验与入参转换，双导出风格保留 |
| P1-12 | Provider 漂移 | ✅ | `shared/providers/index.ts` 15 家单一目录，ai-chat/settings 仅 5 行 re-export；`contract.test.ts` 断言 15 家；Rust `protocol.rs:202-212` 对 anthropic/gemini 尊重配置；残留 `MinimalIcons.tsx:461` 8 个 case 的图标 switch |
| P1-13 | `change_log` 手工埋点 | ❌ | 仍 5 个迁移、无触发器；`record_change_tx` 调用 34 处，仍只覆盖 9 张表；新测试 `semantic_maintenance.rs:1413` 只断言这 9 张"UI 订阅表"，易被误读为已完成 |
| P1-14 | 导入格式注册表 | 🟡 | `qp-ingest/src/lib.rs:59-200` 引入 `DOCUMENT_FORMATS`，两份 match 合并；对话框改用 `supported_document_extensions()`。但 `csv_tools.rs`/`toml_tools.rs` 仍在宿主根目录且未入注册表；前端 `documentUpload.ts:11-21` 仍硬编码正则；扩展名未下发前端 |
| P1-15 | 题型枚举 SSOT | 🟡 | `lib/questionTypes.ts` 被 10 个文件引用；但 `api/schemas.ts:14`、`app/router.tsx:32`、`entities/ai/chatTools.ts:13`、`importStream.ts:23`、`lib/questionNormalize.ts:3` 仍各自写 5 元组枚举；Rust `Question.type` 仍 `String` |
| P1-16 | 测试金字塔断层 | 🟡 | `qp-app/tests/services_unit.rs` 909 行/88 测，纯内存 fake 零 SQLite；`integration/` 拆 5 文件/31 测（未降）；`contract.test.ts` 与 `error-messages.test.ts` 新增；CI 接入门禁。但组件/hook 渲染测试仍 0；contract 覆盖靠源码子串匹配；`bindings:check` 未变；`semantic_maintenance.rs` 仍 1525 行占 58% |
| P1-17 | 迁移文档不符 | ✅ | `database-migrations.md` 已改为 `sqlx::migrate!` 规范并与 5 个迁移一致；`release-gate.md`/`runtime-acceptance.md` 已 npm→pnpm、删 `database/*.rs`；`target-architecture-v3.md` 已与代码对齐 |

### P2

| 编号 | 条目 | 状态 | 备注 |
|---|---|---|---|
| P2-1 | domain 含 specta / DB 错误 / SQLite 时间 | ❌ | `specta::Type` 55 处（基线 52）；`DomainError` 仍含 Database/Corrupted/Migration/SecretStore；`add_days_to_sqlite_utc` 仍在 |
| P2-2 | `study_context` 吞错 / 无快照 / SQL 重复 | ❌ | `study_context.rs:121-123` 仍 `unwrap_or_default()`，约 10 次独立读；列清单重复仍在 |
| P2-3 | Query key 半集中 | ✅ | 39 处 `invalidateQueries` 全部走 `queryKeys.*`，`useDbChangeSync` 从 `queryKeys.*.all()` 派生 |
| P2-4 | practice 共享域未显式化 | ✅ | `entities/practice`（machine + 判分 + Quiz），practice/wrong-book 单向依赖 |
| P2-5 | 导航/题型元数据重复 | 🟡 | 导航统一到 `app/navigation.ts`；题型仅部分集中（见 P1-15） |
| P2-6 | i18n 形同虚设 | ❌ | 仍 60 key、8 个文件使用，123 个文件含约 1909 行中文；新 hook 继续写中文 toast（`useMcpServer.ts`、`useSemanticModel.ts`、`useFsrsReview.ts`） |
| P2-7 | MCP / 排版 / Embedding 扩展点 | 🟡 | MCP 单表 `MCP_TOOLS`、Typst `TemplateSpec` 已落地；Embedding 选择仍在宿主，`qp-store` 仍依赖 `qp-embed`，`SemanticPort` 无 `set_embedder` |
| P2-8 | 魔法字符串 | 🟡 | `WRONG_BOOK_THRESHOLD_KEY` 等 2 个上移 domain；`services.rs`、`semantic_model.rs:30`、`state.rs:80` 仍有字面量 |
| P2-9 | 文档过期/矛盾 | ✅ | 已修正（见 P1-17） |
| P2-10 | 命令归属 / 命令层测试 | ❌ | `commands/review.rs:235-446` 仍 21 个命令（仅 4 个属 review）；89 个 `*_with_state` 无直接测试调用 |

**统计**：P0 7 项 → ✅1 / 🟡6；P1 17 项 → ✅3 / 🟡12 / ❌2；P2 10 项 → ✅3 / 🟡3 / ❌4。合计 ✅7、🟡21、❌6。

## 4. 改进亮点（值得保留）

- `services_unit.rs` 的 `FakeClock/FakeSecrets/FakeBankRepo/FakeQuestionRepo/FakeSettingsRepo/FakeReviewRepo` 让 `qp-app` 首次摆脱 SQLite 做用例测试，是后续所有服务层测试的模板。
- `DocumentFormatSpec`、`McpToolSpec`、`TemplateSpec` 三个注册表思路一致，新增格式/工具/模板已从「改 N 处」降为「加一条记录」。
- `shared/providers/index.ts` 用 `contract.test.ts` 锁住 15 家 provider 与图标/设置页同步，是对「重复目录必然漂移」的正确回应。
- 前端 `api/index.ts` 门面 + `modules/*` 拆分、`platform/webviewDragDrop.ts` 单点封装平台能力，方向正确。
- `qp-store/build.rs` 仅 `rerun-if-changed=migrations`，配合 `sqlx::migrate!`，合理且低风险。

## 5. 新发现（本轮改造引入或暴露）

### N1 [P1] `AppServices` 每次命令重建，`profile_lock` 实际失效
- **证据**：`state.rs:131-134` 的 `services()` 每次 `AppServices::from_ports(store.ports(), ...)`；`store.rs:66-89` 每次新建 13 个 `Arc`；`services.rs:153,162` 的 `profile_lock` 是实例字段，`save/activate/delete_api_profile` 依赖该锁（`services.rs:992,1128,1184`）。`dev_bridge.rs` 还有 12 处 `services()`。
- **影响**：并发写 profile 仍可交错操作 SQLite 与 Keyring——恰是本轮重点加固的路径；每条命令额外 13 次分配；`AppState` 也缓存不了共享状态。
- **建议**：`AppState` 缓存 `Arc<AppPorts>` 或 `Arc<AppServices>`，仅在 `replace_from_legacy` 时重建；`profile_lock` 随缓存共享；补并发测试。

### N2 [P1] `tx.rs` 成为新的核心 helper，复杂度只是搬家
- **证据**：`tx.rs` 674 行 12 个 helper：变更日志+广播（19-66）、行映射（106-171）、练习结算/FSRS+BKT（234-397）、BKT 回放（400-467）、向量文本与缓存写入（470-674）；13 个 Repo 全部依赖它。`repos/` 合计 4207 行（`knowledge.rs` 1015、`question.rs` 931、`semantic.rs` 526），加 `tx.rs`/`store.rs` 共 5026 行，与基线 `store.rs`+`knowledge_auto.rs` 约 5185 行基本持平。
- **建议**：拆为 `change_log.rs / row_maps.rs / practice_settlement.rs / embedding_index.rs`；`ensure_embeddings_with_pool` 把 embedding 计算与 SQLite 写入解耦（计算放 `qp-embed`/domain，写入留 store）；门禁增加 `tx.rs` 与 Repo 单文件行数上限。

### N3 [P1] 两道架构门禁均可绕过，且已有「通过但违背意图」的实例
- **前端**（`scripts/check-arch-boundaries.mjs`）：`:276` `if (!spec.startsWith('.')) continue;` —— 所有层级规则与环检测只对相对路径生效，而 `tsconfig.json` 配置了 `@/* → src/*` 别名，写 `import '@/features/...'` 即完全逃逸；动态导入只匹配引号字面量，模板拼接不建边；组件查询规则仅匹配 `from '@tanstack/react-query'` 且只认 `useQuery|useMutation|useQueryClient`；未约束 `components/` 根、`pages/`、`app/`、`api/` 的向上引用及 `entities → entities`。
- **后端**（`scripts/check-rust-arch.mjs`）：Cargo 依赖按行解析 `[dependencies]`，`db = { package = "sqlx" }`、`[dependencies.sqlx]` 子表、`[target...dependencies]` 可绕过；`qp-app-no-store-backend` 只匹配 `trait StoreBackend`，改名为 `AppPorts` 结构体即通过；`commands-no-store-bypass` 只扫 `commands/`，而 `state.rs:8,24` 仍 `use qp_store::SqliteStore` 并 `set_embedder`，`dev_bridge.rs`/`lib.rs` 不在扫描范围；`qp-store-repo-decomposition` 只看 `store.rs ≤ 400` 与 repo 文件数 ≥ 10；`unified-security-and-http-client` 只匹配两个旧常量名与 `OnceLock<Result<reqwest::Client` 字面量，而 `web_collector.rs:433` 仍自建 `reqwest::Client::builder()` 却通过。
- **建议**：前端解析 `tsconfig.paths` 归一化别名 + 支持 `import * as`/模板动态导入 + 组件禁 `api.*` 值导入 + 规则 fixture 自测（违反样例必须失败）；后端改用 `cargo tree -e normal`/`cargo metadata` 判真实包名，源码扫描扩到 `state.rs`/`dev_bridge.rs`，并加 `AppPorts` 字段数、`tx.rs` 行数、`reqwest::Client::builder` 等规则。

### N4 [P1] 部分「拆分」停留在搬文件
- `pages/AiChat.tsx`（727 行）、`pages/AiImport.tsx`（802 行）本轮零实质改动；`useAiImport.ts` 816 行仍承担 AI/JSON/TOML 三路解析与入库编排，返回 40+ 字段。
- `api/modules/*` 把原 `index.ts` 的 Zod 校验与入参转换整体平移；`safeValidate` 仍原样返回。
- `entities/` 变重：`entities/ai` 1650 行含流式 SDK/工具 schema/proxy fetch，`entities/practice` 1388 行含 823 行 UI，`entities/knowledge` 837 行含对话框与 hook；新增 `entities/knowledge → entities/ai` 互引。entities 有变成新杂物层的趋势。
- **建议**：明确 entities 只放查询/领域 hook，UI 归 features、AI SDK 基础设施归 `shared/ai` 或 `platform`；`useAiImport` 按格式拆 hook；为 `entities → entities` 设白名单。

### N5 [P1] `ai` 模块内部仍有双向引用与重复
- **证据**：`ai/protocol.rs:376` 调 `parse::parse_api_response`，`ai/parse.rs:8` 引 `protocol`；`protocol.rs:253-260` 的 `auth_header_pair` 与 `:139-149` 的 `apply_auth_headers` 两套头注入；`protocol.rs:500` 与 `prompts.rs:8` 各自硬编码 `minimax-m2`；`chat.rs:7` 借用 `parse::OCR_TIMEOUT_SECS`。
- **建议**：`parse_api_response` 下沉到协议层或独立 transport；鉴权头统一走 `apply_auth_headers`；默认模型常量集中到 `prompts`。

### N6 [P1] 契约测试偏浅，存在「假覆盖」
- `contract.test.ts:72-76` 用 `apiSource.includes(\`commands.${name}\`)` 拼接源码子串匹配，注释或未调用代码也能通过；白名单 `INTENTIONALLY_UNWRAPPED_COMMANDS` 1 项；不校验 Rust 返回形状与错误映射行为。
- `dev_bridge.rs:1188-1195` parity 测试按错误文案子串判定覆盖，文案改动即失真。
- `errorMessages.test.ts` 硬编码 26 码清单，与 `contract.test.ts` 从 bindings 解析的同类测试重复。
- **建议**：contract 测试改为 AST/正则提取真实调用点并校验门面导出符号；parity 测试静态提取分支命令名集合；补关键命令的响应形状与错误透传用例。

### N7 [P2] 其余小项
- `crates/qp-app/Cargo.toml:14` 为 `tokio::sync::Mutex` 把 `tokio` 从 dev 依赖移入正式依赖；建议改用 `std::sync::Mutex` 或共享锁对象。
- `ports.rs:233-245` 的 `SettingsPort::apply_settings_batch` 默认实现仍循环调用 `set_setting`（非事务），未来替身会静默丢原子性；建议去掉默认实现。
- `qp-store` 仍直接依赖 `qp-embed`（`Cargo.toml:16`）；`cosine_similarity` 在 `qp-domain/knowledge.rs:162` 与 `qp-embed/src/lib.rs:242` 各一份；`qp-mcp` 仍 dev 依赖 `qp-store`。
- 薄壳与重复：`features/settings/utils/providers.ts`、`features/ai-chat/utils/providers.ts`、`features/ai-import/utils/normalize.ts` 纯 re-export；`chartOptions.ts:10` 的 `formatIsoDate` 与 `lib/date.ts` 并存；`NormalizedQuestionType` 与 `QuestionTypeId` 重复；`shared/ui/AppUiContext` 默认 no-op 且 Provider 仍在 `Layout.tsx:103`。

## 6. 下一轮建议（按投入产出排序）

1. **修 N1（小改动、高收益）**：缓存 `Arc<AppServices>`，恢复 `profile_lock` 语义，顺带消除每命令 13 次分配；给主密钥写入补失败补偿。
2. **修门禁（中等改动、防回归）**：先把 `@/` 别名与 `state.rs` 旁路堵上，再加规则 fixture 自测；否则本轮建立的边界会在下一轮悄悄失效。
3. **把「未接线」接上（小到中等）**：`translateAppError` 接入统一错误 toast / mutation `onError`；命令层校验类错误从 `AppError::config` 迁到 `validation/io`；`safeValidate` 失败至少在测试环境 fail-fast。
4. **继续收口契约与注册表（中等）**：`AiImportResult.chunkErrors`、`draft_*`、`chat_history_update`、`QuestionRevision.snapshot` 清理 `Value`；`csv_tools`/`toml_tools` 迁入 `qp-ingest` 并移除 `specta`；题型 5 处硬编码收进 `questionTypes`；Embedding 选择上移 `qp-app`。
5. **拆 `tx.rs` 与剩余重逻辑（较大）**：`tx.rs` 按职责拆 4 个模块并把混合检索打分、错题时间戳、FSRS 映射上移 domain；`updater`/`semantic_model`/`web_collector` 的重逻辑下沉为独立 service；最后再处理 `change_log` 触发器化与组件测试补齐。

## 7. 局限

- 未运行 `cargo test`（无构建缓存），Rust 侧测试结论来自静态阅读与测试文件统计。
- 门禁脚本的绕过路径部分为评审员用内存样例/源码推理验证，未修改仓库文件实测。
- 所有行号基于 `2a9f18a`。
