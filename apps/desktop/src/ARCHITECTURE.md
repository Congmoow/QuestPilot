# Frontend Architecture

## Overview

The desktop renderer is a **React 19 + TypeScript** single-page application bundled by Vite and hosted inside a Tauri 2 WebView. Navigation uses **TanStack Router**, server/cache state uses **TanStack Query**, and all IPC calls go through `src/api/index.ts` backed by generated `tauri-specta` bindings (`@questpilot/bindings`).

---

## Directory Layout

```text
apps/desktop/src/
├── api/                # IPC facade wrapping @questpilot/bindings
│   ├── index.ts        # Command wrappers and event subscription helpers
│   ├── queryKeys.ts    # Centralized TanStack Query cache-key factory
│   ├── runtimeAdapters.ts  # Normalize file-dialog / save-dialog result shapes
│   ├── schemas.ts      # Zod schemas for runtime validation
│   └── types.ts        # Shared frontend DTO types
│
├── app/                # App shell, router setup, providers
├── entities/           # Shared domain query hooks (banks, questions, etc.)
├── shared/             # Cross-feature shared helpers and UI utilities
│
├── features/           # Feature modules (self-contained per domain)
│   ├── ai-chat/        # AI Q&A chat interface
│   ├── ai-import/      # AI parsing + JSON / TOML / document batch import
│   ├── ai-sdk/         # Vercel AI SDK streaming adapters over Rust ai_proxy
│   ├── csv-import/     # CSV template import / export
│   ├── dashboard/      # Stats, charts, operation log, heatmap
│   ├── practice/       # Practice session machine and AI grading hook
│   ├── question-preview/ # Question list, search, dedup, edit dialogs
│   ├── questions/      # Question creation/editing helpers
│   ├── settings/       # Theme, locale, API profiles, threshold, updater UI
│   ├── updater/        # Release check and verified installer download hook
│   └── wrong-book/     # Wrong-question notebook and review sessions
│
├── components/         # Shared UI components (Dialog, Layout, TitleBar, ui/)
├── pages/              # Route-level page components
├── lib/                # Low-level utilities (desktopRuntime, fillBlank, mathGrading)
├── types/              # View model types
├── App.tsx             # Root component
└── main.tsx            # Entry point
```

---

## Data Flow

```text
Page / Feature component
        │
        │  useQuery / useMutation (TanStack Query)
        ▼
src/api/index.ts          ← single IPC facade
        │
        │  commands.* from @questpilot/bindings (tauri-specta)
        │  + optional Zod runtime validation
        ▼
Tauri IPC (window.__TAURI_INTERNALS__)
        │
        ▼
Rust Command layer (apps/desktop/src-tauri/src/commands/)
        │
        ▼
qp-app (AppServices) → qp-store (SqliteStore + KeyringSecretStore)
```

**Rules**
- Features and pages call backend commands through `src/api/index.ts`, not raw `invoke`.
- Query cache keys come from `src/api/queryKeys.ts`.
- API keys are never exposed to the renderer; `ai_proxy_stream` injects credentials exclusively in Rust.
- `packages/bindings/src/index.ts` is generated from Rust via `pnpm run bindings:export`.

---

## Key Patterns

- **IPC Types (`@questpilot/bindings`)**: Rust commands and events annotated with `specta::Type` emit TypeScript definitions into `packages/bindings/src/index.ts`.
- **TanStack Query & Router**: Remote data is cached and invalidated through `queryKeys.*`; route state uses `@tanstack/react-router`.
- **Runtime Adapters (`runtimeAdapters.ts`)**: Normalizes OS dialog responses into stable frontend shapes.
- **Practice Settlement**: Practice and wrong-book completion submit through the atomic `practice.finishSession` command (`practice_finish_session`), recording `practice_sessions`, `attempts`, `review_states`, and BKT mastery in one SQLite transaction.

---

## Styling Conventions

- **Tailwind CSS v4** utility classes; conditional class merging via `clsx` + `tailwind-merge`.
- Dark mode via Tailwind `dark:` variants and persisted theme setting via `api.settings.getTheme` / `setTheme`.

---

## Testing

| Layer | Tool | Location |
|---|---|---|
| Frontend unit / API contract | Vitest | `apps/desktop/tests/unit/{api,components,entities,features,lib}/` |
| Rust unit / integration | Cargo test | `crates/*/src`, `crates/qp-store/tests/`, `apps/desktop/src-tauri/tests/` |
| End-to-end (mocked IPC) | Playwright | `tests/e2e/` |
