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
  <img src="https://img.shields.io/badge/React-18-171717?style=flat&logo=react&logoColor=white" alt="React 18" />
  <img src="https://img.shields.io/badge/Rust-2021-171717?style=flat&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/SQLite-Local--First-171717?style=flat&logo=sqlite&logoColor=white" alt="SQLite" />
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

<p><em>Local-first desktop experience built with Tauri 2 + React 18 + Rust + SQLite — zero accounts, zero cloud lock-in, full keyboard flow.</em></p>

</div>

---

## Why QuestPilot?

Most study and question-bank tools either trap your notes behind subscriptions or clutter the screen with noisy gamification. **QuestPilot** is designed as a calm, publication-grade desktop studio for serious learners and exam prep:

- **100% Local-First & Private** — All banks, practice histories, wrong-question records, and AI conversations live in a local SQLite database; API keys are stored in the OS keychain.
- **Calm Editorial Monochrome Interface** — Inspired by modern minimalist desktop tools: pure achromatic neutrals (`R = G = B`), floating workspace canvas, and restrained data-driven accents reserved strictly for charts and semantic status.
- **Full-Loop Study Workflow** — Multi-format ingestion (`AI / JSON / TOML / CSV / Manual`) → deduplication & search → keyboard-driven practice → automatic wrong-question review → LaTeX-capable AI tutoring.
- **Production-Grade Rust & TypeScript Engineering** — Strict 3-layer Rust backend (`Command → Service → Repository`), atomic SQLite transactions, Zod boundary contracts, and automated CI quality gates.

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
    subgraph Renderer["Frontend Renderer (React 18 + TypeScript + Vite 5)"]
        UI["Pages & Feature Modules\n(Radix UI · Tailwind · Recharts · KaTeX)"]
        TQ["TanStack Query 5\n(Cache · Invalidation · Deduplication)"]
        API["Typed API Layer\n(src/api/index.ts + Zod 4 Validation)"]
        UI --> TQ --> API
    end

    subgraph Core["Desktop Core (Tauri 2 + Rust 2021)"]
        CMD["Commands Layer\nsrc-tauri/src/commands/\n(Parse · Dispatch · No SQL)"]
        SVC["Services Layer\nsrc-tauri/src/services/\n(Domain Rules · Coordination)"]
        REPO["Repositories Layer\nsrc-tauri/src/database/repositories/\n(SQL via with_connection / with_transaction)"]
        STORE["DatabaseStore\n(RefCell<Connection> · Schema Migrations)"]
        CMD --> SVC --> REPO --> STORE
    end

    subgraph External["Local Storage & External Services"]
        DB[("Local SQLite\n(bundled rusqlite)")]
        KEY["OS Keychain\n(keyring / Credential Manager)"]
        AI["AI Providers\n(OpenAI · Claude · Gemini · DeepSeek · Qwen · GLM · Kimi · Custom)"]
    end

    API -- "Tauri IPC (invoke)" --> CMD
    STORE --> DB
    SVC --> KEY
    CMD -- "reqwest (rustls)" --> AI
```

### Engineering Highlights

1. **Strict 3-Layer Rust Backend (`Command → Service → Repository`)**
   - Commands are thin IPC adapters with zero SQL; Services own business rules (threshold math, cascade guards, pagination); Repositories execute SQL exclusively through `DatabaseStore::with_connection` and `with_transaction`. See [src-tauri/ARCHITECTURE.md](src-tauri/ARCHITECTURE.md) for full invariants.
2. **Atomic Transaction Guarantees**
   - Batch question imports and wrong-book updates (orphan cleanup, wrong-count upsert, correct-count increment, mastery auto-removal) run inside a single `rusqlite::Transaction` — any error rolls back cleanly.
3. **`!Send` Two-Phase Async Pattern**
   - Because `DatabaseStore` wraps `RefCell<Connection>` (`!Send`), async AI commands strictly finish all DB reads and drop the store **before** any `.await` point, satisfying Rust's `Send` bound with zero `unsafe`.
4. **OS Keychain Credential Storage**
   - AI API keys are stored in the native OS credential manager (`keyring` crate) whenever available, never echoed back in plaintext to the UI, with transparent SQLite compatibility migration for legacy databases.
5. **Versioned, Idempotent SQLite Migrations**
   - Tracked via `schema_migrations` so upgrades apply pending DDL safely and idempotently on launch.
6. **Type-Safe IPC Boundary**
   - Frontend calls converge through `src/api/index.ts`, backed by TanStack Query caching and Zod 4 runtime schema validation to catch Rust/TypeScript drift early.

---

## Tech Stack

| Layer | Technologies |
| :--- | :--- |
| **Desktop Shell** | Tauri 2, `tauri-plugin-dialog`, custom frameless window controls |
| **Frontend** | React 18, TypeScript 5.9, React Router 6, Vite 5 |
| **State & Validation** | TanStack Query 5, Zod 4 |
| **UI & Styling** | Tailwind CSS 3, Radix UI Primitives, Framer Motion 11, Sonner, `cmdk`, Phosphor Duotone + Lucide Icons |
| **Charts & Content** | Recharts 2, `react-markdown` 10, `remark-gfm`, `remark-math`, `rehype-katex` (KaTeX) |
| **Data Parsers** | `smol-toml`, PapaParse, Rust `csv` & `toml` crates |
| **Backend & Storage** | Rust (edition 2021), SQLite (`rusqlite` 0.32 bundled), `reqwest` 0.13 (`rustls`), `keyring` 3, `thiserror`, `tracing` |
| **Quality & Testing** | ESLint 9 (`--max-warnings 0`), Prettier 3, Vitest 4, Playwright E2E, Rust `cargo test`, GitHub Actions CI |

---

## Quick Start

### Prerequisites

- **Node.js** `>= 20` and **npm** `>= 10`
- **Rust** stable toolchain (via [rustup](https://rustup.rs/))
- **Windows WebView2 Runtime** (pre-installed on Windows 10 21H2+ / Windows 11)

### Installation & Development

```bash
# 1. Clone and install dependencies
git clone https://github.com/Congmoow/QuestPilot.git
cd QuestPilot
npm install

# 2. Run the full Tauri desktop app (Vite HMR + Rust backend)
npm run tauri:dev

# Or run the web renderer alone (for UI iteration)
npm run dev
```

### Production Build & Pre-Built Installer

```bash
# Build frontend bundle
npm run build

# Build Tauri desktop binary + Windows NSIS installer
npm run tauri:build
# Output: src-tauri/target/release/bundle/nsis/QuestPilot_<version>_x64-setup.exe
```

Pre-built Windows installers are also published on [GitHub Releases](https://github.com/Congmoow/QuestPilot/releases).

---

## Configuration & Local Data

- **AI API Settings** (`System Settings → AI API`): Supports **OpenAI**, **Claude (Anthropic)**, **Google Gemini**, **DeepSeek**, **Qwen**, **Zhipu GLM**, **Kimi (Moonshot)**, and **Custom (OpenAI-compatible)** endpoints. Claude and Gemini use native request protocols; other providers use `/v1/chat/completions`.
- **Wrong-Book Threshold** (`System Settings → Wrong Book`): Configure consecutive correct answers required to graduate a question out of the wrong book (default: `3`).
- **Local Storage Path**: `%APPDATA%\com.questpilot.desktop\questpilot.db` — stays strictly on your machine.

---

## Testing & Quality Gates

Every push and pull request runs automated lint, format, type-check, unit test, production build, and Playwright E2E checks via [`.github/workflows/ci.yml`](.github/workflows/ci.yml):

```bash
npm run lint           # ESLint (--max-warnings 0)
npm run format:check   # Prettier style check
npx tsc --noEmit       # Strict TypeScript check
npm test               # Vitest unit & API contract tests (10 files, 51 tests)
npm run build          # Vite production bundle
npm run test:e2e       # Playwright end-to-end tests (23 tests)
npm run test:rust      # Rust backend integration & unit tests (38 #[test] cases)
```

| Suite | Location | Coverage |
| :--- | :--- | :--- |
| **Frontend Unit & Contract** | `tests/unit/` | API runtime adapters, Zod contracts, TOML parser, fill-blank parser, LaTeX preprocessing, appearance & semantic color helpers |
| **End-to-End (Playwright)** | `tests/e2e/` | Question banks, manual entry, CSV import, AI/JSON/TOML file import, AI chat, settings security, Tauri release smoke harness |
| **Rust Backend Tests** | `src-tauri/tests/` & `src-tauri/src/` | Repository CRUD, atomic transactions, schema migrations, legacy Electron DB migration, wrong-book lifecycle |

---

## Project Structure

```text
QuestPilot/
├── docs/images/                 # High-DPI README showcase screenshots
├── src/
│   ├── api/                     # Typed Tauri invoke layer, runtime adapters & Zod schemas
│   ├── components/              # Shared layout, TitleBar, Radix UI primitives & monochrome icons
│   ├── contexts/                # QuestionBank global React context
│   ├── features/                # Domain modules (dashboard, ai-chat, ai-import, practice, questions, settings, wrong-book)
│   ├── lib/                     # Appearance preferences, semantic chart colors, LaTeX & helpers
│   └── pages/                   # Top-level route views
├── src-tauri/
│   ├── src/
│   │   ├── commands/            # Thin Tauri IPC command handlers
│   │   ├── services/            # Domain services & business rules
│   │   ├── database/            # SQLite store, versioned migrations & repositories
│   │   ├── ai.rs                # Multi-provider AI HTTP client (rustls)
│   │   └── keystore.rs          # OS keychain credential integration
│   └── tests/                   # Rust integration test suite
├── tests/
│   ├── unit/                    # Vitest unit & contract tests
│   └── e2e/                     # Playwright browser & Tauri mock E2E suite
└── .github/workflows/           # CI & Release pipelines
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
