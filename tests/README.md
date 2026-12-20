# Test Directory Guide

This repository splits tests by runtime layer:

- `tests/e2e/`: Playwright end-to-end tests running against `vite preview` with mocked `window.__TAURI_INTERNALS__` IPC handlers (`tests/e2e/helpers/tauri-mock.ts`).
- `apps/desktop/tests/unit/`: Vitest unit tests (`api/`, `components/`, `entities/`, `features/`, `lib/`).
- `apps/desktop/src-tauri/tests/` and `crates/*/tests/`: Rust unit and integration tests (`cargo test --workspace`).

## Commands

- `pnpm test` / `pnpm run test:unit`: run Vitest unit tests under `apps/desktop/tests/unit`.
- `pnpm run test:api-contract`: run desktop API normalization contract tests (`apps/desktop/tests/unit/api/runtime-adapters.test.ts`).
- `pnpm run test:e2e`: run Playwright mocked end-to-end tests under `tests/e2e`.
- `pnpm run test:smoke:tauri`: run the mocked browser release smoke spec (`tests/e2e/tauri-release-smoke.spec.ts`). Note: this verifies the frontend harness with mocked IPC, not a live WebView2/Tauri binary.
- `pnpm run test:rust`: run `cargo test --workspace`.

## Maintenance Boundary

Electron is no longer a maintained runtime, so Electron legacy tests do not belong in the official test suite. New tests should prioritize the Tauri mainline, the React renderer, and stable `tauri-specta` IPC contracts.
