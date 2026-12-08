# QuestPilot v3 Backend Architecture

## 1. Hexagonal Layer Structure

```
Frontend (React 19 + TypeScript + TanStack Query/Router + @questpilot/bindings)
        │  Tauri IPC (tauri-specta typed commands + Channel/Event stream)
        ▼
┌──────────────────────────────────────────────────────────┐
│  Tauri Adapter Shell  apps/desktop/src-tauri/            │
│  Thin async #[tauri::command] #[specta::specta] handlers │
│  AppState (Arc<SqliteStore>, AuthorizedPathRegistry)     │
└──────────────────────────┬───────────────────────────────┘
                           ▼
┌──────────────────────────────────────────────────────────┐
│  Application Use-Cases  crates/qp-app/                   │
│  Async Ports traits + AppServices orchestration          │
│  Zero SQL, zero Tauri dependency                         │
└──────────────────────────┬───────────────────────────────┘
          ┌────────────────┴────────────────┐
          ▼                                 ▼
┌──────────────────────────┐    ┌──────────────────────────┐
│  Domain Core (zero IO)   │    │  SQLite + Secrets Store  │
│  crates/qp-domain/       │    │  crates/qp-store/        │
│  QuestionKind enum,      │    │  sqlx 0.8 WAL SqlitePool │
│  AppError/ErrorCode,     │    │  Embedded migrations,    │
│  BLAKE3 dedup, grading,  │    │  v1.9->v2 lossless upgr.,│
│  FSRS ReviewState        │    │  broadcast change_log,   │
│                          │    │  OS keyring secret scrub │
└──────────────────────────┘    └──────────────────────────┘
```

## 2. Core Invariants

1. **Single Persistent Pool (`AppState`)**:
   - `SqlitePool` (`sqlx 0.8`, WAL mode, `foreign_keys = ON`, `busy_timeout = 5000ms`) is opened **once** in `tauri::Builder::setup`, integrity-checked via `PRAGMA quick_check`, upgraded from v1.9.x with mandatory `VACUUM INTO` backup if needed, and injected via `app.manage(AppState)`.
   - All commands are `pub async fn`; CPU/file-dialog work uses `spawn_blocking`.
2. **Typed Contracts (`tauri-specta` + `@questpilot/bindings`)**:
   - Every command and event derives `specta::Type` and exports deterministically to `packages/bindings/src/index.ts`.
   - CI enforces `git diff --exit-code packages/bindings/src/index.ts` so Rust and TypeScript can never drift.
3. **Zero Plaintext API Key Storage**:
   - `AppServices::set_api_config` writes secrets to Windows Credential Manager (`keyring` with readback verification) and immediately scrubs any legacy `ai_api_key` row from SQLite `settings`. If OS credential storage fails, plaintext is never persisted to SQLite.
4. **Path Authorization & Strict CSP**:
   - `AuthorizedPathRegistry` only admits canonicalized paths returned by native OS dialogs or Tauri `WindowEvent::DragDrop(Enter | Drop)`. Arbitrary paths and directory traversal (`..`) return `ErrorCode::UnauthorizedPath`.
   - Snapshot exports (`db_create_snapshot`) are restricted to `<appData>/backups` or explicitly authorized save targets.
   - `tauri.conf.json` enforces a strict Content Security Policy; window controls use official `@tauri-apps/api/window` capabilities (`capabilities/main.json`).
5. **Realtime Change Feed & Soft Delete / Revisions**:
   - Every mutating transaction writes `change_log` via `INSERT ... RETURNING` and broadcasts committed `DbChangedBatch` payloads over `tokio::sync::broadcast`, consumed by the frontend via `db_subscribe_changes` Channel and `DbChangedEvent`.
   - Deleting questions performs soft delete (`deleted_at`), preserving `question_revisions` for full recovery from Trash.
