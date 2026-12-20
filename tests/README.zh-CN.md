# 测试目录说明

本仓库按运行时分层组织测试：

- `tests/e2e/`：Playwright 端到端测试（基于 `vite preview` 与 `tests/e2e/helpers/tauri-mock.ts` 模拟的 `window.__TAURI_INTERNALS__` IPC）。
- `apps/desktop/tests/unit/`：Vitest 单元测试（`api/`、`components/`、`entities/`、`features/`、`lib/`）。
- `apps/desktop/src-tauri/tests/` 与 `crates/*/tests/`：Rust 单元测试与集成测试（`cargo test --workspace`）。

## 命令

- `pnpm test` / `pnpm run test:unit`：运行 `apps/desktop/tests/unit` 下的 Vitest 单元测试。
- `pnpm run test:api-contract`：仅运行桌面 API 归一化契约测试（`apps/desktop/tests/unit/api/runtime-adapters.test.ts`）。
- `pnpm run test:e2e`：运行 `tests/e2e` 下的 Playwright mock 端到端测试。
- `pnpm run test:smoke:tauri`：运行发布冒烟规格（`tests/e2e/tauri-release-smoke.spec.ts`）。注：当前为前端 mock harness 冒烟，不启动真实 WebView2/Tauri 二进制。
- `pnpm run test:rust`：运行 `cargo test --workspace`。

## 维护边界

Electron 已不再作为维护运行时，Electron legacy 测试不进入正式测试体系。新增测试应优先覆盖 Tauri 主线、React 渲染层和稳定的 `tauri-specta` IPC 契约。
