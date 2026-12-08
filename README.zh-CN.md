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
  <img src="https://img.shields.io/badge/React-19-171717?style=flat&logo=react&logoColor=white" alt="React 19" />
  <img src="https://img.shields.io/badge/Rust-2024-171717?style=flat&logo=rust&logoColor=white" alt="Rust 2024" />
  <img src="https://img.shields.io/badge/SQLite-WAL%20%2B%20sqlx-171717?style=flat&logo=sqlite&logoColor=white" alt="SQLite" />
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

<p><em>基于 Tauri 2 + React 19 + Rust 2024 + SQLite（sqlx WAL）构建的离线桌面应用——无需注册账号、数据完全留在本地、实时中英双语切换、全链路键盘优先。</em></p>

</div>

---

## 项目简介

市面上多数刷题与题库工具要么将数据绑定在云端订阅中，要么充斥着干扰专注的浮夸动效。**QuestPilot** 面向深度学习与考试备考场景，打造了一套沉静克制、出版级排版的本地桌面题库工作台：

- **100% 本地优先与隐私安全**：全部题库、刷题记录、错题本与 AI 对话保存在本地 SQLite 数据库；API Key 优先写入操作系统密钥库。
- **极简编辑风单色界面**：纯无色相中性灰阶（`R = G = B`）、外围微灰 + 居中悬浮白卡工作区，界面主体严守黑白秩序，仅在数据图表与关键语义反馈上引入统一克制的低饱和色彩。
- **完整学习闭环**：多格式题目导入（`AI 智能解析 / JSON / TOML / CSV / 手动录入`）→ 搜索与查重清理 → 键盘快捷刷题 → 自动错题本复习 → 支持 LaTeX 公式渲染的 AI 导师答疑。
- **生产级 Rust 与 TypeScript 工程架构**：六边形 Rust 工作区（`qp-domain` / `qp-app` / `qp-store`）、`sqlx 0.8` 异步 WAL 连接池与 v1.9→v2 无损升级、`tauri-specta` 端到端强类型契约、路径白名单安全加固与 Windows/Linux 自动化质量门禁。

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
    subgraph Renderer["前端渲染层 (React 19 + React Compiler + Vite 8 + Tailwind v4)"]
        UI["页面与领域模块\n(TanStack Router · Virtual · Form · XState v5 · Paraglide 双语)"]
        TQ["TanStack Query 5 + 实时变更同步\n(消费 DbChangedEvent 50ms 合批刷新)"]
        API["强类型契约层\n(@questpilot/bindings via tauri-specta + Zod 4)"]
        UI --> TQ --> API
    end

    subgraph Core["桌面后端内核 (Tauri 2 + Rust 2024 六边形工作区)"]
        CMD["Tauri 适配壳\napps/desktop/src-tauri/\n(全异步命令 · AuthorizedPathRegistry · 严格 CSP)"]
        APP["用例编排层\ncrates/qp-app/\n(异步 Ports · AppServices · 密钥明文清洗)"]
        DOM["零 IO 领域核心\ncrates/qp-domain/\n(QuestionKind · AppError · BLAKE3 查重 · 纯函数判分)"]
        STORE["SQLite 仓储层\ncrates/qp-store/\n(sqlx 0.8 WAL 连接池 · 嵌入式迁移 · 变更广播流)"]
        CMD --> APP --> DOM
        APP --> STORE
    end

    subgraph External["本地持久化与外部服务"]
        DB[("本地 SQLite\n(WAL + VACUUM INTO 快照)")]
        KEY["系统密钥管理器\n(Windows Credential Manager)"]
        AI["主流 AI 服务商\n(OpenAI · Claude · Gemini · DeepSeek · 千问 · 智谱 · Kimi · 自定义)"]
    end

    API -- "tauri-specta IPC 与实时事件" --> CMD
    STORE --> DB
    APP --> KEY
    CMD -- "reqwest (rustls)" --> AI
```

### 核心工程实践

1. **六边形 Rust 工作区（`qp-domain` / `qp-app` / `qp-store` / `questpilot-tauri`）**
   - 领域层零 IO 依赖（判别联合 `QuestionKind`、结构化 `AppError`/`ErrorCode`、BLAKE3 内容哈希去重、含 `proptest` 属性测试的判分引擎）；`qp-store` 应用启动时初始化唯一 `sqlx 0.8` 异步 WAL 连接池并注入 `AppState`。详见 [apps/desktop/src-tauri/ARCHITECTURE.md](apps/desktop/src-tauri/ARCHITECTURE.md)。
2. **实时变更广播流与 v1.9→v2 无损升级**
   - 每次写事务同步落库 `change_log` 并广播 `DbChangedBatch`，前端自动合批失效缓存；检测到旧库先执行 `VACUUM INTO` 强制备份再单事务无损迁移。
3. **`tauri-specta` 单一类型契约与零漂移门禁**
   - 全量 65 条命令与事件确定性导出至 `@questpilot/bindings`（`packages/bindings/src/index.ts`），CI 强卡 `git diff --exit-code` 防止前后端类型漂移。
4. **纵深安全加固**
   - API Key 写入系统密钥库并回读校验成功后立刻清除 SQLite 历史明文；`AuthorizedPathRegistry` 封堵任意路径读写与目录穿越；`tauri.conf.json` 启用严格 CSP，窗口控制走官方 `@tauri-apps/api/window` 最小权限集。
5. **现代前端底座与实时双语**
   - React 19 + React Compiler 自动记忆化、Vite 8 Rolldown（构建 ~8s，首屏 `< 250 KB gzip` 门禁）、Tailwind CSS v4、`@tanstack/react-router` / `query` / `form` / `virtual`、XState v5 刷题状态机与 Paraglide JS 2 实时无刷新中英双语切换。

---

## 技术栈

| 层级 | 技术选型 |
| :--- | :--- |
| **桌面壳层** | Tauri 2、`@tauri-apps/api/window` 能力权限、`tauri-plugin-dialog`、`tauri-specta`、严格 CSP |
| **前端框架** | React 19 + React Compiler、TypeScript 5.9、Vite 8（Rolldown）、Tailwind CSS v4 |
| **路由与状态** | TanStack Router、TanStack Query 5、TanStack Form、TanStack Virtual、XState v5、Zod 4 |
| **双语、UI 与内容** | Paraglide JS 2（`zh-CN` / `en`）、Radix UI、Framer Motion 12、Sonner、`cmdk`、Recharts、KaTeX |
| **后端与存储** | Rust（edition 2024 Workspace）、`sqlx 0.8` SQLite（WAL）、`blake3`、`reqwest`（`rustls`）、`keyring` 3、`tracing` |
| **质量保障** | `oxlint`（零告警）、`oxfmt`、Vitest 4、`proptest`、Playwright E2E、`cargo clippy -D warnings`、GitHub Actions CI |

---

## 快速开始

### 环境要求

- **Node.js** `>= 22` 与 **pnpm** `>= 10`（可通过 Corepack 启用）
- **Rust** stable 工具链（通过 [rustup](https://rustup.rs/) 安装）与 Windows MSVC C++ Build Tools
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

也可以直接前往 [GitHub Releases](https://github.com/Congmoow/QuestPilot/releases) 下载预构建好的 Windows 安装包。

---

## 配置与数据存储

- **AI API 配置**（`系统设置 → AI API`）：内置 **OpenAI**、**Claude (Anthropic)**、**Google Gemini**、**DeepSeek**、**通义千问**、**智谱 GLM**、**Kimi** 与 **自定义（OpenAI 兼容）**。
- **外观与双语**（`系统设置 → 外观`）：支持实时无刷新切换 **简体中文 / English**、浅色/深色/跟随系统、字号/字体预设与减弱动态效果。
- **数据安全与回收站**：题库删除默认软删除并保留修订历史，可在「回收站」一键恢复；「数据迁移」支持数据库健康体检与在线 WAL 快照备份。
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
│   ├── src/                     # React 19 前端（app / entities / features / shared / components / pages）
│   ├── src-tauri/               # 薄层异步 Tauri 2 适配壳、路径安全白名单与 AI/CSV/TOML 适配器
│   └── tests/unit/              # Vitest 单元与契约测试
├── crates/
│   ├── qp-domain/               # 零 IO 领域模型、错误码、BLAKE3 查重、判分与 FSRS 状态
│   ├── qp-app/                  # 异步 Ports Trait 与 AppServices 用例编排
│   └── qp-store/                # sqlx 0.8 WAL 连接池、迁移、旧库升级器、变更流与密钥库
├── packages/bindings/           # tauri-specta 自动生成的 TypeScript 契约（@questpilot/bindings）
├── docs/
│   ├── adr/                     # 架构决策记录（0001–0004）
│   ├── architecture/            # 目标架构设计文档（target-architecture-v3.md）
│   └── images/                  # README 高清展示截图
├── scripts/                     # 双语一致性门禁、首屏体积预算脚本与资源优化
├── tests/e2e/                   # Playwright 端到端与 Tauri 发布冒烟测试
└── .github/workflows/           # Windows + Ubuntu CI 与 NSIS 发布流水线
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
