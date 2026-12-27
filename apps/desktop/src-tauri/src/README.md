**English** | [中文](./README.zh-CN.md)

# Tauri Backend Source Guide (v3)

Rust (edition 2024) + Tauri 2.x desktop adapter over the hexagonal workspace (`qp-domain`, `qp-app`, `qp-store`).

## Workspace & Directory Structure

```text
crates/
├── qp-domain/                # Zero-IO domain models, QuestionKind, AppError/ErrorCode, BLAKE3 dedup, grading, FSRS review state
├── qp-app/                   # Async Ports traits & AppServices use-case orchestration
├── qp-store/                 # sqlx 0.8 WAL SqlitePool, embedded migrations, v1.9 lossless upgrader, broadcast change_log, keyring secrets
└── qp-ingest/                # Document extraction, CSV import/export and TOML question parsing

apps/desktop/src-tauri/src/
├── lib.rs                    # Entry point: AppState bootstrap, DragDrop authorization hook, tauri-specta command/event registration
├── main.rs                   # Binary entry: calls questpilot_tauri_lib::run()
├── state.rs                  # Store and service assembly, database replacement and the shared profile lock
├── change_feed.rs            # Paged replay, lag recovery and full refresh notifications
├── dev_bridge/dispatch.rs    # Exhaustive dispatch over registered commands
├── security.rs               # Path allowlist & snapshot directory confinement (UnauthorizedPath guard)
├── ai/                       # Provider protocols, transport, response decoding, imports, chat and grading
├── http_client.rs            # Shared HTTP clients by use case
└── commands/                 # Thin async #[tauri::command] #[specta::specta] handlers
    ├── mod.rs
    ├── question_bank.rs
    ├── question.rs           # CRUD, search, dedup, trash list/restore, revision history
    ├── knowledge.rs          # Knowledge points, links and mastery
    ├── review.rs             # FSRS review and optimization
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
  pnpm run bindings:check
  pnpm run test:api-contract
  ```
- Run all workspace tests:
  ```pwsh
  cargo test --locked --workspace
  pnpm run test:bridge
  ```

See [../ARCHITECTURE.md](../ARCHITECTURE.md) and [docs/architecture/target-architecture-v3.md](../../../../docs/architecture/target-architecture-v3.md) for full architectural invariants.
