<div align="center">

<h1>QuestPilot</h1>

<p>
  <strong>A Local-First, AI-Powered Desktop Workbench for Question Banks, Focused Practice &amp; Learning Analytics</strong>
</p>

<p>
  English &nbsp;|&nbsp; <a href="README.zh-CN.md">简体中文</a>
</p>

<p>
  <a href="https://github.com/Congmoow/QuestPilot/actions/workflows/ci.yml">
    <img src="https://github.com/Congmoow/QuestPilot/actions/workflows/ci.yml/badge.svg" alt="CI Status" />
  </a>
  <img src="https://img.shields.io/badge/Tauri-2.x-171717?style=flat&logo=tauri&logoColor=white" alt="Tauri 2" />
  <img src="https://img.shields.io/badge/React-19-171717?style=flat&logo=react&logoColor=white" alt="React 19" />
  <img src="https://img.shields.io/badge/Rust-2024-171717?style=flat&logo=rust&logoColor=white" alt="Rust 2024" />
  <img src="https://img.shields.io/badge/SQLite-WAL%20%2B%20sqlx-171717?style=flat&logo=sqlite&logoColor=white" alt="SQLite" />
  <img src="https://img.shields.io/badge/TypeScript-5.9-171717?style=flat&logo=typescript&logoColor=white" alt="TypeScript" />
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-MIT-2D7356?style=flat" alt="MIT License" />
  </a>
</p>

<p>
  <a href="#visual-showcase">Visual Showcase</a> &nbsp;·&nbsp;
  <a href="#core-features">Core Features</a> &nbsp;·&nbsp;
  <a href="#design--ux-craftsmanship">Design System</a> &nbsp;·&nbsp;
  <a href="#architecture">Architecture</a> &nbsp;·&nbsp;
  <a href="#quick-start">Quick Start</a> &nbsp;·&nbsp;
  <a href="#testing--quality-gates">Testing &amp; CI</a>
</p>

<br />

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/dashboard-dark.png" />
  <source media="(prefers-color-scheme: light)" srcset="docs/images/dashboard-light.png" />
  <img src="docs/images/dashboard-light.png" alt="QuestPilot Dashboard Preview" width="920" />
</picture>

<p><em>Local-first desktop experience built with Tauri 2 + React 19 + Rust 2024 + SQLite (sqlx WAL) — zero accounts, zero cloud lock-in, live zh-CN/EN switching, full keyboard flow.</em></p>

</div>

---

## Why QuestPilot?

Most study and question-bank tools either trap your notes behind subscriptions or clutter the screen with noisy gamification. **QuestPilot** is designed as a calm, publication-grade desktop studio for serious learners and exam prep:

- **100% Local-First & Private** — All banks, practice histories, wrong-question records, and AI conversations live in a local SQLite database; API keys are stored in the OS keychain.
- **Calm Editorial Monochrome Interface** — Inspired by modern minimalist desktop tools: pure achromatic neutrals (`R = G = B`), floating workspace canvas, and restrained data-driven accents reserved strictly for charts and semantic status.
- **Full-Loop Study Workflow** — Multi-format ingestion (`AI / JSON / TOML / CSV / Manual`) → deduplication & search → keyboard-driven practice → automatic wrong-question review → LaTeX-capable AI tutoring.
- **Production-Grade Rust & TypeScript Engineering** — Hexagonal Rust workspace (`qp-domain` / `qp-app` / `qp-store`), `sqlx 0.8` async WAL pool with lossless v1.9→v2 upgrades, `tauri-specta` end-to-end typed bindings, path allowlist security, and automated Windows/Linux CI quality gates.

---

## Visual Showcase

### 1. Adaptive Light & Dark Dashboard
Single-row KPI strip, red-to-green reactive accuracy trend curve with matching area gradient, restrained type-distribution donut, quick bank overview, and activity timeline.

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/dashboard-light.png" alt="Dashboard Light Mode" />
      <br /><sub><strong>Light Mode</strong> — Low-contrast outer shell (<code>#FAFAFA</code>) &amp; floating sheet (<code>#FFFFFF</code>)</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/dashboard-dark.png" alt="Dashboard Dark Mode" />
      <br /><sub><strong>Dark Mode</strong> — Pure neutral obsidian (<code>#0D0D0D</code> / <code>#161616</code>) with balanced contrast</sub>
    </td>
  </tr>
</table>

### 2. Question Bank Management & Focused Practice
Manage 5 question types with keyword search, type filters, duplicate cleanup, and CSV export — then jump straight into distraction-free quiz sessions with `A–D` / `1–4` and `Enter` keyboard shortcuts.

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/question-bank.png" alt="Question Bank Detail" />
      <br /><sub><strong>Question Bank</strong> — Dusty-sage answer highlights, explanations, search &amp; dedup</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/practice-quiz.png" alt="Focused Practice Quiz" />
      <br /><sub><strong>Focused Practice</strong> — Progress tracking, keyboard navigation &amp; instant grading</sub>
    </td>
  </tr>
</table>

### 3. Multi-Format Question Import & AI Tutor with KaTeX Math
Import questions from natural-language text (AI parsing), JSON, TOML, or CSV via drag-and-drop or the unified file picker, and discuss complex derivations in an editorial Markdown + LaTeX AI chat.

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/question-import.png" alt="Multi-Format Question Import" />
      <br /><sub><strong>Unified Import</strong> — AI / JSON / TOML tabs, file picker, live preview &amp; inline editing</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/ai-chat-dark.png" alt="AI Q&A with LaTeX Math" />
      <br /><sub><strong>AI Q&amp;A</strong> — Clean editorial prose, KaTeX formulas, custom prompts &amp; session history</sub>
    </td>
  </tr>
</table>

### 4. Floating Split-Pane Appearance & System Settings
Configure theme, global font scale, typography family (`Sans / Serif / Mono`), reduced motion, mainstream AI providers, wrong-book mastery threshold, and legacy Electron database migration without leaving your active workspace.

<p align="center">
  <img src="docs/images/settings-appearance.png" alt="Floating Settings Modal" width="840" />
</p>

---

## Core Features

| Module | Capabilities |
| :--- | :--- |
| **Question Banks** | Create / edit / delete banks; paginated browsing, keyword search, type filtering, exact & AI duplicate detection, UTF-8 BOM CSV export |
| **5 Question Types** | Single-choice, multiple-choice, true/false, fill-in-the-blank (`___` / `＿＿` / `（ ）` auto-detection), and short answer with self-grading |
| **Unified Ingestion** | Manual form with draft persistence; CSV template import; AI natural-language parsing; JSON & TOML batch import (Chinese & English keys, drag-and-drop + file picker) |
| **Focused Practice** | Random question draws, keyboard shortcuts (`A–D` / `1–4`, `Enter`), early submission, instant explanations, accuracy trend analytics |
| **Wrong-Book Mastery** | Automatically captures wrong answers; configurable consecutive correct-answer threshold for auto-removal; targeted wrong-question review |
| **AI Q&A Studio** | Multi-turn local-persisted chat, Markdown + GFM + KaTeX LaTeX rendering, customizable system prompt presets, mainstream provider adapters |
| **Command Palette & Appearance** | `Ctrl/Cmd + K` quick navigation; floating Settings dialog with live theme (`Light / Dark / System`), 4-step font scaling, font families, and reduced-motion mode |
| **Legacy DB Migration** | Auto-detects legacy Electron SQLite databases on launch with safe backup-and-replace conflict resolution |

---

## Design & UX Craftsmanship

- **Pure Achromatic Neutrals (`R = G = B`)**: Every shell surface, sidebar rail, border, and floating sheet eliminates blue/zinc cast for crisp paper-like clarity in light mode and calm obsidian contrast in dark mode.
- **Restrained Semantic & Data Palette**: UI chrome stays monochrome; unified muted crimson (`#C54E4E` / `#D66B6B`), forest sage (`#3A8E6B` / `#58A885`), warm ochre, and steel slate are reserved exclusively for charts and status feedback.
- **Accessible Primitives**: Built with Radix UI (`Dialog`, `AlertDialog`, `DropdownMenu`, `Tooltip`, `ScrollArea`), `cmdk` command palette, Phosphor Duotone monochrome icons, and native-feeling center-origin modal transitions.

---

## Architecture

QuestPilot pairs a reactive TypeScript renderer with a strictly layered Rust desktop core:

```mermaid
flowchart LR
    subgraph Renderer["Frontend Renderer (React 19 + React Compiler + Vite 8 + Tailwind v4)"]
        UI["Pages & Feature Modules\n(TanStack Router · Virtual · Form · XState v5 · Paraglide i18n)"]
        TQ["TanStack Query 5 + Live Change Sync\n(50ms Coalesced Invalidation via DbChangedEvent)"]
        API["Typed Contract Layer\n(@questpilot/bindings via tauri-specta + Zod 4)"]
        UI --> TQ --> API
    end

    subgraph Core["Desktop Core (Tauri 2 + Rust 2024 Hexagonal Workspace)"]
        CMD["Tauri Adapter Shell\napps/desktop/src-tauri/\n(Async Commands · AuthorizedPathRegistry · Strict CSP)"]
        APP["Use-Case Layer\ncrates/qp-app/\n(Async Ports · AppServices · Secret Scrubbing)"]
        DOM["Domain Core (Zero IO)\ncrates/qp-domain/\n(QuestionKind · AppError · BLAKE3 Dedup · Grading)"]
        STORE["SQLite Store\ncrates/qp-store/\n(sqlx 0.8 WAL Pool · Migrations · Broadcast Change Feed)"]
        CMD --> APP --> DOM
        APP --> STORE
    end

    subgraph External["Local Storage & External Services"]
        DB[("Local SQLite\n(WAL + VACUUM INTO snapshots)")]
        KEY["OS Keychain\n(Windows Credential Manager)"]
        AI["AI Providers\n(OpenAI · Claude · Gemini · DeepSeek · Qwen · GLM · Kimi · Custom)"]
    end

    API -- "tauri-specta IPC & Events" --> CMD
    STORE --> DB
    APP --> KEY
    CMD -- "reqwest (rustls)" --> AI
```

### Engineering Highlights

1. **Hexagonal Rust Workspace (`qp-domain` / `qp-app` / `qp-store` / `questpilot-tauri`)**
   - Domain logic (discriminated-union `QuestionKind`, structured `AppError`/`ErrorCode`, BLAKE3 dedup, pure grading with `proptest`) has zero IO dependencies; `qp-store` opens a single persistent `sqlx 0.8` WAL `SqlitePool` once at startup. See [apps/desktop/src-tauri/ARCHITECTURE.md](apps/desktop/src-tauri/ARCHITECTURE.md).
2. **Realtime SQLite Change Feed & Lossless v1.9→v2 Upgrades**
   - Every write transaction records `change_log` via `INSERT ... RETURNING` and broadcasts `DbChangedBatch` over Tokio channels so views stay automatically synchronized; legacy databases trigger an automatic `VACUUM INTO` backup before single-transaction migration.
3. **End-to-End `tauri-specta` Contract & Zero-Drift CI**
   - All 65 Tauri commands and realtime events export deterministically into `@questpilot/bindings` (`packages/bindings/src/index.ts`), verified in CI via `git diff --exit-code`.
4. **Defense-in-Depth Desktop Security**
   - API keys are written exclusively to the OS credential manager with readback verification and immediate SQLite plaintext scrubbing; `AuthorizedPathRegistry` blocks arbitrary path reads/writes and directory traversal; `tauri.conf.json` enforces a strict CSP and official `@tauri-apps/api/window` capabilities.
5. **Modern React 19 + TanStack + XState v5 + Paraglide JS 2 Frontend**
   - React Compiler automatic memoization, Vite 8 Rolldown (~8s production builds, `< 250 KB gzip` initial JS budget), Tailwind CSS v4 `@theme` tokens, TanStack Router/Query/Form/Virtual, XState v5 keyboard-first quiz state machine, and zero-reload `zh-CN` / `en` switching.

---

## Tech Stack

| Layer | Technologies |
| :--- | :--- |
| **Desktop Shell** | Tauri 2, `@tauri-apps/api/window` capabilities, `tauri-plugin-dialog`, `tauri-specta`, strict CSP |
| **Frontend** | React 19 + React Compiler, TypeScript 5.9, Vite 8 (Rolldown), Tailwind CSS v4 |
| **Routing, State & Forms** | TanStack Router, TanStack Query 5, TanStack Form, TanStack Virtual, XState v5, Zod 4 |
| **i18n, UI & Content** | Paraglide JS 2 (`zh-CN` / `en`), Radix UI, Framer Motion 12, Sonner, `cmdk`, Recharts, KaTeX |
| **Backend & Storage** | Rust (edition 2024 Workspace), `sqlx 0.8` SQLite (WAL), `blake3`, `reqwest` (`rustls`), `keyring` 3, `tracing` |
| **Quality & Testing** | `oxlint` (0 warnings), `oxfmt`, Vitest 4, `proptest`, Playwright E2E, `cargo clippy -D warnings`, GitHub Actions CI |

---

## Quick Start

### Prerequisites

- **Node.js** `>= 22` and **pnpm** `>= 10` (via Corepack)
- **Rust** stable toolchain (via [rustup](https://rustup.rs/)) + MSVC C++ Build Tools on Windows
- **Windows WebView2 Runtime** (pre-installed on Windows 10 21H2+ / Windows 11)

### Installation & Development

```bash
# 1. Clone and install workspace dependencies
git clone https://github.com/Congmoow/QuestPilot.git
cd QuestPilot
pnpm install

# 2. Run the full Tauri desktop app (Vite 8 HMR + Rust backend)
pnpm run tauri:dev

# Or run the web renderer alone (for UI iteration)
pnpm run dev
```

### Production Build & Pre-Built Installer

```bash
# Build frontend bundle + bundle size budget check
pnpm run build && pnpm run size-check

# Build Tauri desktop binary + Windows NSIS installer
pnpm run tauri:build
# Output: target/release/bundle/nsis/QuestPilot_<version>_x64-setup.exe
```

Pre-built Windows installers are also published on [GitHub Releases](https://github.com/Congmoow/QuestPilot/releases).

---

## Configuration & Local Data

- **AI API Settings** (`System Settings → AI API`): Supports **OpenAI**, **Claude (Anthropic)**, **Google Gemini**, **DeepSeek**, **Qwen**, **Zhipu GLM**, **Kimi (Moonshot)**, and **Custom (OpenAI-compatible)** endpoints.
- **Appearance & Language** (`System Settings → Appearance`): Live `简体中文` / `English` switching, Light/Dark/System themes, font scale & family presets, and reduced motion.
- **Data Safety & Trash**: Soft-deleted questions can be restored anytime from the Question Bank Recycle Bin; WAL-safe snapshots (`VACUUM INTO`) and legacy migrations are managed in `System Settings → Migration`.
- **Local Storage Path**: `%APPDATA%\com.questpilot.desktop\questpilot.db` — stays strictly on your machine.

---

## Testing & Quality Gates

Every push and pull request runs automated frontend, Windows Rust (`fmt`, `clippy -D warnings`, `cargo test`, bindings drift), and Playwright E2E checks via [`.github/workflows/ci.yml`](.github/workflows/ci.yml):

```bash
pnpm run i18n:check && pnpm run i18n:build  # Paraglide bilingual key parity & compile
pnpm run lint && pnpm run format:check      # oxlint (0 warnings) & oxfmt
pnpm run typecheck                          # Strict TypeScript check
pnpm run test:unit                          # Vitest unit & contract tests
pnpm run build && pnpm run size-check       # Vite 8 build & < 250 KB gzip initial JS budget
pnpm run test:e2e                           # Playwright end-to-end tests
pnpm run test:rust                          # Rust workspace unit, property & integration tests
```

---

## Project Structure

```text
QuestPilot/
├── apps/desktop/
│   ├── messages/                # Paraglide JS 2 bilingual catalogs (zh-CN.json, en.json)
│   ├── src/                     # React 19 frontend (app, entities, features, shared, components, pages)
│   ├── src-tauri/               # Thin async Tauri 2 shell, security allowlist, AI/CSV/TOML adapters
│   └── tests/unit/              # Vitest unit & contract tests
├── crates/
│   ├── qp-domain/               # Zero-IO domain models, errors, BLAKE3 dedup, grading, FSRS review state
│   ├── qp-app/                  # Async Ports traits & AppServices orchestration
│   └── qp-store/                # sqlx 0.8 WAL pool, migrations, v1.9 upgrader, change feed, keyring secrets
├── packages/bindings/           # Generated tauri-specta TypeScript IPC & Event contract (@questpilot/bindings)
├── docs/
│   ├── adr/                     # Architecture Decision Records (0001–0004)
│   ├── architecture/            # Target architecture design (target-architecture-v3.md)
│   └── images/                  # High-DPI README showcase screenshots
├── scripts/                     # i18n parity gate, bundle size budget gate, asset optimization
├── tests/e2e/                   # Playwright browser & Tauri smoke E2E suite
└── .github/workflows/           # Windows + Ubuntu CI & NSIS Release pipelines
```

---

## Roadmap

- Spaced-repetition scheduling (SM-2 / FSRS) integrated with wrong-book review queues
- Encrypted local backup export & one-click restore snapshots
- Richer cross-bank mastery heatmaps and tagging taxonomy
- Native macOS & Linux release packaging alongside Windows NSIS

---

## License

Released under the **[MIT License](LICENSE)** — Copyright &copy; 2026 WangZhongWu.
