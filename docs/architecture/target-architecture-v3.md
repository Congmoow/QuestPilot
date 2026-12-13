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
| **AI 流式编排与安全代理** | **Rust 安全流式代理**（`ai_proxy_stream` / `ai_proxy_abort` + Tauri `Channel` + Origin 白名单校验 + `AbortSignal` 真实断流）+ **TS Vercel AI SDK**（流式对话/思考过程/停止生成 + `streamText`/`Output.array`/`elementStream` 逐题流式导题）+ 原生题库学情注入 + 多模态 OCR + 填空/简答 AI 语义判卷 | AI 对话 Tool Calling（按需检索题库/错题替代固定长度上下文）、Batch API / Prompt 评测集 |
| **文档解析与题库摄取** | `qp-ingest`：纯 Rust 完整支持 Word（`.docx` 含表格/OMML 公式转 LaTeX/纯图提取、`.doc` OLE2 Piece Table/RTF/HTML）、PDF（`pdf_oxide` 中英文 CMap 分页提取 + 扫描件页面抽图转 OCR）、Excel（`calamine` 多工作表 `.xlsx`/`.xlsm`/`.xls`/`.xlsb`/`.ods`）、CSV/TOML/JSON 及 Anki `.apkg` 导出 | 仅当离线复杂版面 OCR 实测出现明确短板时再评估隔离方案 |
| **语义检索与查重** | `qp-embed`：256 维确定性多粒度 n-gram 哈希（`LocalNgramEmbedder`，零体积、毫秒级），已通过 `EmbeddingProvider` Trait 隔离抽象 | **[高优先 Spike]** 建立真实中文/公式/中英混合题库评测集，对比 `fastembed-rs`（ONNX 按需下载模式）与远端 Embedding API 的召回、体积、内存与索引迁移成本后再拍板 |
| **离线组卷排版与 PDF** | `qp-typeset`：A4 标准卷 / B4 双栏卷 / 错题本模板，生成 Typst 源码、HTML 实时预览与内置纯 Rust `%PDF-1.4` 导出 | **[中高优先 Spike]** 拿真实含公式/表格试卷做样张对比，评估内嵌 `typst` crate（优先读取系统字体 + LaTeX→Typst 数学转换 + NOTICE 合规）的印刷收益与体积/编译成本 |
| **Windows 原生集成** | Rust `windows` crate 实现原生 Shell 文件图标提取（`SHGetFileInfoW`）；Tauri 原生窗口控制、文件拖拽白名单与应用内自动更新 | **[有条件]** 仅当全局框选截题 HUD、`UIAutomation` 无障碍取词、WinRT OCR 经 Rust `windows` crate 确认难以可靠实现时，再以独立窄接口评估 C++20 或 C# NativeAOT |
| **外部 Agent 生态** | `qp-mcp`：本地 HTTP MCP Server（Token 鉴权与轮换、工具调用计数） | 按需扩展写入类受控工具与 stdio 传输 |

---

## 2. 当前仓库结构

```text
QuestPilot/
├─ apps/desktop/
│  ├─ src/                    # React 19 + TS + Tailwind 4 + TanStack + ECharts 6 + Vercel AI SDK
│  │  ├─ api/                 # 基于 @questpilot/bindings 的前端强类型 API 层
│  │  ├─ features/ai-sdk/     # Tauri Channel 安全代理 fetch、Provider 工厂、流式对话与流式导题编排
│  │  └─ ...                  # ai-chat / ai-import / csv-import / dashboard / practice / settings / updater
│  └─ src-tauri/              # Tauri 2 宿主命令层（含 ai_proxy / ai_cmd / ingest / updater / icon 等）
├─ crates/
│  ├─ qp-domain/              # 零 IO 领域模型、判分、FSRS-5、BKT、哈希去重、统一错误码
│  ├─ qp-app/                 # 应用服务编排、Ports Trait、AI 学情上下文构建
│  ├─ qp-store/               # sqlx SQLite、嵌入式迁移、旧库升级、变更流、OS 密钥链多配置隔离
│  ├─ qp-embed/               # EmbeddingProvider Trait 与本地 n-gram 向量检索
│  ├─ qp-ingest/              # Word (.docx/.doc) / PDF (pdf_oxide) / Excel (calamine) / Anki (.apkg)
│  ├─ qp-typeset/             # Typst 源码生成、HTML 预览与内置 PDF 导出
│  └─ qp-mcp/                 # 本地 MCP Server
├─ packages/
│  └─ bindings/               # tauri-specta 自动生成的唯一前后端 TS 契约
└─ docs/
   ├─ architecture/           # 架构基线与发布/契约文档
   └─ adr/                    # 架构决策记录（ADR-0001 ~ ADR-0004）
```

---

## 3. 下一阶段演进顺序（验证驱动）

1. **已完成（Step 0 + Step 1）**：统一唯一架构文档与 ADR；落地 Rust 密钥安全流式代理（`Tauri Channel` + `AbortSignal`）与 TypeScript Vercel AI SDK 流式对话 / 逐题流式导题（`streamText` + `Output.array` / `elementStream`）。
2. **下一步（Step 2）**：给 `qp-embed` 建立真实中文/公式/中英混合题库查重评测基准，对比本地 ONNX（`fastembed-rs`）与可选远端 Embedding 的实际收益与资源成本。
3. **后续（Step 3）**：用真实含公式试卷完成嵌入式 Typst 样张与包体/字体评估，再决定是否合入主干。
4. **按需立项**：Windows C++20 原生层、Python、Go 或 C# 仅在出现明确验收指标且现有 Rust/TS 边界无法满足时，通过小型原型对比后再单独决策。
