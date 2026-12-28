<div align="center">

<h1>QuestPilot</h1>

<p>
  <strong>A Local-First, AI-Powered Desktop Workbench for Question Banks, FSRS Mastery &amp; Streaming Study Workflows</strong>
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
  <img src="https://img.shields.io/badge/Vercel%20AI%20SDK-Streaming-171717?style=flat" alt="Vercel AI SDK" />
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

<p><em>Local-first Windows desktop workbench built with Tauri 2 + React 19 + Rust 2024 + SQLite (sqlx WAL) + Vercel AI SDK — zero accounts, zero sidecar runtimes, live zh-CN/EN switching, full keyboard flow.</em></p>

</div>

---

## Why QuestPilot?

Most study and question-bank tools either trap your notes behind cloud subscriptions or clutter the screen with noisy gamification. **QuestPilot** is designed as a calm, publication-grade desktop studio for serious learners and exam prep:

- **100% Local-First & Private** — All banks, practice histories, FSRS review states, wrong-question records, and AI conversations live in a local SQLite database; multi-profile API keys are isolated in the OS keychain and injected exclusively inside Rust's secure streaming proxy.
- **Calm Editorial Monochrome Interface** — Pure achromatic neutrals (`R = G = B`), floating workspace canvas, Apache ECharts 6 analytics, and restrained data-driven accents reserved strictly for charts and semantic status.
- **Full-Loop Study Workflow** — Native Word / PDF / Excel / Image OCR / JSON / TOML / CSV ingestion with **live question-by-question streaming** → semantic & exact deduplication → keyboard-driven practice with **local math + AI semantic grading** → **FSRS-5 spaced-repetition review** → **streaming AI tutor** with native bank/wrong-book awareness, multimodal attachments, and local MCP interoperability.
- **Production-Grade Rust & TypeScript Engineering** — Single-binary dual-language workspace (`qp-domain`, `qp-app`, `qp-store`, `qp-embed`, `qp-ingest`, `qp-typeset`, `qp-mcp`), `sqlx 0.8` async WAL pool, `tauri-specta` end-to-end typed IPC bindings, Tauri Channel key-injected streaming proxy, in-app GitHub Releases updater, and automated CI quality gates.

---

## Visual Showcase

### 1. Multi-Dimensional ECharts 6 Analytics Dashboard & Standalone Activity Logs
Compact KPI strip, **FSRS 14-day review forecast**, **learning activity heatmap** (active-period / 90-day toggle), **cross-bank volume & accuracy comparison with click-to-drill-down**, daily correct/wrong breakdown & **BKT mastery toggle**, single-bank accuracy curve, question-type donut, and a dedicated **Activity Logs** page.

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/dashboard-light.png" alt="Dashboard Light Mode" />
      <br /><sub><strong>Light Mode</strong> — Low-contrast outer shell (<code>#FAFAFA</code>) &amp; floating sheet (<code>#FFFFFF</code>)</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/dashboard-dark.png" alt="Dashboard Dark Mode" />
      <br /><sub><strong>Dark Mode</strong> — Pure neutral obsidian (<code>#0D0D0D</code> / <code>#161616</code>) with balanced dark-mode ECharts styling</sub>
    </td>
  </tr>
</table>

### 2. Question Bank Management, Offline Exam Typesetting & Focused Practice
Manage 5 question types with keyword/semantic search, exact & semantic duplicate cleanup, **offline exam paper preview & PDF/Typst/HTML export**, Anki `.apkg` export, and Recycle Bin restore — then practice with `A–D` / `1–4` / `Enter` shortcuts, **CortexJS math equivalence**, and **AI semantic grading** for fill-in-the-blank & short-answer questions.

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/question-bank.png" alt="Question Bank Detail" />
      <br /><sub><strong>Question Bank</strong> — Dusty-sage highlights, semantic dedup, offline typesetting &amp; Anki export</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/practice-quiz.png" alt="Focused Practice Quiz" />
      <br /><sub><strong>Focused Practice</strong> — Keyboard shortcuts, local punctuation/math tolerance &amp; AI semantic grading with manual override</sub>
    </td>
  </tr>
</table>

### 3. Unified Multi-Format Ingestion (Word / PDF / Excel / OCR) & Streaming AI Tutor
Upload or drag-and-drop **Word (`.docx` with OMML math & tables / `.doc`)**, **PDF (`.pdf`, including automatic scanned-PDF page extraction for OCR)**, **Excel (`.xlsx` / `.xls` / `.xlsb` / `.ods`)**, screenshots (`Ctrl+V`), Markdown, JSON, TOML, or CSV — with desktop file icon tiles and **live question-by-question streaming** via Vercel AI SDK (`streamText` + `Output.array` / `elementStream`). Chat in a minimalist streaming AI workspace with collapsible reasoning display, stop-generation control, native bank/wrong-book awareness, and `+` menu image/document uploads.

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/images/question-import.png" alt="Multi-Format Question Import" />
      <br /><sub><strong>Unified Import</strong> — Word / PDF / Excel / Image OCR streaming parser, desktop file cards &amp; inline editing</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/images/ai-chat-dark.png" alt="AI Q&A with LaTeX Math" />
      <br /><sub><strong>Streaming AI Q&amp;A</strong> — Live token streaming, reasoning disclosure, stop button, KaTeX math &amp; Word/PDF/Excel/image uploads</sub>
    </td>
  </tr>
</table>

### 4. Floating Split-Pane Settings, Multi-Profile AI APIs, Local MCP & In-App Updater
Centered split-pane settings modal with live appearance controls (`Light / Dark / System`, font scale, font family, reduced motion, live `zh-CN` / `en` switching), **multi-profile saved AI API configurations** (isolated OS keyring secrets & 1-click switching), **Local MCP Server** controls with token rotation, **FSRS parameter optimizer**, database health/snapshots, and a **green upward-arrow sidebar update button** for direct in-app updates from GitHub Releases.

<p align="center">
  <img src="docs/images/settings-appearance.png" alt="Floating Settings Modal" width="840" />
</p>

---

## Core Features

| Module | Capabilities |
| :--- | :--- |
| **Analytics Dashboard & Logs** | Apache ECharts 6 multi-chart dashboard: FSRS 14-day review forecast, learning heatmap (`Active / 90d`), cross-bank comparison with drill-down linkage, daily accuracy / BKT mastery toggle, single-bank trend curve, type donut, plus a standalone Activity Logs page |
| **Question Banks & Export** | Create / edit / delete banks; paginated browsing, keyword & semantic search (zero-bloat n-gram default + optional on-demand pure-Rust `BGE-Small-ZH` download in Settings), exact (BLAKE3) & two-stage hybrid semantic dedup (local vector recall + AI judge), Recycle Bin restore & revision history; **embedded Typst 0.15 publication-grade offline PDF typesetting** (`A4 / B4 Two-Column / Wrong-Book` with LaTeX math & tables), Anki `.apkg` & UTF-8 BOM CSV export |
| **Multi-Format & Streaming Ingestion** | Pure-Rust native parsing for **Word** (`.docx` with OMML→LaTeX & tables, `.doc` OLE2/RTF), **PDF** (`pdf_oxide` CJK text + scanned-PDF image extraction), **Excel** (`calamine` multi-sheet `.xlsx`/`.xls`/`.xlsb`/`.ods`), **Image OCR** (`Ctrl+V` / upload / drag-drop), JSON, TOML, CSV & Manual drafts; live question-by-question streaming (`Output.array` / `elementStream`) with stop-parsing preservation |
| **Practice & AI Grading** | Keyboard-first quiz sessions (`A–D` / `1–4` / `Enter`), CortexJS mathematical equivalence, local punctuation/space tolerance, and **AI semantic grading** with score, feedback, matched/missing points & manual override for fill-in-the-blank and short-answer questions |
| **Wrong-Book & FSRS-5 Review** | Automatic wrong-answer collection, configurable mastery threshold, **FSRS-5 spaced-repetition review queue** (`Again / Hard / Good / Easy`), and one-click FSRS parameter optimization |
| **Streaming AI Q&A Studio** | Token-by-token streaming via **Rust key-injected proxy + Vercel AI SDK**, collapsible reasoning display, instant **Stop Generation** (`AbortSignal` → Rust stream cancel), native local bank/wrong-book/RAG context, `+` menu & drag-drop uploads for images + Word/PDF/Excel/text files, KaTeX math & persistent chat history |
| **Multi-Profile API, MCP & Updater** | Save & 1-click switch multiple AI API profiles with per-profile OS keyring isolation; built-in **Local MCP Server** (`http://127.0.0.1:<port>/mcp`) with token rotation; automatic **GitHub Releases in-app updater** with a green upward-arrow indicator above the sidebar menu |
| **Command Palette & Data Safety** | `Ctrl/Cmd + K` quick navigation; auto-detection & lossless backup-and-replace migration for legacy v1.9 Electron databases; SQLite integrity health checks & `VACUUM INTO` snapshots |

---

## Design & UX Craftsmanship

- **Pure Achromatic Neutrals (`R = G = B`)**: Every shell surface, sidebar rail, border, and floating sheet eliminates blue/zinc cast for crisp paper-like clarity in light mode and calm obsidian contrast in dark mode.
- **Restrained Semantic & Data Palette**: UI chrome stays monochrome; unified muted crimson (`#C54E4E` / `#D66B6B`), forest sage (`#3A8E6B` / `#58A885`), warm ochre, and steel slate are reserved exclusively for charts and status feedback.
- **Accessible Desktop Primitives**: Built with Radix UI (`Dialog`, `AlertDialog`, `DropdownMenu`, `Tooltip`, `ScrollArea`), `cmdk` command palette, native Windows shell file icons (`SHGetFileInfoW` with color-coded SVG fallbacks for `PDF` / `DOCX` / `XLSX` / `JSON` / `TOML` / `MD`), and smooth center-origin modal transitions.

---

## Architecture

QuestPilot pairs a reactive TypeScript renderer & AI orchestration layer with a strictly layered Rust desktop core — compiled into a single binary with zero sidecar runtimes (see [docs/architecture/target-architecture-v3.md](docs/architecture/target-architecture-v3.md)):

```mermaid
flowchart TD
    UI["React 19 · TanStack Query"] --> API["@questpilot/bindings"]
    UI --> SDK["Vercel AI SDK"]
    API -->|"Tauri IPC"| HOST["Desktop host · Tauri 2"]
    SDK -->|"Streaming channel"| HOST
    HOST -->|"Authenticated requests"| AI["AI providers"]
    HOST --> DOC["Documents and exams<br/>qp-ingest · qp-typeset"]
    HOST --> APP["qp-app<br/>Use cases and ports"]
    HOST -->|"Assemble"| STORE["qp-store<br/>SQLite repositories"]
    STORE -.->|"Implement ports"| APP
    APP --> DOM["qp-domain<br/>Grading · FSRS · BKT · Search"]
    STORE --> DB[("SQLite · WAL")]
    STORE --> KEY["OS keyring"]
    STORE --> EMBED["qp-embed<br/>Local vectors"]
    EXT["External agents"] -->|"Local HTTP"| MCP["qp-mcp"]
    MCP --> APP
```

### Engineering Highlights

1. **Key-Injected Rust Streaming Proxy + Vercel AI SDK**
   - Frontend orchestrates streaming chat (`fullStream` text + reasoning deltas) and structured streaming question import (`streamText` + `Output.array` + `elementStream`) via a custom `fetch` over Tauri `Channel<AiProxyStreamEvent>`. Rust enforces strict same-origin SSRF validation, deduplicates `Content-Type`, injects real OS keyring API keys, streams lossless Base64 byte chunks, and cancels live HTTP connections immediately on `AbortSignal`.
2. **Modular Rust Workspace (`qp-domain` / `qp-app` / `qp-store` / `qp-embed` / `qp-ingest` / `qp-typeset` / `qp-mcp`)**
   - Pure zero-IO domain core (`QuestionKind`, `AppError`, FSRS-5, BKT, BLAKE3 dedup, `proptest` grading) paired with pure-Rust document ingestion (`pdf_oxide`, `calamine`, `cfb`, OMML→LaTeX), `sqlx 0.8` WAL storage, and a local MCP server.
3. **End-to-End `tauri-specta` Contract & Zero-Drift CI**
   - All Tauri commands, channels, and realtime events export deterministically into `@questpilot/bindings` (`packages/bindings/src/index.ts`), verified in CI via `git diff --exit-code`.
4. **Defense-in-Depth Desktop Security**
   - Per-profile API keys stay exclusively in the OS credential manager with zero SQLite plaintext; `AuthorizedPathRegistry` enforces strict file read/write allowlists; the in-app updater restricts downloads to official GitHub release hosts and rejects path traversal.
5. **Modern Frontend with Strict Performance Budget**
   - React 19 + React Compiler, Vite 8 Rolldown, Tailwind CSS v4, lazy-loaded AI SDK providers (`< 250 KB gzip` initial JS CI budget), and zero-reload `zh-CN` / `en` switching.

---

## Tech Stack

| Layer | Technologies |
| :--- | :--- |
| **Desktop Shell** | Tauri 2, `@tauri-apps/api/window`, `tauri-plugin-dialog`, `tauri-specta`, Tauri Channels, strict CSP |
| **Frontend** | React 19 + React Compiler, TypeScript 5.9, Vite 8 (Rolldown), Tailwind CSS v4 |
| **AI Orchestration** | Vercel AI SDK (`ai`, `@ai-sdk/openai-compatible`, `@ai-sdk/anthropic`, `@ai-sdk/google`), Zod 4 |
| **Routing, State & Math** | TanStack Router, TanStack Query 5, TanStack Form, TanStack Virtual, XState v5, CortexJS Compute Engine, KaTeX |
| **i18n, UI & Charts** | Paraglide JS 2 (`zh-CN` / `en`), Radix UI, Framer Motion 12, Sonner, `cmdk`, Apache ECharts 6 |
| **Backend & Document Engines** | Rust 2024 Workspace, `sqlx 0.8` SQLite (WAL), `reqwest` (`rustls`), `keyring` 3, `pdf_oxide`, `calamine`, `cfb`, `blake3`, `windows` crate |
| **Quality & Testing** | `oxlint` (0 warnings), `oxfmt`, Vitest 4, `proptest`, Playwright E2E, `cargo clippy -D warnings`, GitHub Actions CI |

---

## Quick Start

### Prerequisites

- **Node.js** `>= 22` and **pnpm** `>= 10` (via Corepack)
- **Rust** stable toolchain (via [rustup](https://rustup.rs/)) + Visual Studio C++ Build Tools (MSVC) on Windows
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

Check [GitHub Releases](https://github.com/Congmoow/QuestPilot/releases) for the Windows x64 installer or Apple Silicon disk image available for each version. Back up your data before upgrading. From 1.9.1, download and install the new version manually. From 2.0 previews, check for updates under **System Settings → Appearance**. Follow the installer on Windows. On macOS, quit the app and replace it with the copy on the mounted disk image.

**Installation notice for 2.0.0**  The Windows installer is unsigned. The Mac app has an ad hoc signature and has not been notarized. Your system may warn or block installation. Check the [SHA-256 checksums](docs/architecture/desktop-release.md#200-的分发方式) before installing.

---

## Configuration & Local Data

- **Multi-Profile AI API Settings** (`System Settings → AI API`): Save, switch, clone, and test multiple provider presets (**OpenAI**, **Claude**, **Google Gemini**, **DeepSeek**, **Qwen**, **Zhipu GLM**, **Kimi**, and **Custom OpenAI-compatible** gateways) with OS-keyring-isolated API keys.
- **Appearance, Language & Updates** (`System Settings → Appearance`): Live `简体中文` / `English` switching, Light/Dark/System themes, font scale & family presets, reduced motion, and manual update checks.
- **Local MCP & FSRS Optimizer** (`System Settings → MCP / Learning`): Start/stop the local HTTP MCP server, rotate bearer tokens, and run one-click FSRS parameter optimization.
- **Data Safety & Trash**: Soft-deleted questions can be restored anytime from the Question Bank Recycle Bin; WAL-safe snapshots (`VACUUM INTO`), integrity checks, and legacy Electron migrations live in `System Settings → Migration`.
- The database lives at `%APPDATA%\com.questpilot.desktop\questpilot.db` on Windows and `~/Library/Application Support/com.questpilot.desktop/questpilot.db` on macOS. The first upgrade from 1.9.1 saves a snapshot in the adjacent `backups` directory.

---

## Testing & Quality Gates

Branch pushes and pull requests targeting the main branches run [CI](.github/workflows/ci.yml) for the frontend, Rust on Windows and macOS, native credential storage, generated bindings, and Playwright. See the [desktop release guide](docs/architecture/desktop-release.md) for native install, upgrade, and signing checks.

```bash
pnpm run i18n:check && pnpm run i18n:build  # Paraglide bilingual key parity & compile
pnpm run lint && pnpm run format:check      # oxlint (0 warnings) & oxfmt
pnpm run typecheck                          # Strict TypeScript check
pnpm run test:unit                          # Vitest unit & contract tests
pnpm run arch:check && pnpm run arch:check:rust  # Frontend graph and Rust boundaries
pnpm run test:arch                          # Architecture and cache script fixtures
pnpm run bindings:check                     # Regenerate IPC bindings and check for drift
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
│   ├── src/                     # React 19 frontend (app, entities/ai, features, components, pages)
│   ├── src-tauri/               # Async Tauri 2 shell, ai_proxy streaming proxy, updater, Win shell icons, security allowlist
│   └── tests/unit/              # Vitest unit & contract tests
├── crates/
│   ├── qp-domain/               # Zero-IO domain models, errors, BLAKE3 dedup, grading, FSRS-5 & BKT
│   ├── qp-app/                  # Async Ports traits, AppServices & AI study-context builder
│   ├── qp-store/                # sqlx 0.8 WAL pool, migrations, v1.9 upgrader, change feed, profile keyring and Anki (.apkg) export
│   ├── qp-embed/                # EmbeddingProvider trait & local n-gram vector search
│   ├── qp-ingest/               # Word (.docx/.doc), PDF (pdf_oxide), Excel (calamine), CSV and TOML
│   ├── qp-typeset/              # Offline exam paper Typst/HTML/PDF generator
│   └── qp-mcp/                  # Local HTTP MCP Server
├── packages/bindings/           # Generated tauri-specta TypeScript IPC & Event contract (@questpilot/bindings)
├── docs/
│   ├── adr/                     # Architecture Decision Records (0001–0004)
│   ├── architecture/            # Canonical architecture baseline (target-architecture-v3.md)
│   └── images/                  # High-DPI README showcase screenshots
├── scripts/                     # i18n parity gate, bundle size budget gate, asset optimization
├── tests/e2e/                   # Playwright browser & Tauri smoke E2E suite
└── .github/workflows/           # Windows, macOS and Ubuntu CI, desktop installers and releases
```

---

## Roadmap (Evidence-Driven Spikes)

See [docs/architecture/target-architecture-v3.md](docs/architecture/target-architecture-v3.md) for the canonical roadmap:

- **Completed — Semantic Model Benchmark (`qp-embed`)**: Evaluated 48 realistic Chinese/math/bilingual/hard-negative pairs (`LocalNgramEmbedder` vs. pure-Rust `fastembed` `candle` `BAAI/bge-small-zh-v1.5`) and verified cross-dimension SQLite index migration; see [step2-embed-benchmark.md](docs/architecture/step2-embed-benchmark.md)
- **Completed — Embedded Typst Vertical Spike (`qp-typeset`)**: Implemented native LaTeX-to-Typst math/table conversion, strict sandboxed `SandboxedTypstWorld`, and side-by-side Poppler-verified PDF print samples behind opt-in feature `embedded-typst`; see [step3-typst-spike.md](docs/architecture/step3-typst-spike.md)
- **Next — AI Chat Tool Calling & Two-Stage Dedup**: On-demand local bank/wrong-book tool calls over Vercel AI SDK, plus opt-in on-demand `bge-small-zh-v1.5` candidate recall paired with LLM Judge verification
- **Conditional Windows Native Extensions**: Only introduce narrow native bindings if future capabilities (e.g., global screen-capture HUD or UIAutomation) exceed Rust's `windows` crate

---

## License

Released under the **[MIT License](LICENSE)** — Copyright &copy; 2026 WangZhongWu. Optional feature notices are documented in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
