<div align="center">

<h1>QuestPilot</h1>

<p>
  <strong>本地优先、AI 流式驱动的桌面端题库管理、FSRS 记忆复习与学习分析工作台</strong>
</p>

<p>
  <a href="README.md">English</a> &nbsp;|&nbsp; 简体中文
</p>

<p>
  <a href="https://github.com/Congmoow/QuestPilot/actions/workflows/ci.yml">
    <img src="https://github.com/Congmoow/QuestPilot/actions/workflows/ci.yml/badge.svg" alt="CI Status" />
  </a>
  <img src="https://img.shields.io/badge/Tauri-2.x-171717?style=flat&logo=tauri&logoColor=white" alt="Tauri 2" />
  <img src="https://img.shields.io/badge/React-19-171717?style=flat&logo=react&logoColor=white" alt="React 19" />
  <img src="https://img.shields.io/badge/Rust-2024-171717?style=flat&logo=rust&logoColor=white" alt="Rust 2024" />
  <img src="https://img.shields.io/badge/SQLite-WAL%20%2B%20sqlx-171717?style=flat&logo=sqlite&logoColor=white" alt="SQLite" />
  <img src="https://img.shields.io/badge/TypeScript-5.9-171717?style=flat&logo=typescript&logoColor=white" alt="TypeScript" />
  <img src="https://img.shields.io/badge/Vercel%20AI%20SDK-Streaming-171717?style=flat" alt="Vercel AI SDK" />
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-MIT-2D7356?style=flat" alt="MIT License" />
  </a>
</p>

<p>
  <a href="#界面展示">界面展示</a> &nbsp;·&nbsp;
  <a href="#核心功能">核心功能</a> &nbsp;·&nbsp;
  <a href="#设计语言与交互打磨">设计语言</a> &nbsp;·&nbsp;
  <a href="#系统架构与工程亮点">系统架构</a> &nbsp;·&nbsp;
  <a href="#快速开始">快速开始</a> &nbsp;·&nbsp;
  <a href="#测试与-ci-质量闸门">测试与 CI</a>
</p>

<br />

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/dashboard-dark.png" />
  <source media="(prefers-color-scheme: light)" srcset="docs/images/dashboard-light.png" />
  <img src="docs/images/dashboard-light.png" alt="QuestPilot 数据看板预览" width="920" />
</picture>

<p><em>基于 Tauri 2 + React 19 + Rust 2024 + SQLite（sqlx WAL）+ Vercel AI SDK 构建的离线桌面学习工作台——无需注册账号、零外挂子进程、实时中英双语切换、全链路键盘优先。</em></p>

</div>

---

## 项目简介

市面上多数刷题与题库工具要么将数据绑定在云端订阅中，要么充斥着干扰专注的浮夸动效。**QuestPilot** 面向深度学习与考试备考场景，打造了一套沉静克制、工程级可靠的本地桌面题库工作台：

- **100% 本地优先与隐私安全**：全部题库、刷题记录、FSRS 复习状态、错题本与 AI 对话保存在本地 SQLite 数据库；多套 AI API 密钥隔离存放在操作系统密钥管理器中，由 Rust 安全流式代理独占注入，密钥永不暴露给前端。
- **极简编辑风单色界面**：纯无色相中性灰阶（`R = G = B`）、外围微灰 + 居中悬浮白卡工作区、Apache ECharts 6 多维数据图表，界面主体严守黑白秩序，仅在图表与关键语义反馈上引入克制色板。
- **全链路智能学习闭环**：原生支持 **Word / PDF / Excel / 图片 OCR / JSON / TOML / CSV** 上传并**逐题流式解析** → 精确与语义查重 → 键盘快捷刷题（**本地数学/标点容错 + AI 填空/简答语义判卷**）→ **FSRS-5 间隔记忆复习** → **流式 AI 导师答疑**（原生感知题库与学情、支持图片与文档上传、内置本地 MCP 服务）。
- **生产级 Rust + TypeScript 单程序工程**：模块化 Rust 工作区（`qp-domain` / `qp-app` / `qp-store` / `qp-embed` / `qp-ingest` / `qp-typeset` / `qp-mcp`）、`sqlx 0.8` 异步 WAL 连接池、`tauri-specta` 端到端强类型契约、Tauri Channel 安全流式代理、应用内自动更新与自动化 CI 门禁。

---

## 界面展示

### 1. 多维 ECharts 6 学习分析看板与独立操作日志页
紧凑四列指标卡、**FSRS 未来 14 天复习预测**、**学习热力图**（支持「活跃期 / 近 90 天」切换）、**各题库题量与正确率对比（点击柱条联动下钻趋势）**、近期每日正误结构与 **BKT 知识点掌握度切换**、单题库正确率曲线、题型分布环图，以及独立拆出的**操作日志**页面。

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/dashboard-light.png" alt="数据看板 亮色模式" />
      <br /><sub><strong>亮色模式</strong> — 低对比微灰外框（<code>#FAFAFA</code>）衬托居中悬浮白卡（<code>#FFFFFF</code>）</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/dashboard-dark.png" alt="数据看板 暗色模式" />
      <br /><sub><strong>暗色模式</strong> — 纯中性黑曜石阶（<code>#0D0D0D</code> / <code>#161616</code>），深度优化暗色图表网格与配色</sub>
    </td>
  </tr>
</table>

### 2. 结构化题库管理、离线组卷排版与 AI 判卷刷题
支持 5 大题型的分页管理、关键词与语义检索、精确/语义去重、**离线组卷排版实时预览与 PDF / Typst / HTML 导出**、Anki `.apkg` 导出与回收站一键恢复；刷题模式提供全键盘操作（`A–D` / `1–4` / `Enter`）、**CortexJS 数学等价判分**及**填空题/简答题 AI 语义判卷与人工改判**。

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/question-bank.png" alt="题库详情与题目管理" />
      <br /><sub><strong>题库预览</strong> — 柔和鼠尾草绿答案高亮、语义查重、离线排版预览与 Anki 导出</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/practice-quiz.png" alt="专注随机练题" />
      <br /><sub><strong>随机练题</strong> — 沉浸式答题卡片、本地标点/数学容错与 AI 语义判卷点评</sub>
    </td>
  </tr>
</table>

### 3. 全格式文档导入（Word / PDF / Excel / OCR）与流式 AI 问答
「题目导入」完整支持 **Word（`.docx` 含 OMML 公式与表格 / `.doc`）**、**PDF（`.pdf`，扫描件自动抽图转 OCR）**、**Excel（`.xlsx` / `.xls` / `.xlsb` / `.ods`）**、截图（`Ctrl+V` 贴图 / 上传图片）、Markdown、JSON、TOML 与 CSV，以紧凑桌面文件图标卡片展示，并基于 Vercel AI SDK（`streamText` + `Output.array` / `elementStream`）实现**边解析边逐题上屏与随时停止解析**；「AI 问答」支持**逐字流式输出、推理思考过程折叠、停止生成**，原生感知本地题库与错题学情，支持左下角 `+` 号菜单及拖拽上传图片与 Word / PDF / Excel 文档。

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/question-import.png" alt="多格式题目导入" />
      <br /><sub><strong>题目导入</strong> — Word / PDF / Excel / 图片 OCR 流式逐题解析、桌面文件卡片与右侧即时编辑</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/ai-chat-dark.png" alt="AI 问答与 LaTeX 公式渲染" />
      <br /><sub><strong>流式 AI 问答</strong> — 实时打字机输出、思考过程折叠、停止生成、KaTeX 公式与多格式附件上传</sub>
    </td>
  </tr>
</table>

### 4. 分栏悬浮系统设置、多套 API 方案、本地 MCP 与应用内自动更新
左下角一键呼出平滑居中浮现的设置弹窗，支持外观与实时双语定制、**多套 AI API 配置保存与一键切换**（按配置槽位隔离 OS 密钥库）、**本地 MCP 服务启停与 Token 轮换**、**FSRS 参数一键优化**、数据库体检与 WAL 快照；检测到 GitHub Releases 新版本时，左侧菜单栏上方自动显示**向上绿色箭头更新按钮**直接下载安装。

<p align="center">
  <img src="docs/images/settings-appearance.png" alt="系统设置外观悬浮窗" width="840" />
</p>

---

## 核心功能

| 功能模块 | 核心能力 |
| :--- | :--- |
| **学习分析看板与日志** | Apache ECharts 6 多维图表：FSRS 14 天复习预测、学习热力图（活跃期/近 90 天）、各题库题量与正确率联动对比、每日正误结构/BKT 掌握度切换、单题库趋势曲线、题型环图，以及独立「操作日志」页 |
| **题库管理与生态导出** | 题库增删改查、分页与关键词/语义检索（默认零体积 n-gram，支持设置页按需下载纯 Rust `BGE-Small-ZH` 本地语义模型）、BLAKE3 精确去重与两阶段混合语义查重（向量召回 + AI 终判）、软删除回收站与修订历史；支持**嵌入式 Typst 0.15 出版级离线 PDF 组卷**（A4 标准卷 / B4 双栏 / 错题本，含 LaTeX 公式与表格排版）、Anki `.apkg` 与 CSV 导出 |
| **全格式文档与流式导入** | 纯 Rust 原生解析 **Word**（`.docx` 含 OMML→LaTeX 与表格、`.doc` OLE2/RTF）、**PDF**（`pdf_oxide` 中英文分页提取 + 扫描件自动抽图 OCR）、**Excel**（`calamine` 多工作表 `.xlsx`/`.xls`/`.xlsb`/`.ods`）、**图片 OCR**（`Ctrl+V` / 上传 / 拖拽）、JSON、TOML、CSV 与手动草稿；AI 解析基于 `Output.array` + `elementStream` 逐题流式上屏且支持中途停止保留结果 |
| **专注刷题与 AI 判卷** | 全键盘快捷键（`A–D` / `1–4` / `Enter`）、CortexJS 数学等价判分、填空题本地标点/空格容错，以及填空题与简答题 **AI 语义判卷**（评分、逐空判定、要点命中/缺失反馈与人工改判） |
| **错题本与 FSRS-5 复习** | 练习答错自动归集、自定义移出阈值；内置 **FSRS-5 间隔记忆队列**（重来 / 困难 / 良好 / 简单四档评分）与一键 FSRS 参数优化 |
| **流式 AI 问答工作台** | **Rust 密钥安全流式代理 + Vercel AI SDK** 实时打字机输出、深度思考过程折叠、即时**停止生成**（`AbortSignal` 真实断流）；原生默认注入本地题库/错题/学情上下文；支持 `+` 号菜单、`Ctrl+V` 贴图与拖拽上传图片及 Word / PDF / Excel / 文本代码文件 |
| **多套 API、MCP 与自动更新** | 支持保存多套 AI API 配置并一键切换（每套独立密钥链槽位）；内置本地 HTTP **MCP Server** 供 Claude / Cursor / Antigravity 调用；左侧菜单栏上方绿色向上箭头提供 **GitHub Releases 应用内一键更新** |
| **快捷命令与数据安全** | `Ctrl/Cmd + K` 全局命令面板；首次启动自动探测旧版 Electron 数据库并支持先备份再替换无损迁移；数据库完整性体检与 `VACUUM INTO` 在线快照 |

---

## 设计语言与交互打磨

- **纯无色相中性灰阶（`R = G = B`）**：全站壳层、侧边栏、卡片与边框全面去除冷灰蓝偏，亮色模式温润通透、暗色模式沉静锐利。
- **克制统一的语义与图表色板**：非图表文字严守黑白灰；全局红、绿、琥珀与静谧蓝统一标定在同等柔和饱和度，暗色图表网格线、渐变填充与环图描边均单独精细调校。
- **无障碍桌面交互组件**：基于 Radix UI（`Dialog`、`AlertDialog`、`DropdownMenu`、`Tooltip`、`ScrollArea`）、`cmdk` 与 Windows 原生 Shell 文件图标（`SHGetFileInfoW` + `PDF`/`DOCX`/`XLSX`/`JSON`/`TOML`/`MD` 折角徽标降级）构建，弹窗平滑居中浮现且无滞留 Tooltip。

---

## 系统架构与工程亮点

QuestPilot 坚持**单一桌面程序交付、零外挂子进程**，由 TypeScript 体验/AI 流式编排层与模块化 Rust 桌面内核协同驱动（详见唯一生效架构基线 [docs/architecture/target-architecture-v3.md](docs/architecture/target-architecture-v3.md)）：

```mermaid
flowchart LR
    subgraph Renderer["前端渲染与 AI 编排层 (React 19 + Vite 8 + Tailwind v4)"]
        UI["页面与领域模块\n(TanStack Router · Virtual · Form · XState v5 · ECharts 6 · Paraglide)"]
        AISDK["Vercel AI SDK 流式编排\n(streamText · Output.array / elementStream · Zod 4 · AbortSignal)"]
        API["强类型契约层\n(@questpilot/bindings via tauri-specta + TanStack Query 5)"]
        UI --> AISDK
        UI --> API
    end

    subgraph Core["桌面后端内核 (Tauri 2 + Rust 2024 工作区)"]
        CMD["Tauri 适配壳与安全代理\napps/desktop/src-tauri/\n(ai_proxy 流式通道 · 同源校验 · 自动更新 · Win Shell 图标)"]
        APP["用例编排层\ncrates/qp-app/\n(异步 Ports · 学情上下文 RAG · 多配置密钥管理)"]
        DOM["零 IO 领域核心\ncrates/qp-domain/\n(QuestionKind · FSRS-5 · BKT · BLAKE3 去重 · 判分)"]
        STORE["SQLite 仓储层\ncrates/qp-store/\n(sqlx 0.8 WAL · 嵌入式迁移 · 变更流 · OS 密钥库)"]
        ENG["专项原生引擎\nqp-ingest (Word/PDF/Excel/Anki)\nqp-embed · qp-typeset · qp-mcp"]
        CMD --> APP --> DOM
        APP --> STORE
        CMD --> ENG
    end

    subgraph External["本地持久化与外部服务"]
        DB[("本地 SQLite\n(WAL + VACUUM INTO)")]
        KEY["操作系统密钥管理器\n(按配置槽位隔离)"]
        AI["主流 AI 服务商\n(OpenAI · Claude · Gemini · DeepSeek · 千问 · 智谱 · Kimi · 自定义)"]
        EXT["外部 AI Agent\n(Claude / Cursor / Antigravity)"]
    end

    API -- "tauri-specta IPC 与 DbChangedEvent" --> CMD
    AISDK -- "经 Tauri Channel 自定义 fetch" --> CMD
    STORE --> DB
    APP --> KEY
    CMD -- "密钥注入 reqwest (rustls)" --> AI
    EXT -- "本地 HTTP MCP" --> ENG
```

### 核心工程实践

1. **Rust 密钥安全流式代理 + Vercel AI SDK 编排**
   - 前端通过自定义 `fetch` 桥接 Tauri `Channel<AiProxyStreamEvent>` 驱动 AI 对话流式输出（含推理过程）与逐题流式导题（`streamText` + `Output.array` / `elementStream`）；Rust 侧强制校验目标 Origin 同源防 SSRF、去重 `Content-Type`、独占注入 OS 密钥库真实 Key、Base64 无损转发多字节中文分片，并将 `AbortSignal` 实时映射为连接断流。
2. **模块化纯 Rust 工作区（`qp-domain` / `qp-app` / `qp-store` / `qp-embed` / `qp-ingest` / `qp-typeset` / `qp-mcp`）**
   - 领域层零 IO 依赖（`QuestionKind`、`AppError`、FSRS-5、BKT、BLAKE3 去重与 `proptest`）；文档解析由纯 Rust `pdf_oxide`、`calamine`、`cfb` 与自研 OMML→LaTeX 承接，无需 Python 或外部运行时。
3. **`tauri-specta` 单一类型契约与零漂移门禁**
   - 全量命令、流式通道与实时事件确定性导出至 `@questpilot/bindings`（`packages/bindings/src/index.ts`），CI 强卡 `git diff --exit-code`。
4. **纵深桌面安全加固**
   - 多套 API Key 按配置 ID 隔离存于 OS 密钥库且 SQLite 零明文；`AuthorizedPathRegistry` 封堵任意路径读写；自动更新器仅放行官方 GitHub Releases 域名并拦截路径穿越。
5. **现代前端底座与首屏体积预算**
   - React 19 + React Compiler、Vite 8 Rolldown、Tailwind CSS v4、AI SDK Provider 路由级按需懒加载（严守首屏 `< 250 KB gzip` CI 预算）与零刷新 `zh-CN` / `en` 双语切换。

---

## 技术栈

| 层级 | 技术选型 |
| :--- | :--- |
| **桌面壳层** | Tauri 2、`@tauri-apps/api/window`、`tauri-plugin-dialog`、`tauri-specta`、Tauri Channel、严格 CSP |
| **前端框架** | React 19 + React Compiler、TypeScript 5.9、Vite 8（Rolldown）、Tailwind CSS v4 |
| **AI 流式编排** | Vercel AI SDK（`ai`、`@ai-sdk/openai-compatible`、`@ai-sdk/anthropic`、`@ai-sdk/google`）、Zod 4 |
| **路由、状态与公式** | TanStack Router、TanStack Query 5、TanStack Form、TanStack Virtual、XState v5、CortexJS Compute Engine、KaTeX |
| **双语、UI 与图表** | Paraglide JS 2（`zh-CN` / `en`）、Radix UI、Framer Motion 12、Sonner、`cmdk`、Apache ECharts 6 |
| **后端与文档引擎** | Rust 2024 Workspace、`sqlx 0.8` SQLite（WAL）、`reqwest`（`rustls`）、`keyring` 3、`pdf_oxide`、`calamine`、`cfb`、`blake3`、`windows` crate |
| **质量保障** | `oxlint`（零告警）、`oxfmt`、Vitest 4、`proptest`、Playwright E2E、`cargo clippy -D warnings`、GitHub Actions CI |

---

## 快速开始

### 环境要求

- **Node.js** `>= 22` 与 **pnpm** `>= 10`（可通过 Corepack 启用）
- **Rust** stable 工具链（通过 [rustup](https://rustup.rs/) 安装）与 Windows Visual Studio C++ 生成工具（MSVC）
- **Windows WebView2 Runtime**（Windows 10 21H2+ / Windows 11 已预装）

### 安装与本地运行

```bash
# 1. 克隆仓库并安装工作区依赖
git clone https://github.com/Congmoow/QuestPilot.git
cd QuestPilot
pnpm install

# 2. 启动完整 Tauri 桌面应用（Vite 8 热更新 + Rust 后端）
pnpm run tauri:dev

# 或仅启动前端渲染器进行界面调试
pnpm run dev
```

### 生产构建与安装包下载

```bash
# 构建前端生产产物并校核首屏体积预算
pnpm run build && pnpm run size-check

# 构建 Tauri 桌面程序与 Windows NSIS 安装包
pnpm run tauri:build
# 产物位置：target/release/bundle/nsis/QuestPilot_<version>_x64-setup.exe
```

也可以直接前往 [GitHub Releases](https://github.com/Congmoow/QuestPilot/releases) 下载预构建的 Windows 安装包，已安装客户端会在检测到新版本时通过左侧栏上方绿色向上箭头支持应用内一键更新。

---

## 配置与数据存储

- **多套 AI API 配置**（`系统设置 → AI API`）：内置 **OpenAI**、**Claude (Anthropic)**、**Google Gemini**、**DeepSeek**、**通义千问**、**智谱 GLM**、**Kimi** 与 **自定义（OpenAI 兼容）**，支持保存多套方案、一键切换、另存为新配置与连通性测试。
- **外观、双语与更新**（`系统设置 → 外观`）：支持实时无刷新切换 **简体中文 / English**、浅色/深色/跟随系统、字号/字体预设、减弱动态效果及手动检查更新。
- **本地 MCP 与 FSRS 优化**（`系统设置 → MCP 与学习引擎`）：管理本地 HTTP MCP 服务端口与 Bearer Token 轮换，以及一键 FSRS 参数优化。
- **数据安全与回收站**：题库删除默认软删除并保留修订历史，可在「回收站」一键恢复；「数据迁移」支持数据库健康体检、在线 WAL 快照备份与旧版 Electron 库安全替换。
- **本地数据库路径**：`%APPDATA%\com.questpilot.desktop\questpilot.db`，所有学习记录完全由你掌控。

---

## 测试与 CI 质量闸门

每次推送与 PR 均通过 [`.github/workflows/ci.yml`](.github/workflows/ci.yml) 自动执行前端、Windows Rust（`fmt` / `clippy -D warnings` / `cargo test` / 绑定漂移）与 Playwright 端到端回归：

```bash
pnpm run i18n:check && pnpm run i18n:build  # Paraglide 双语 key 一致性校验与编译
pnpm run lint && pnpm run format:check      # oxlint 零告警与 oxfmt 格式校验
pnpm run typecheck                          # TypeScript 严格类型检查
pnpm run test:unit                          # Vitest 前端单元与 API 契约测试
pnpm run build && pnpm run size-check       # Vite 8 构建与 < 250 KB gzip 首屏预算检查
pnpm run test:e2e                           # Playwright 端到端测试
pnpm run test:rust                          # Rust 全工作区单元、属性与集成测试
```

---

## 目录结构

```text
QuestPilot/
├── apps/desktop/
│   ├── messages/                # Paraglide JS 2 双语词条（zh-CN.json / en.json）
│   ├── src/                     # React 19 前端（app / entities / features/{ai-sdk,...} / components / pages）
│   ├── src-tauri/               # 异步 Tauri 2 适配壳、ai_proxy 安全流式代理、自动更新、Win Shell 图标与路径白名单
│   └── tests/unit/              # Vitest 单元与契约测试
├── crates/
│   ├── qp-domain/               # 零 IO 领域模型、错误码、BLAKE3 查重、判分、FSRS-5 与 BKT
│   ├── qp-app/                  # 异步 Ports Trait、AppServices 与 AI 学情上下文构建
│   ├── qp-store/                # sqlx 0.8 WAL 连接池、迁移、旧库升级器、变更流与分配置密钥库
│   ├── qp-embed/                # EmbeddingProvider Trait 与本地 n-gram 向量检索
│   ├── qp-ingest/               # Word（.docx/.doc）、PDF（pdf_oxide）、Excel（calamine）与 Anki（.apkg）
│   ├── qp-typeset/              # 离线试卷 Typst / HTML / PDF 生成器
│   └── qp-mcp/                  # 本地 HTTP MCP Server
├── packages/bindings/           # tauri-specta 自动生成的 TypeScript 契约（@questpilot/bindings）
├── docs/
│   ├── adr/                     # 架构决策记录（0001–0004）
│   ├── architecture/            # 唯一生效架构基线文档（target-architecture-v3.md）
│   └── images/                  # README 高清展示截图
├── scripts/                     # 双语一致性门禁、首屏体积预算脚本与资源优化
├── tests/e2e/                   # Playwright 端到端与 Tauri 发布冒烟测试
└── .github/workflows/           # Windows + Ubuntu CI 与 NSIS 发布流水线
```

---

## 演进路线（验证驱动）

详见唯一生效架构基线 [docs/architecture/target-architecture-v3.md](docs/architecture/target-architecture-v3.md)：

- **已完成 — 本地语义模型评测（`qp-embed`）**：基于 48 对中文 / 公式 / 中英混合 / 高混淆难负样本完成 `LocalNgramEmbedder` 与纯 Rust `fastembed`（`candle` + `BAAI/bge-small-zh-v1.5`）实测，并打通跨维度 SQLite 向量索引迁移，详见 [step2-embed-benchmark.md](docs/architecture/step2-embed-benchmark.md)
- **已完成 — 嵌入式 Typst 纵向验证（`qp-typeset`）**：落地零外部包 LaTeX 公式/表格→Typst 转换器、严格文件访问沙箱 `SandboxedTypstWorld` 与可选 `embedded-typst` 出版级 PDF 样张实测，详见 [step3-typst-spike.md](docs/architecture/step3-typst-spike.md)
- **下一步 — AI 对话 Tool Calling 与两阶段混合查重**：基于 Vercel AI SDK 支持按需调用本地题库/错题工具，并按需推进 `bge-small-zh-v1.5` 召回 + LLM 复判
- **有条件 Windows 原生扩展**：仅当全局框选截题 HUD / `UIAutomation` 取词等需求确认超出 Rust `windows` crate 能力边界时再以窄接口评估引入

---

## 许可证

本项目基于 **[MIT License](LICENSE)** 开源 — Copyright &copy; 2026 WangZhongWu。可选特性第三方许可声明见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。
