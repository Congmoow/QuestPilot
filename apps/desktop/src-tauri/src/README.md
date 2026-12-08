**English** | [中文](./README.zh-CN.md)

# Tauri Backend Source Guide (v3)

Rust (edition 2024) + Tauri 2.x desktop adapter over the hexagonal workspace (`qp-domain`, `qp-app`, `qp-store`).

## Workspace & Directory Structure

```text
crates/
├── qp-domain/                # Zero-IO domain models, QuestionKind, AppError/ErrorCode, BLAKE3 dedup, grading, FSRS review state
├── qp-app/                   # Async Ports traits & AppServices use-case orchestration
└── qp-store/                 # sqlx 0.8 WAL SqlitePool, embedded migrations, v1.9 lossless upgrader, broadcast change_log, keyring secrets

apps/desktop/src-tauri/src/
├── lib.rs                    # Entry point: AppState bootstrap, DragDrop authorization hook, tauri-specta command/event registration
├── main.rs                   # Binary entry: calls questpilot_tauri_lib::run()
├── state.rs                  # AppState holding Arc<SqliteStore>, AppServices, broadcast sender, AuthorizedPathRegistry
├── security.rs               # Path allowlist & snapshot directory confinement (UnauthorizedPath guard)
├── ai.rs                     # Multi-provider AI HTTP client (reqwest + rustls)
├── csv_tools.rs              # CSV template / parse / export utilities
├── toml_tools.rs             # TOML batch import parser
└── commands/                 # Thin async #[tauri::command] #[specta::specta] handlers
    ├── mod.rs
    ├── question_bank.rs
    ├── question.rs           # CRUD, search, dedup, trash list/restore, revision history
    ├── practice.rs
    ├── wrong_book.rs
    ├── stats.rs              # Dashboard stats, db_health_status, db_list_changes_since, db_subscribe_changes, db_create_snapshot
    ├── settings.rs           # Theme, locale, threshold, masked API config, legacy Electron DB migration
    ├── prompt_chat.rs
    ├── draft.rs
    ├── ai_cmd.rs
    ├── csv.rs
    ├── toml.rs
    └── icon.rs
```

## Bindings & Verification

- Generated TypeScript bindings live in `packages/bindings/src/index.ts`.
- Regenerate & check drift:
  ```pwsh
  pnpm run bindings:export
  git diff --exit-code packages/bindings/src/index.ts
  ```
- Run all workspace tests:
  ```pwsh
  cargo test --workspace
  ```

See [../ARCHITECTURE.md](../ARCHITECTURE.md) and [docs/architecture/target-architecture-v3.md](../../../../docs/architecture/target-architecture-v3.md) for full architectural invariants.
