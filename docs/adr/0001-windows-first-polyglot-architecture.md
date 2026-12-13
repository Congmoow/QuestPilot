# ADR-0001: 聚焦 Windows 的单二进制桌面架构（Rust + TypeScript 核心与条件扩展边界）

- **状态**：已接受（2026-12-08；2026-12-13 修订以对齐实际落地与验证门禁）
- **背景**：QuestPilot 需兼顾轻量安装包、富文本/数学公式/流式 AI 渲染体验、本地离线存储与检索、试卷导出及 Windows 桌面交互。开发与验收主力环境为 Windows，缺乏常备 macOS 实体机。

## 决策

1. **平台范围**：现阶段只发布 Windows（WebView2）桌面版；核心 Rust crate 保持平台无关的分层边界，但不维护 macOS 专属原生层与 macOS 签名公证发布链。
2. **双语言主力边界，零外挂常驻子进程**：
   - **Rust（Tauri 2）**：数据存储、全文/向量检索、FSRS 调度与优化、Word/PDF/Excel 文档解析、OS 密钥链与 LLM 安全流式代理、本地 MCP、应用内更新、Windows 系统 API（优先通过 `windows` crate 实现）与宿主进程；
   - **TypeScript（React 19 + Vite 8）**：响应式 UI、数学等价判分（CortexJS）与 Vercel AI SDK 流式编排（`streamText` + `Output.array` / `elementStream` + Zod 校验）。
3. **条件扩展项（先做纵向验证，不预先引入）**：
   - **嵌入式 Typst（`typst` crate）**：需通过真实含公式试卷样张、系统字体加载策略与包体/编译成本评估后再决定是否嵌入；
   - **Windows C++20 原生层（`C++/WinRT` + `WIL` + `cxx`）**：仅当全局框选截题 HUD、`UIAutomation` 无障碍取词、WinRT OCR 等明确需求经现有 Rust `windows` crate 确认受限时，再以独立窄接口引入，绝不迁入文档解析、数据库或通用业务逻辑。

## 后果

- **正面**：不为“多语言”本身背负额外运行时或构建税；所有核心能力静态编译进单一桌面程序，无外部子进程运维故障；渲染引擎统一为 WebView2，降低排错成本。
- **权衡**：未来若开启 macOS 发行或引入专门原生能力，需沿现有端口/Trait 边界补齐平台实现并单独通过发布验收。
