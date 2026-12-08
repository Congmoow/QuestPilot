# ADR-0004: 明确不引入本地 Python Sidecar、Go 与 C# NativeAOT

- **状态**：已接受（2026-12-08）
- **背景**：评审多语言局部替代方案时，重点评估了 Python（Docling/MinerU/PyTorch）、Go（Wails v3 / `rclone`）与 C#（.NET NativeAOT）。

## 决策与否决理由

1. **否决本地 Python Sidecar**：Docling/MinerU 引入 1.5–8 GB 深度学习依赖，轻薄本无独显体验极差且存在下载/杀软/AGPL 协议隐患；放弃它们后，FSRS 优化由纯 Rust `fsrs-rs` 承接，数学等价判分由前端 CortexJS Compute Engine 承接，复杂扫描 PDF 走云端视觉大模型 + Batch API，Word/PPT 走 Rust 原生 ZIP+XML 解析，本地 Python 已无不可替代价值。
2. **否决 Go / Wails v3**：本项目不做多网盘加密同步（`rclone`），Go 在本地桌面端无不可替代生态优势；作为 Rust 辅插件会付出双运行时与跨进程税，取代 Rust 则增加 CGO 痛点并放弃 Tauri 2 安全沙箱与插件生态。
3. **否决 C# NativeAOT**：每个 AOT DLL 需自带 3–8 MB 运行时，且禁用传统 COM 互操作导致 `UIAutomation` 适配困难，只能退回裸指针 C-ABI；同定位下现代 C++20（`C++/WinRT` + `WIL` + `cxx`）体积更小、与 Cargo 构建链无缝融合。
