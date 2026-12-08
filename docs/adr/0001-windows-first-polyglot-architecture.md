# ADR-0001: 聚焦 Windows 的 4 语言单二进制桌面架构

- **状态**：已接受（2026-12-08）
- **背景**：QuestPilot 需兼顾小包体（~10–15 MB）、富文本/数学公式/流式 AI 渲染体验、本地离线存储与向量检索、出版级试卷 PDF 导出，以及 Windows 系统级原生交互（框选截题、无障碍取词、Win11 贴靠与材质）。开发与验收主力环境为 Windows，缺乏常备 macOS 实体机。

## 决策

1. **平台范围**：现阶段只发布 Windows（WebView2）桌面版；核心 Rust 代码保持平台无关的良好分层，但不维护 macOS 专属原生层与 macOS 签名公证发布链。
2. **4 语言编译期融合，零外挂常驻子进程**：
   - **Rust（Tauri 2）**：数据存储、全文/向量检索、FSRS 调度与优化、文档解析、密钥安全代理、MCP、宿主进程；
   - **TypeScript（React 19 + Vite 8）**：响应式 UI、实时数据视图、数学等价判分（CortexJS）与 Vercel AI SDK 编排；
   - **Typst**（`typst` crate 内嵌）：离线毫秒级出版 PDF 试卷导出；
   - **C++20**（`C++/WinRT` + `WIL` + `cxx` 静态链接）：Windows 框选截图 HUD、`UIAutomation` 无障碍取词、WinRT OCR、Win11 贴靠与 Shell 图标。

## 后果

- **正面**：所有原生能力编译进单一可执行文件，无外部运行时或子进程运维故障；渲染引擎统一为 Chromium/WebView2，极大降低跨引擎排错成本。
- **权衡**：未来若开启 macOS 发行，需按 `qp-win-native` 定义的 trait 补齐 macOS 实现（或跨平台兜底）并配置 Apple 公证。
