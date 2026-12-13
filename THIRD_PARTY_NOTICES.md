# Third-Party Notices

QuestPilot is licensed under the MIT License (see [LICENSE](./LICENSE)).
When optional features or embedded dependencies are enabled and distributed in binary form,
the following third-party licenses and notices apply.

---

## 1. Embedded Typst Compiler (`qp-typeset`, feature `embedded-typst`)

- **Components**: `typst`, `typst-layout`, `typst-pdf`, `typst-kit`, `typst-assets` (v0.15.1)
- **License**: Apache License, Version 2.0 (<https://www.apache.org/licenses/LICENSE-2.0>)
- **Upstream**: <https://github.com/typst/typst>

When compiled with `typst-kit`'s `embedded-fonts` feature (`typst-assets/fonts`), the binary embeds
subset/standard Latin, math, monospace, and fallback fonts whose upstream `NOTICE` terms include:

1. **Libertinus Serif** (`LibertinusSerif-*.otf`)
   - Copyright © 2012-2024 The Libertinus Project Authors
   - License: **SIL Open Font License (OFL) Version 1.1**
   - Reserved Font Names: `"Linux Libertine"`, `"Biolinum"`, `"STIX Fonts"`

2. **New Computer Modern & New Computer Modern Math** (`NewCM*.otf`, excluding `NewCM10-Regular.otf`)
   - License: **GUST Font License (GFL) Version 1.0**

3. **New Computer Modern Regular** (`NewCM10-Regular.otf`)
   - License: **GNU General Public License Version 3 or later with Font Exception (GPL-3.0-or-later WITH Font-exception-2.0)**
   - Note: Under the Font Exception, documents (PDFs) produced by embedding this font are not themselves subject to the GPL; redistributing `typst-assets` fonts in binary form requires retaining this notice and license text (see upstream `typst-assets` `NOTICE` file).

4. **DejaVu Sans Mono** (`DejaVuSansMono*.ttf`)
   - Copyright (c) 2003 by Bitstream, Inc. All Rights Reserved. Copyright (c) 2006 by Tavmjong Bah.
   - License: **Bitstream Vera / DejaVu License**

5. **Foxit PDF Fallback Fonts** (`Foxit*.pfb`)
   - Copyright 2014 PDFium Authors. All rights reserved.
   - License: **BSD-style License**

6. **Color ICC Profiles** (`files/icc/*-v4.icc`)
   - License: **Creative Commons Zero v1.0 Universal (CC0-1.0)**

Chinese CJK glyphs are loaded at runtime from the host operating system's installed fonts
(e.g., Windows `Noto Serif SC`, `SimSun`, `Microsoft YaHei`) rather than bundled inside QuestPilot.

---

## 2. Optional Local Semantic Embedding Backend (`qp-embed`, feature `local-bert`)

- **Components**: `fastembed` (v7.8.2), `candle-core` / `candle-nn` (v0.11.x), `tokenizers` (v0.23.x)
- **License**: Apache License, Version 2.0 / MIT (dual-licensed for `candle-*`)
- **Upstream**: <https://github.com/Anush008/fastembed-rs>, <https://github.com/huggingface/candle>

Model weights are **not** bundled inside the QuestPilot binary or installer. When downloaded on demand
by users for evaluation or optional local semantic retrieval:

- **`BAAI/bge-small-zh-v1.5`** & **`BAAI/bge-small-en-v1.5`**: MIT License (Beijing Academy of Artificial Intelligence)

---

## 3. Core Desktop & Rust Dependencies

- **Tauri 2** (`tauri`, `tauri-plugin-dialog`): Apache-2.0 / MIT
- **Vercel AI SDK** (`ai`, `@ai-sdk/openai-compatible`, `@ai-sdk/anthropic`, `@ai-sdk/google`): Apache-2.0
- **pdf_oxide**: Apache-2.0 / MIT
- **calamine**: MIT
- **ECharts 6**: Apache-2.0
- **KaTeX**: MIT
