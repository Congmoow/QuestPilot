<div align="center">

<h1>QuestPilot</h1>

<p>
  <strong>本地优先、AI 驱动的桌面端题库管理、专注刷题与学习分析工作台</strong>
</p>

<p>
  <a href="README.md">English</a> &nbsp;|&nbsp; 简体中文
</p>

<p>
  <a href="https://github.com/Congmoow/QuestPilot/actions/workflows/ci.yml">
    <img src="https://github.com/Congmoow/QuestPilot/actions/workflows/ci.yml/badge.svg" alt="CI Status" />
  </a>
  <img src="https://img.shields.io/badge/Tauri-2.x-171717?style=flat&logo=tauri&logoColor=white" alt="Tauri 2" />
  <img src="https://img.shields.io/badge/React-18-171717?style=flat&logo=react&logoColor=white" alt="React 18" />
  <img src="https://img.shields.io/badge/Rust-2021-171717?style=flat&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/SQLite-Local--First-171717?style=flat&logo=sqlite&logoColor=white" alt="SQLite" />
  <img src="https://img.shields.io/badge/TypeScript-5.9-171717?style=flat&logo=typescript&logoColor=white" alt="TypeScript" />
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

<p><em>基于 Tauri 2 + React 18 + Rust + SQLite 构建的离线桌面应用——无需注册账号、数据完全留在本地、全链路键盘优先。</em></p>

</div>

---

## 项目简介

市面上多数刷题与题库工具要么将数据绑定在云端订阅中，要么充斥着干扰专注的浮夸动效。**QuestPilot** 面向深度学习与考试备考场景，打造了一套沉静克制、出版级排版的本地桌面题库工作台：

- **100% 本地优先与隐私安全**：全部题库、刷题记录、错题本与 AI 对话保存在本地 SQLite 数据库；API Key 优先写入操作系统密钥库。
- **极简编辑风单色界面**：纯无色相中性灰阶（`R = G = B`）、外围微灰 + 居中悬浮白卡工作区，界面主体严守黑白秩序，仅在数据图表与关键语义反馈上引入统一克制的低饱和色彩。
- **完整学习闭环**：多格式题目导入（`AI 智能解析 / JSON / TOML / CSV / 手动录入`）→ 搜索与查重清理 → 键盘快捷刷题 → 自动错题本复习 → 支持 LaTeX 公式渲染的 AI 导师答疑。
- **生产级 Rust 与 TypeScript 工程架构**：后端严格三层解耦（`Command → Service → Repository`）、原子化 SQLite 事务、Zod 边界契约校验与 GitHub Actions 自动化质量门禁。

---

## 界面展示

### 1. 亮 / 暗双色数据看板
单行四列核心指标、随节点正确率动态映射红/绿双色的趋势曲线与渐变区域、克制配色的题型分布环图、题库快览与最近动态时间线。

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/dashboard-light.png" alt="数据看板 亮色模式" />
      <br /><sub><strong>亮色模式</strong> — 低对比微灰外框（<code>#FAFAFA</code>）衬托居中悬浮白卡（<code>#FFFFFF</code>）</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/dashboard-dark.png" alt="数据看板 暗色模式" />
      <br /><sub><strong>暗色模式</strong> — 纯中性黑曜石阶（<code>#0D0D0D</code> / <code>#161616</code>），无蓝偏更护眼</sub>
    </td>
  </tr>
</table>

### 2. 结构化题库预览与专注刷题
支持 5 大题型的分页管理、关键字检索、题型筛选、重复题清理与 CSV 导出；刷题模式提供专注进度条与全键盘操作（`A–D` / `1–4` 选题、`Enter` 确认）。

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/question-bank.png" alt="题库详情与题目管理" />
      <br /><sub><strong>题库预览</strong> — 柔和鼠尾草绿答案高亮、解析展开、查重去重与导出</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/practice-quiz.png" alt="专注随机练题" />
      <br /><sub><strong>随机练题</strong> — 沉浸式答题卡片、键盘快捷键与即时解析反馈</sub>
    </td>
  </tr>
</table>

### 3. 多格式题目导入与支持 LaTeX 的 AI 问答
「题目导入」将 AI 智能解析、JSON 与 TOML 批量导入统一在同一简洁编辑区中，均支持系统文件选择与拖拽自动解析；「AI 问答」采用现代编辑风对话流与 KaTeX 数学公式渲染。

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/question-import.png" alt="多格式题目导入" />
      <br /><sub><strong>题目导入</strong> — AI / JSON / TOML 三模式统一文件选择器与右侧实时解析卡片</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/ai-chat-dark.png" alt="AI 问答与 LaTeX 公式渲染" />
      <br /><sub><strong>AI 问答</strong> — 柔和用户气泡、无边框 Markdown / KaTeX 推导、自定义 Prompt 与历史记录</sub>
    </td>
  </tr>
</table>

### 4. 分栏悬浮系统设置与外观定制
左下角一键呼出居中悬浮设置弹窗，内置独立「外观」模块（浅色/深色/跟随系统、4 档全局字号、无衬线/衬线/等宽字体、减弱动态效果及实时排版预览），同时集中管理主流 AI API、错题移除阈值、Prompt 与旧库迁移。

<p align="center">
  <img src="docs/images/settings-appearance.png" alt="系统设置外观悬浮窗" width="840" />
</p>

---

## 核心功能

| 功能模块 | 核心能力 |
| :--- | :--- |
| **题库管理** | 题库增删改查；分页浏览、关键字检索、按题型筛选、精确/AI 查重去重、带 UTF-8 BOM 的 Excel 兼容 CSV 导出 |
| **五大题型** | 单选题、多选题、判断题、填空题（自动识别 `___` / `＿＿` / `（ ）` 空栏）、简答题（支持对照参考答案自评） |
| **题目导入** | 手动录入（自动草稿恢复）、CSV 标准模板导入、AI 自然语言解析导入、JSON 与 TOML 批量导入（支持中英文字段名、文件拖拽与文件选择器） |
| **专注刷题** | 随机抽题、快捷键作答（`A–D` / `1–4`、`Enter`）、支持提前交卷、即时判分解析与正确率趋势追踪 |
| **错题本闭环** | 练习答错自动归集；可自定义「连续答对次数」自动移出阈值；支持按题库筛选与随机练错题 |
| **AI 问答工作台** | 本地持久化多轮对话、Markdown + GFM + KaTeX 公式渲染、自定义系统 Prompt 角色、主流大模型协议适配 |
| **快捷命令与外观** | `Ctrl/Cmd + K` 全局命令面板；悬浮设置弹窗支持主题、全局字号、界面字体与减弱动效即时生效 |
| **旧版数据迁移** | 首次启动自动探测旧版 Electron 数据库并平滑迁移，存在冲突时提供「先备份再替换」安全引导 |

---

## 设计语言与交互打磨

- **纯无色相中性灰阶（`R = G = B`）**：全站壳层、侧边栏、卡片与边框全面去除冷灰蓝偏，亮色模式温润通透、暗色模式沉静锐利。
- **克制统一的语义与图表色板**：非图表文字严守黑白灰；全局红、绿、琥珀与静谧蓝统一标定在同等柔和饱和度，正确率曲线与渐变填充严格以红（低）与绿（高）两色直观表达波动。
- **无障碍桌面交互组件**：基于 Radix UI（`Dialog`、`AlertDialog`、`DropdownMenu`、`Tooltip`、`ScrollArea`）、`cmdk` 与 Phosphor Duotone 轻双色单色图标构建，兼具原生居中缩放动效与完整键盘可达性。

---

## 系统架构与工程亮点

QuestPilot 采用响应式 TypeScript 渲染层与严格分层的 Rust 桌面内核协同架构：

```mermaid
flowchart LR
    subgraph Renderer["前端渲染层 (React 18 + TypeScript + Vite 5)"]
        UI["页面与领域模块\n(Radix UI · Tailwind · Recharts · KaTeX)"]
        TQ["TanStack Query 5\n(缓存 · 去重 · 失效刷新)"]
        API["类型化 IPC 适配层\n(src/api/index.ts + Zod 4 边界校验)"]
        UI --> TQ --> API
    end

    subgraph Core["桌面后端内核 (Tauri 2 + Rust 2021)"]
        CMD["Command 层\nsrc-tauri/src/commands/\n(参数解析 · 薄层转发 · 零 SQL)"]
        SVC["Service 层\nsrc-tauri/src/services/\n(领域规则 · 跨库编排)"]
        REPO["Repository 层\nsrc-tauri/src/database/repositories/\n(with_connection / with_transaction)"]
        STORE["DatabaseStore\n(RefCell<Connection> · 版本化迁移)"]
        CMD --> SVC --> REPO --> STORE
    end

    subgraph External["本地持久化与外部服务"]
        DB[("本地 SQLite\n(bundled rusqlite)")]
        KEY["系统密钥管理器\n(keyring / Credential Manager)"]
        AI["主流 AI 服务商\n(OpenAI · Claude · Gemini · DeepSeek · 千问 · 智谱 · Kimi · 自定义)"]
    end

    API -- "Tauri IPC (invoke)" --> CMD
    STORE --> DB
    SVC --> KEY
    CMD -- "reqwest (rustls)" --> AI
```

### 核心工程实践

1. **严格三层 Rust 后端（`Command → Service → Repository`）**
   - Command 层仅负责解析参数与调用服务，严禁编写 SQL；Service 层聚合业务规则（阈值判断、级联保护、分页逻辑）；Repository 层统一通过 `DatabaseStore::with_connection` 与 `with_transaction` 访问数据库。完整架构约束见 [src-tauri/ARCHITECTURE.md](src-tauri/ARCHITECTURE.md)。
2. **事务安全的原子批处理**
   - 批量导题与错题本结算（孤儿清理、错误计数 upsert、答对计数递增、达阈值移除）封装在单个 `rusqlite::Transaction` 中，任一环节失败自动整体回滚。
3. **异步 AI 命令的 `!Send` 两阶段模式**
   - `DatabaseStore` 内部持有 `RefCell<Connection>`（`!Send`）。所有异步 AI 命令在任何 `.await` 之前完成数据库读写并显式释放 Store，在零 `unsafe` 前提下满足 Rust `Send` 约束。
4. **系统级凭据保护**
   - AI API Key 优先写入操作系统凭据管理器（Windows Credential Manager，基于 `keyring` crate），前端界面永不回显明文 Key，仅展示脱敏预览并兼容旧版本平滑迁移。
5. **幂等的版本化 Schema 迁移**
   - 通过 `schema_migrations` 表追踪数据库版本，`DatabaseStore::open` 启动时按序幂等执行待迁移脚本。
6. **端到端类型契约防线**
   - 前端所有桌面调用统一收敛至 `src/api/index.ts`，由 TanStack Query 管理缓存并通过 Zod 4 在 IPC 边界执行运行时校验，提前捕获前后端 Schema 漂移。

---

## 技术栈

| 层级 | 技术选型 |
| :--- | :--- |
| **桌面壳层** | Tauri 2、`tauri-plugin-dialog`、无边框自定义窗口控制 |
| **前端框架** | React 18、TypeScript 5.9、React Router 6、Vite 5 |
| **数据与校验** | TanStack Query 5、Zod 4 |
| **UI 与动效** | Tailwind CSS 3、Radix UI Primitives、Framer Motion 11、Sonner、`cmdk`、Phosphor Duotone + Lucide Icons |
| **图表与富文本** | Recharts 2、`react-markdown` 10、`remark-gfm`、`remark-math`、`rehype-katex`（KaTeX） |
| **数据解析** | `smol-toml`、PapaParse、Rust `csv` / `toml` crates |
| **后端与存储** | Rust（edition 2021）、SQLite（`rusqlite` 0.32 bundled）、`reqwest` 0.13（`rustls`）、`keyring` 3、`thiserror`、`tracing` |
| **质量保障** | ESLint 9（`--max-warnings 0`）、Prettier 3、Vitest 4、Playwright E2E、Rust `cargo test`、GitHub Actions CI |

---

## 快速开始

### 环境要求

- **Node.js** `>= 20` 与 **npm** `>= 10`
- **Rust** stable 工具链（可通过 [rustup](https://rustup.rs/) 安装）
- **Windows WebView2 Runtime**（Windows 10 21H2+ / Windows 11 已预装）

### 安装与本地运行

```bash
# 1. 克隆仓库并安装依赖
git clone https://github.com/Congmoow/QuestPilot.git
cd QuestPilot
npm install

# 2. 启动完整 Tauri 桌面应用（Vite 热更新 + Rust 后端）
npm run tauri:dev

# 或仅启动前端渲染器进行界面调试
npm run dev
```

### 生产构建与安装包下载

```bash
# 构建前端生产产物
npm run build

# 构建 Tauri 桌面程序与 Windows NSIS 安装包
npm run tauri:build
# 产物位置：src-tauri/target/release/bundle/nsis/QuestPilot_<version>_x64-setup.exe
```

也可以直接前往 [GitHub Releases](https://github.com/Congmoow/QuestPilot/releases) 下载预构建好的 Windows 安装包。

---

## 配置与数据存储

- **AI API 配置**（`系统设置 → AI API`）：内置 **OpenAI**、**Claude (Anthropic)**、**Google Gemini**、**DeepSeek**、**通义千问 (阿里)**、**智谱 GLM**、**Kimi (Moonshot)** 与 **自定义（OpenAI 兼容）** 8 个主流选项；Claude / Gemini 自动走专用协议，其余统一使用 `/v1/chat/completions`。
- **错题本阈值**（`系统设置 → 错题本`）：自定义连续答对多少次后自动移出错题本（默认 `3` 次）。
- **本地数据库路径**：`%APPDATA%\com.questpilot.desktop\questpilot.db`，所有学习记录完全由你掌控。

---

## 测试与 CI 质量闸门

每次推送与 PR 均通过 [`.github/workflows/ci.yml`](.github/workflows/ci.yml) 自动执行代码规范、类型检查、单元测试、生产构建与 Playwright 端到端回归：

```bash
npm run lint           # ESLint 检查（--max-warnings 0）
npm run format:check   # Prettier 格式校验
npx tsc --noEmit       # TypeScript 严格类型检查
npm test               # Vitest 前端单元与 API 契约测试（10 文件，51 用例）
npm run build          # Vite 生产构建
npm run test:e2e       # Playwright 端到端测试（23 用例）
npm run test:rust      # Rust 后端集成与单元测试（38 个 #[test] 用例）
```

| 测试套件 | 目录位置 | 覆盖范围 |
| :--- | :--- | :--- |
| **前端单元与契约测试** | `tests/unit/` | 运行时适配器、Zod 契约、TOML 解析、填空解析、LaTeX 预处理、外观偏好与语义色板算法 |
| **端到端测试（Playwright）** | `tests/e2e/` | 题库管理、手动录入、CSV 导入、AI/JSON/TOML 文件导入、AI 问答、设置脱敏与 Tauri 发布冒烟 |
| **Rust 后端测试** | `src-tauri/tests/` 与 `src-tauri/src/` | Repository CRUD、原子事务回滚、Schema 迁移、旧库迁移与错题本全生命周期 |

---

## 目录结构

```text
QuestPilot/
├── docs/images/                 # README 高清作品集展示截图
├── src/
│   ├── api/                     # 类型化 Tauri invoke 适配层、运行时归一化与 Zod Schema
│   ├── components/              # 顶栏壳层、侧边导航、Radix UI 基础组件与极简图标库
│   ├── contexts/                # 题库全局 React Context
│   ├── features/                # 领域模块（dashboard / ai-chat / ai-import / practice / questions / settings / wrong-book）
│   ├── lib/                     # 外观配置持久化、统一语义色板、LaTeX 与工具函数
│   └── pages/                   # 路由级主视图
├── src-tauri/
│   ├── src/
│   │   ├── commands/            # 薄层 Tauri IPC 命令入口
│   │   ├── services/            # 领域服务与业务规则编排
│   │   ├── database/            # SQLite 存储、版本化迁移与各领域 Repository
│   │   ├── ai.rs                # 多服务商 AI HTTP 客户端（rustls）
│   │   └── keystore.rs          # 操作系统密钥库集成
│   └── tests/                   # Rust 集成测试套件
├── tests/
│   ├── unit/                    # Vitest 单元与契约测试
│   └── e2e/                     # Playwright 端到端测试
└── .github/workflows/           # CI 与发布流水线
```

---

## 路线图

- 接入间隔重复算法（SM-2 / FSRS），与错题本复习队列联动
- 支持加密本地备份导出与一键快照恢复
- 增强跨题库知识点标签体系与掌握度热力图
- 拓展 macOS 与 Linux 原生发行包构建

---

## 许可证

本项目基于 **[MIT License](LICENSE)** 开源 — Copyright &copy; 2026 WangZhongWu。
