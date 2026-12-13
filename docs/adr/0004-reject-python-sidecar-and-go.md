# ADR-0004: 暂不引入本地 Python Sidecar、Go 与 C# NativeAOT

- **状态**：已接受（2026-12-08；2026-12-13 复核并修正 C# NativeAOT COM 互操作技术表述）
- **背景**：评审多语言局部替代方案时，重点评估了 Python（Docling/MinerU/PyTorch）、Go（Wails v3 / `rclone`）与 C#（.NET NativeAOT）。

## 决策与理由

1. **暂不引入本地 Python Sidecar**：Docling/MinerU 等深度学习栈会引入第二套打包、更新、进程管理与数 GB 依赖，且对无独显轻薄本体验不友好。当前 Word（`.docx`/`.doc`）、PDF（`pdf_oxide` 文本 + 扫描件抽图）、Excel（`calamine`）、FSRS 优化与数学判分均已在 Rust + TypeScript 内闭环，复杂扫描件走云端视觉大模型 OCR。仅当未来用离线基准实测证明 Rust 解析链存在不可接受缺口且离线 OCR 成为刚需时，才单独评估可选隔离组件。
2. **暂不引入 Go / Wails v3**：本项目现阶段是本地桌面应用，不做独立服务端同步或云后端，缺少 Go 的清晰职责边界；作为辅组件会引入双运行时和跨进程成本，取代 Rust 则会放弃 Tauri 2 安全沙箱与既有 Rust 生态。
3. **暂不引入 C# NativeAOT（修正原 COM 表述）**：原表述将 .NET NativeAOT 笼统归结为“无法做 COM 互操作”不够准确——现代 .NET 已提供 AOT 友好的源生成 COM 互操作方案（`ComWrappers` / `[GeneratedComInterface]`），但仍存在接口封送限制以及额外 NativeAOT 运行时体积与混合构建链成本。当前尚未确立 `UIAutomation` 跨进程取词为必做需求，且已有 Windows 原生需求通过 Rust `windows` crate 即可覆盖；未来若该需求立项，将以小型原型客观对比 Rust `windows`、C++20 与 C# NativeAOT 的复杂度、体积与构建成本后再决策。
