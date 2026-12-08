# QuestPilot 终局架构 v3（定稿版）

> 原则：哪一层换专门语言效果更好就换，但全部原生语言在编译期静态合入单一桌面程序，零外挂常驻子进程、零运行时环境配置。

## 0. 定位与已确认决策

- **平台范围**：现阶段只发布 Windows（WebView2）桌面版；核心 Rust 代码保留跨平台边界，暂不维护 macOS/Linux/移动端/云端同步/网盘同步。
- **4 语言单程序交付**：
  - **Rust（Tauri 2）**：数据底座（`sqlx` + SQLite + FTS5 + `sqlite-vec`）、本地嵌入（`fastembed`）、FSRS 调度与优化器（`fsrs-rs`）、文档解析、密钥安全代理、本地 MCP（`rmcp`）、宿主进程。
  - **TypeScript（React 19 + Compiler + TS 7 + Vite 8）**：响应式 UI（TanStack Router / DB / Form / Virtual、XState v5、shadcn on Base UI + Tailwind 4、TipTap 3 + MathLive + CortexJS 数学判分、Streamdown、ECharts 6、Paraglide JS 2 双语）与 AI 编排（Vercel AI SDK、Batch API、缓存、`promptfoo`）。
  - **Typst**（`typst` crate 内嵌）：离线毫秒级出版 PDF 试卷/答案册/错题本导出。
  - **C++20**（`C++/WinRT` + `WIL` + `cxx` 静态链接）：Windows 框选截图 HUD、`UIAutomation` 无障碍取词、WinRT OCR、Win11 贴靠布局与图标提取。
- **明确否决**：本地 Python Sidecar（Docling / MinerU / PyTorch）、Go / Wails v3、C# NativeAOT、Electron、现阶段 macOS / Swift 发行（详见 `docs/adr/`）。

## 1. 单仓结构

```text
questpilot/
├─ apps/desktop/{src, src-tauri}
├─ crates/
│  ├─ qp-domain/     # 题型 enum、判分、FSRS、去重、错误码（零 IO）
│  ├─ qp-app/        # 用例编排 + Ports trait
│  ├─ qp-store/      # sqlx、嵌入式迁移、旧库无损升级、变更流、回收站/版本历史、备份体检
│  ├─ qp-embed/      # [M6] fastembed + ort
│  ├─ qp-ingest/     # [M8] pdfium、DOCX(OMML)/PPTX、calamine、apkg
│  ├─ qp-typeset/    # [M7] 嵌入式 Typst 排版引擎
│  ├─ qp-win-native/ # [M7] Windows C++20 原生层
│  ├─ qp-proxy/      # [M5] LLM 安全流式代理
│  ├─ qp-mcp/        # [M8] rmcp 本地 MCP Server
│  └─ qp-tauri/      # [M3] tauri-specta 命令与事件层
├─ packages/
│  ├─ bindings/      # [M3] 生成的唯一 TS 契约
│  ├─ ai/            # [M5] Vercel AI SDK 编排、Prompt、Zod Schema、promptfoo
│  └─ ui/            # [M4] shadcn(Base UI) 组件库与设计令牌
└─ docs/adr/         # 架构决策记录
```

## 2. 里程碑路线（M1 → M8）

1. **M1**：单仓重组、pnpm + Cargo Workspace、`oxlint`/`oxfmt`、Paraglide 双语骨架、ADR、Windows + Rust CI。
2. **M2**：`qp-domain` / `qp-app` / `qp-store` 拆包、`sqlx` 连接池与事件日志新模型、v1.9.x 旧库备份无损迁移、消灭明文密钥、全命令异步化。
3. **M3**：`tauri-specta` 契约统一、SQLite 变更流、路径白名单鉴权、严格 CSP。
4. **M4**：React 19 + TS 7 + Vite 8 + Tailwind 4 + TanStack Router/DB/Form + XState + 完整中英双语。
5. **M5**：`qp-proxy` + Vercel AI SDK + 流式视觉导题 + Batch API/缓存/`promptfoo`。
6. **M6**：FTS5 `trigram` + `sqlite-vec` + `fastembed` + `fsrs-rs` 优化器 + BKT 知识点掌握度。
7. **M7**：`qp-typeset`（Typst）+ `qp-win-native`（C++20）+ Win11 贴靠/Mica/托盘提醒。
8. **M8**：TipTap 3/MathLive/CortexJS + ECharts 6 + Agent/MCP/Anki + 全链路测试（含 `cargo-fuzz`、`tauri-driver`）与签名/更新/SBOM。
