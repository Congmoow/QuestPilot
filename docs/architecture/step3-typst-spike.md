# Step 3 纵向验证报告：`qp-typeset` 嵌入式 Typst 0.15 PDF 样张与成本评估

> 评测日期：2026-12-13 · 测试平台：Windows x86_64（MSVC `rustc 1.100.1`，Poppler `25.07.0` 视觉渲染审阅）  
> 核心实现：[crates/qp-typeset/src/markup.rs](../../crates/qp-typeset/src/markup.rs) · [crates/qp-typeset/src/typst_engine.rs](../../crates/qp-typeset/src/typst_engine.rs) · [crates/qp-typeset/examples/typst_spike.rs](../../crates/qp-typeset/examples/typst_spike.rs)  
> 第三方合规声明：[THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md)

---

## 1. 验证目标与范围

围绕《v3 架构基线》Step 3 设定的 4 个决策门槛开展实测纵向验证：

1. **纯离线数学/表格排版能力**：不依赖任何 `@preview/...` 外部 Typst 包，以纯 Rust `markup.rs` 将题干与解析中的行内公式（`$...$`）、块级公式（`$$...$$`）、分数/根式/积分/求和/极限、矩阵（`pmatrix`/`bmatrix`）、分段函数（`cases`）、粗体、行内代码与 Markdown 管道表格转换为原生 Typst 语法（并保护 `$100` 等货币符号不被误识别为公式）。
2. **严格沙箱文件访问边界**：实现 `SandboxedTypstWorld`，仅暴露内存中唯一的 `main.typ`，对任何 `#read` / `#include` / `#import` / `@preview/...` 外部文件或网络包访问一律返回 `FileError::AccessDenied`，并通过安全单测验证。
3. **混合字体与合规评估**：采用进程级 `OnceLock` 缓存 `typst-kit::fonts::embedded()`（拉丁与 `New Computer Modern Math` 数学字体）+ `typst-kit::fonts::system()`（Windows 系统自带 `Noto Serif SC` / `SimSun` / `Microsoft YaHei`，零 20MB+ 中文字体打包膨胀），并审计 `typst-assets` 的上游 `NOTICE` 许可证义务。
4. **样张视觉与资源代价实测**：同一份 12 题含中文/公式/矩阵/表格的综合试卷（覆盖 A4 标准卷、B4 横向双栏卷、错题巩固红字解析纸）及 100 题压力测试卷，横向对比内置 `%PDF-1.4` 渲染器与嵌入式 `typst 0.15.1 + typst-pdf 0.15.1`，并用 Poppler `pdftoppm` 渲染为 PNG 逐页视觉核验。

---

## 2. 实测性能、体积与编译成本

### 2.1 编译耗时与包体增量（Windows MSVC Release）

| 维度 | 基线（无 `embedded-typst`） | 启用 `embedded-typst`（`typst 0.15.1`） | 净增量 |
| :--- | :---: | :---: | :---: |
| 新增直接/传递 crate 数 | — | +142 crates（含 `typst-*`、`krilla`、`hayro`、`wasmi`、`syntect`、`fontdb`） | `+142` |
| 冷构建耗时（Release） | — | `3m 45s`（首次编译） | `+3m 45s` |
| 增量重编译耗时（仅改 `qp-typeset`） | `< 2 s` | `4.5 s` | `+2.5 s` |
| 示例 Release `.exe` 原始体积（默认未压缩） | `7.17 MB` | `52.19 MB` | `+45.02 MB` |
| 示例 Release `.exe` 原始体积（`strip` + `thin LTO` + `opt-level="s"`） | — | **`42.75 MB`**（较未压缩 `-9.44 MB` / `-18.1%`） | — |
| 示例 Release `.exe` Gzip 压缩体积（优化前 → 优化后） | — | `22.83 MB` → **`18.82 MB`**（`-4.01 MB` / `-17.6%`） | — |
| 完整桌面端 `questpilot-tauri.exe`（含 Typst 0.15 + 纯 Rust Candle，不含模型权重） | — | **`63.66 MB` 原始 / `25.67 MB` Gzip**（估算 NSIS LZMA 整包约 `21 ~ 24 MB`） | — |
| 其中 `typst-assets` 内置字体体积 | `0 MB` | `9.49 MB`（含 `Libertinus Serif`、`NewCM*`、`DejaVuSansMono`、`Foxit*`） | `+9.49 MB` |

### 2.2 真实试卷排版耗时、页数与输出 PDF 质量对比

> 字体扫描仅在进程首次排版时执行一次（`OnceLock` 缓存）：扫描 563 个系统+内置字形耗时 **`88.8 ms`**，后续每次导出均复用缓存。

| 试卷样张 | 引擎 | PDF 体积 | 页数 | 编译 + 导出总耗时 | Poppler / `pdf_oxide` 核验结果 |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **A4 标准卷（12 题 + 卷尾答案）** | Legacy `%PDF-1.4` | `17.6 KB` | 2 页 | `0.25 ms` | 报缺 `STSong-Light` 字体；ASCII 宽字距严重、多行右侧截断溢出、公式与表格为原始源码 |
| **A4 标准卷（12 题 + 卷尾答案）** | **Embedded Typst 0.15** | `169.4 KB` | 3 页 | `116.5 ms`（首编 `101.3` + 导出 `15.2`） | **0 字体缺失错误**；分数/积分/矩阵/表格/行内代码完美印刷；`pdf_oxide` 正常提取 2,234 字符 |
| **B4 横向双栏正式卷（12 题 + 密封线）** | Legacy `%PDF-1.4` | `11.5 KB` | 1 页 | `0.13 ms` | 同上（无双栏防跨栏断题、公式原始字符溢出） |
| **B4 横向双栏正式卷（12 题 + 密封线）** | **Embedded Typst 0.15** | `132.4 KB` | 1 页 | **`18.4 ms`**（`6.7` + `11.7`） | 双栏均衡排版、整题不跨栏断裂、`cases` 分段函数与柯西不等式完美居中、`$100` 货币原样保留 |
| **A4 错题复盘纸（12 题 + 红字解析）** | Legacy `%PDF-1.4` | `21.8 KB` | 3 页 | `0.22 ms` | 无圆角订正框、红字解析中的公式未渲染 |
| **A4 错题复盘纸（12 题 + 红字解析）** | **Embedded Typst 0.15** | `171.0 KB` | 4 页 | **`26.3 ms`**（`11.1` + `15.2`） | 圆角灰色订正笔记框 + 红色参考答案/解析内嵌真数学公式（`∫₀¹ x² dx = 1/3`） |
| **百题压力测试卷（100 题 + 卷尾答案）** | Legacy `%PDF-1.4` | `134.5 KB` | 13 页 | `1.30 ms` | 同上 |
| **百题压力测试卷（100 题 + 卷尾答案）** | **Embedded Typst 0.15** | `485.7 KB` | 14 页 | **`73.3 ms`**（`50.4` + `22.9`） | 14 页复杂含公式试卷不到 75 毫秒完成，支持无缝全离线导出 |

---

## 3. 安全边界与合规审计

1. **沙箱安全验证（`sandbox_rejects_external_file_reads_and_imports`）**：
   - 实测 `#read("C:/Windows/win.ini")`、`#read("/etc/passwd")`、`#include "secret.typ"`、`#import "@preview/mitex:0.2.4": *` 全部被 `SandboxedTypstWorld` 拦截返回 `AccessDenied` / 编译拒绝，杜绝题库内容注入导致本地敏感文件泄露。
2. **许可证与 NOTICE 合规审计**：
   - `typst` / `typst-pdf` / `typst-kit` / `typst-assets` 均为 **Apache-2.0**；
   - 启用 `typst-kit` 的 `embedded-fonts` 会内嵌 `typst-assets/files/fonts/` 下的 4 组字体（共 `9.49 MB`），包含 **SIL OFL 1.1**（Libertinus Serif）、**GUST Font License 1.0**（NewCM Math/Bold/Italic）、**Bitstream Vera**（DejaVu Sans Mono）、**BSD-style**（Foxit）以及 **`NewCM10-Regular.otf` 的 GPL-3.0+ with Font Exception**；
   - 已在仓库根目录新增 [THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md) 完整登记所有版权与许可声明，满足二进制再分发义务。
3. **LaTeX → Typst 实测避坑（已内置修复）**：
   - **多字母变量拆词**：Typst 数学模式将 `dx`、`ax`、`4ac`、`QK` 视为单一变量导致 `unknown variable`，`markup.rs` 已自动转为 `dif x`、`a x`、`4 a c`、`Q K`；
   - **含逗号分子/分母的分数**：`frac(chevron.l u, v chevron.r, ...)` 会被 Typst 误判为 3 参数，`markup.rs` 已统一改用 Typst 原生 `(num)/(den)` 语法，彻底消除逗号冲突。

---

## 4. 决策结论与正式落地状态（已切换上线）

- **印刷质量收益：压倒性胜出**。Poppler 实测样张显示，原内置 `%PDF-1.4` 渲染器在含数学公式、Markdown 表格与中英混排试卷上存在严重的字距错位、右边界截断和缺字体告警；嵌入式 `typst 0.15` 产出的 PDF 达到正式出版印刷级水准，且 100 题复杂试卷仅需 `73 ms`。
- **已完成产品化切换与体积压缩**：
  1. **体积压缩配置生效**：已在工作区 [Cargo.toml](../../Cargo.toml) 配置 `[profile.release]`（`strip = "symbols"`、`lto = "thin"`、`codegen-units = 1`、`opt-level = "s"`），实测 `typst_spike.exe` 原始体积由 `52.19 MB` 压降至 **`42.75 MB`（-18.1%）**，Gzip 体积由 `22.83 MB` 压降至 **`18.82 MB`（-17.6%）**；完整桌面二进制 `questpilot-tauri.exe`（同时包含嵌入式 Typst 0.15 与纯 Rust Candle 本地推理引擎）原始 `63.66 MB`、Gzip 仅 **`25.67 MB`**。
  2. **桌面端默认启用 + 安全兜底**：[apps/desktop/src-tauri/Cargo.toml](../../apps/desktop/src-tauri/Cargo.toml) 已默认启用 `qp-typeset/embedded-typst`，[typeset.rs](../../apps/desktop/src-tauri/src/commands/typeset.rs) 通过 `render_pdf_bytes_best` 优先输出嵌入式 Typst 0.15 PDF，异常时自动回退至内置 `%PDF-1.4` 渲染器保障可用性。
  3. **合规声明随包分发**：[THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md) 已通过 [tauri.conf.json](../../apps/desktop/src-tauri/tauri.conf.json) 的 `bundle.resources` 纳入 Windows NSIS 安装包。
