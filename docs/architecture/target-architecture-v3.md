# QuestPilot 架构基线与演进路线（v3 · 唯一生效版）

> 原则：引入专用技术只为解决真实短板，不为“多语言”本身增加运行时。核心坚持 **Rust + TypeScript 单一桌面程序交付**，零外挂常驻子进程、零外部运行时配置；所有规划中但尚未落地的能力均明确标注为「待验证候选（Spike）」，与已落地现状严格区分。
>
> 本文档为仓库内**唯一有效的目标架构文档**，取代早期 `v1` / `v2` 草案（含任何过时的 macOS 发行假设与已废弃的 `streamObject` 用法）。

---

## 0. 已确认定位与边界

- **平台范围**：现阶段只发布 **Windows（WebView2）** 桌面版；Rust 核心业务 crate 保持跨平台抽象边界，暂不维护 macOS / Linux / 移动端或云端多设备同步。
- **核心运行边界（Rust + TypeScript）**：
  - **Rust（Tauri 2 宿主）**：SQLite 持久化与事务（`sqlx` + WAL + 变更流 + 回收站/版本历史 + 体检/快照）、领域规则（判分、FSRS-5 调度与参数优化、BKT 掌握度、去重）、本地向量检索（`qp-embed`）、文档解析与导出（`qp-ingest`、`qp-typeset`）、OS 密钥链管理与 **LLM 安全流式代理**（密钥不出 Rust）、本地 MCP 服务（`qp-mcp`）、GitHub Releases 应用内自动更新、Windows Shell 图标提取（`windows` crate）。
  - **TypeScript（React 19 + Compiler + Vite 8 + Tailwind 4）**：响应式 UI（TanStack Router / Query / Virtual、XState v5、Radix UI、ECharts 6、KaTeX、CortexJS 数学等价判分、Paraglide JS 中英双语）与 **Vercel AI SDK 流式编排**（`streamText` + `Output.array` / `elementStream`、Zod v4 Schema 校验、流式对话与中止控制）。
- **暂不引入**：本地 Python Sidecar、Go / Wails v3、C# NativeAOT（详见 [ADR-0004](../adr/0004-reject-python-sidecar-and-go.md)）。

---

## 1. 现状 vs 待验证候选（能力矩阵）

| 能力域 | 当前已落地实现（Implemented） | 后续待验证候选（Planned / Conditional Spike） |
|---|---|---|
| **存储与实时同步** | `qp-store`：`sqlx` SQLite WAL、`attempts` 事件日志、v1.9.x 备份无损迁移、回收站/修订历史、变更流 `DbChangedEvent`、OS 密钥链多套 API 配置隔离 | 按需演进 TanStack DB 或保持 TanStack Query + 变更流自动失效 |
| **AI 流式编排与安全代理** | **Rust 安全流式代理**（`ai_proxy_stream` / `ai_proxy_abort` + Tauri `Channel` + Origin 白名单校验 + `AbortSignal` 真实断流）+ **TS Vercel AI SDK**（流式对话/思考过程/停止生成 + `streamText`/`Output.array`/`elementStream` 逐题流式导题 + **AI 对话按需 Tool Calling 检索题库/错题**）+ 原生题库学情注入 + 多模态 OCR + 填空/简答 AI 语义判卷 + BKT 知识点自动归纳 V1 | Batch API / Prompt 回归评测集 |
| **文档解析与题库摄取** | `qp-ingest`：纯 Rust 完整支持 Word（`.docx` 含表格/OMML 公式转 LaTeX/纯图提取、`.doc` OLE2 Piece Table/RTF/HTML）、PDF（`pdf_oxide` 中英文 CMap 分页提取 + 扫描件页面抽图转 OCR）、Excel（`calamine` 多工作表 `.xlsx`/`.xlsm`/`.xls`/`.xlsb`/`.ods`）；CSV 模板、解析与导出和 TOML 解析也在 `qp-ingest`。宿主负责文件授权与读写，`qp-store` 负责 Anki `.apkg` 的 SQLite 打包 | 仅当离线复杂版面 OCR 实测出现明确短板时再评估隔离方案 |
| **语义检索与查重** | `qp-embed`：默认零体积 256 维 `LocalNgramEmbedder` + 可选按需下载的纯 Rust `candle` 离线模型 `BAAI/bge-small-zh-v1.5`（512 维，零安装包膨胀、`reqwest` 断点/取消/双源镜像 + SHA-256 校验、`RwLock` 运行时热切换与跨维度自动索引迁移）+ 前端设置页管理卡片 + **两阶段混合查重**（本地向量召回候选 → AI LLM Judge 过滤高混淆难负样本），详见 [step2-embed-benchmark.md](./step2-embed-benchmark.md) | 未来按需扩展多模型注册表或接入远端 Embedding API 备选 |
| **离线组卷排版与 PDF** | `qp-typeset`：A4 标准卷 / B4 双栏卷 / 错题本模板，内置零外部包 LaTeX 数学公式与 Markdown 表格→Typst 转换器、HTML 实时预览，**桌面端已默认切换为嵌入式 `typst 0.15` 出版级 PDF 导出**（严格沙箱 `SandboxedTypstWorld` + 失败自动回退 `%PDF-1.4` + `[profile.release]` strip/thin-LTO/`opt-level="s"` 体积压缩 + `THIRD_PARTY_NOTICES.md` 随包分发），详见 [step3-typst-spike.md](./step3-typst-spike.md) | 未来按需增加更多试卷模板、自定义页眉页脚与答题卡样式 |
| **Windows 原生集成** | Rust `windows` crate 实现原生 Shell 文件图标提取（`SHGetFileInfoW`）；Tauri 原生窗口控制、文件拖拽白名单与应用内自动更新 | **[有条件]** 仅当全局框选截题 HUD、`UIAutomation` 无障碍取词、WinRT OCR 经 Rust `windows` crate 确认难以可靠实现时，再以独立窄接口评估 C++20 或 C# NativeAOT |
| **外部 Agent 生态** | `qp-mcp`：本地 HTTP MCP Server（Token 鉴权与轮换、工具调用计数） | 按需扩展写入类受控工具与 stdio 传输 |

---

## 2. 当前仓库结构

```text
QuestPilot/
├─ apps/desktop/
│  ├─ src/                    # React 19 + TS + Tailwind 4 + TanStack + ECharts 6 + Vercel AI SDK
│  │  ├─ api/                 # 基于 @questpilot/bindings 的前端强类型 API 层
│  │  ├─ entities/ai/         # Tauri Channel 安全代理 fetch、Provider 工厂、流式对话与流式导题编排
│  │  └─ ...                  # ai-chat / ai-import / csv-import / dashboard / practice / settings / updater
│  └─ src-tauri/              # Tauri 2 宿主命令层（含 ai_proxy / ai_cmd / ingest / updater / icon 等）
├─ crates/
│  ├─ qp-domain/              # 零 IO 领域模型、判分、FSRS-5、BKT、哈希去重、统一错误码
│  ├─ qp-app/                 # 应用服务编排、端口、配置方案与 AI 学情上下文
│  ├─ qp-store/               # sqlx SQLite、嵌入式迁移、旧库升级、变更流、OS 密钥链与 Anki 导出
│  ├─ qp-embed/               # EmbeddingProvider Trait 与本地 n-gram 向量检索
│  ├─ qp-ingest/              # Word (.docx/.doc) / PDF (pdf_oxide) / Excel (calamine) / CSV / TOML
│  ├─ qp-typeset/             # Typst 源码生成、HTML 预览与内置 PDF 导出
│  └─ qp-mcp/                 # 本地 MCP Server
├─ packages/
│  └─ bindings/               # tauri-specta 自动生成的唯一前后端 TS 契约
└─ docs/
   ├─ architecture/           # 架构基线与发布/契约文档
   └─ adr/                    # 架构决策记录（ADR-0001 ~ ADR-0004）
```

---

## 3. 模块边界与运行时约定

### 宿主与应用服务

- [应用状态](../../apps/desktop/src-tauri/src/state.rs)在打开数据库时一次装配仓储端口。桌面命令与开发桥取用同一套服务，MCP 和变更订阅通过 `ServicesProvider` 获取当前服务。旧库替换与原库重开会同时切换连接池和服务，并保留向量模型、广播发送端与配置方案锁。
- [配置方案服务](../../crates/qp-app/src/services/api_profiles.rs)串行处理密钥和配置变更。`SettingsPort` 的批量写入必须由实现方提供事务保证。系统密钥库与 SQLite 没有共同事务，密钥写入失败或数据库提交失败时需要补偿，补偿也失败时向调用方报告。测试使用内存密钥库。
- `qp-domain` 负责判分、错题本状态、复习调度与[混合检索打分](../../crates/qp-domain/src/semantic_search.rs)。`qp-store` 负责[练习事务](../../crates/qp-store/src/practice_tx.rs)、行映射和[向量缓存](../../crates/qp-store/src/embeddings.rs)。一次检索使用同一个向量模型，批量编码结果在写入前检查数量、维度和数值有效性。

### 命令与变更流

- [命令注册表](../../apps/desktop/src-tauri/src/lib.rs)同时驱动 Tauri 绑定和[开发桥分发](../../apps/desktop/src-tauri/src/dev_bridge/dispatch.rs)。新增命令时，启用 `dev-bridge` 编译即可检查是否遗漏分支。需要原生窗口或文件授权的能力仍受桌面环境限制。
- [变更分发](../../apps/desktop/src-tauri/src/change_feed.rs)先订阅再回放。带游标的订阅分批读到本轮水位，每批最多 500 条。日志已裁剪、数据库更换或游标超出新库水位时，订阅者收到 `fullRefresh`。只监听实时事件的客户端在广播积压后重新读取快照。
- 浏览器桥通过 `/events?sinceSeq=…` 接受起始游标，重连优先使用 `Last-Event-ID`。浏览器本地预览仅保留当前会话最近 500 条变更。AI 流式代理使用独立的 `/stream/ai-proxy` 通道，队列满时等待下游，断开时停止上游请求。
- [前端 API](../../apps/desktop/src/api/index.ts)按模块封装生成命令。对启用运行时校验的响应，先规范化支持的历史可选字段，再拒绝无效数据。组件通过实体函数或功能 Hook 处理上传、查重、导出与复习参数优化。

### 修改边界时的检查

| 变更范围 | 本地检查 | 主要覆盖 |
|---|---|---|
| 前端依赖 | `pnpm run arch:check` | TypeScript 路径别名、运行时环、跨功能引用与组件访问 API |
| Rust 依赖 | `pnpm run arch:check:rust` | Cargo 包身份、应用层依赖方向、宿主越层访问与 HTTP 客户端构造 |
| 检查脚本 | `pnpm run test:arch` | 放行与拒绝样本、缓存清理路径边界 |
| IPC 契约 | `pnpm run bindings:check` 和 `pnpm run test:api-contract` | 实际执行绑定导出、检查生成差异与前端命令调用 |
| 开发桥 | `pnpm run test:bridge` | 注册表穷尽匹配、临时数据库读写与回环 HTTP 测试 |

Rust 源码规则使用静态模式匹配，前端依赖图只解析能静态确定目标的导入。涉及行为的改动仍需运行对应的单元、集成或端到端用例。

---

## 4. 演进里程碑状态（验证驱动）

1. **已完成（Step 0 + Step 1）**：统一唯一架构文档与 ADR；落地 Rust 密钥安全流式代理（`Tauri Channel` + `AbortSignal`）与 TypeScript Vercel AI SDK 流式对话 / 逐题流式导题（`streamText` + `Output.array` / `elementStream`）。
2. **已完成并产品化（Step 2）**：建立 48 对中文 / 公式 / 中英混合 / 高混淆难负样本评测基准，落地纯 Rust `candle` `LocalBertEmbedder`（零 `ort-sys` / `fastembed` 依赖）、`qp-store` 运行时热切换与跨维度自动索引迁移、支持 `hf-mirror.com` / `huggingface.co` 双源与 SHA-256 校验的 Tauri 按需下载器、设置页模型管理卡片及两阶段混合查重，详见 [step2-embed-benchmark.md](./step2-embed-benchmark.md)。
3. **已完成并产品化（Step 3）**：完成 `qp-typeset` 纯 Rust LaTeX 公式/表格→Typst 转换器、严格沙箱 `SandboxedTypstWorld`、`typst 0.15` 嵌入式 PDF 样张实测并**默认上线至桌面端**（含失败兜底回退），配套 `[profile.release]`（`strip` + `thin LTO` + `opt-level="s"`）将 `typst_spike.exe` 压降 18%（完整 `questpilot-tauri.exe` 压缩后 `25.67 MB`）并将 [THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md) 随安装包分发，详见 [step3-typst-spike.md](./step3-typst-spike.md)。
4. **后续有条件立项**：Windows C++20 原生层、Python、Go 或 C# 仅在出现明确验收指标且现有 Rust/TS 边界无法满足时，通过小型原型对比后再单独决策。
