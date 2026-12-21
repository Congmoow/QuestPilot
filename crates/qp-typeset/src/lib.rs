//! 离线试卷与错题本排版引擎（`qp-typeset`）。
//!
//! 支持 3 套出版级模板（A4 标准试卷 / B4 双栏考试卷 / 错题巩固专练纸）与 3 种答案模式
//! （纯题目卷 / 卷尾附参考答案 / 题下红色解析版），同步产出：
//! - 规范 Typst `.typ` 源码（原生转换 LaTeX 数学公式、粗体、行内代码与 Markdown 表格）；
//! - 自包含 `@page` 出版级 HTML（支持 WebView2 一键打印/另存 PDF，自带装订线与双栏）；
//! - 纯 Rust 零外部依赖多页 `%PDF-1.4` 矢量 PDF 字节流（默认基线）以及可选 `embedded-typst`
//!   嵌入式 Typst 编译器直出出版级矢量 PDF（严格沙箱文件边界 + 系统 CJK / 内置数学字体）。

pub mod markup;
#[cfg(feature = "embedded-typst")]
pub mod typst_engine;

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use base64::Engine;
use qp_domain::{
    Question, extract_media_filenames, is_valid_media_filename, media_mime_from_filename,
    parse_media_token_at, strip_media_tokens,
};
use serde::{Deserialize, Serialize};

use crate::markup::{escape_typst_plain, render_rich_typst_with_media};

#[derive(Debug, Deserialize)]
struct ParsedOption {
    id: String,
    text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum TypesetTemplate {
    A4Standard,
    B4TwoColumn,
    WrongBookSheet,
}

/// 单一模板规格表：统一驱动 Typst、HTML 打印稿与内置 `%PDF-1.4` 渲染器。
#[derive(Debug, Clone, Copy)]
struct TemplateSpec {
    page_w: f32,
    page_h: f32,
    columns: usize,
    left_margin: f32,
    left_margin_with_sealing: f32,
    typst_page_setup: &'static str,
    html_page_css: &'static str,
    body_class: &'static str,
    include_notes_box: bool,
}

fn template_spec(template: TypesetTemplate) -> TemplateSpec {
    match template {
        TypesetTemplate::A4Standard => TemplateSpec {
            page_w: 595.0,
            page_h: 842.0,
            columns: 1,
            left_margin: 48.0,
            left_margin_with_sealing: 68.0,
            typst_page_setup: "#set page(paper: \"a4\", margin: (left: 24mm, right: 18mm, top: 20mm, bottom: 20mm), numbering: \"第 1 / 1 页\")\n",
            html_page_css: "size: A4 portrait; margin: 18mm;",
            body_class: "tpl-a4",
            include_notes_box: false,
        },
        TypesetTemplate::B4TwoColumn => TemplateSpec {
            page_w: 1032.0,
            page_h: 728.0,
            columns: 2,
            left_margin: 44.0,
            left_margin_with_sealing: 72.0,
            typst_page_setup: "#set page(paper: \"iso-b4\", flipped: true, columns: 2, margin: (left: 26mm, right: 16mm, top: 16mm, bottom: 16mm), numbering: \"第 1 / 1 页\")\n",
            html_page_css: "size: B4 landscape; margin: 14mm;",
            body_class: "tpl-b4",
            include_notes_box: false,
        },
        TypesetTemplate::WrongBookSheet => TemplateSpec {
            page_w: 595.0,
            page_h: 842.0,
            columns: 1,
            left_margin: 48.0,
            left_margin_with_sealing: 48.0,
            typst_page_setup: "#set page(paper: \"a4\", margin: (left: 18mm, right: 18mm, top: 18mm, bottom: 18mm), numbering: \"第 1 / 1 页\")\n",
            html_page_css: "size: A4 portrait; margin: 16mm;",
            body_class: "tpl-wrongbook",
            include_notes_box: true,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum TypesetAnswerMode {
    QuestionsOnly,
    WithAnswers,
    InlineRedAnalysis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum TypesetExportFormat {
    Pdf,
    Typst,
    Html,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TypesetRequest {
    pub title: String,
    pub subtitle: Option<String>,
    pub template: TypesetTemplate,
    pub answer_mode: TypesetAnswerMode,
    pub show_sealing_line: bool,
    pub questions: Vec<Question>,
    /// 本地题目媒体目录（由后端命令层注入，不暴露给前端 IPC 契约）。
    #[serde(skip)]
    #[specta(skip)]
    pub media_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TypesetPreview {
    pub typst_source: String,
    pub html_document: String,
    pub question_count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfEngineKind {
    Typst,
    Legacy,
}

#[derive(Debug, Clone)]
pub struct PdfExportOutput {
    pub bytes: Vec<u8>,
    pub engine: PdfEngineKind,
    pub page_count: Option<usize>,
    pub fallback_reason: Option<String>,
}

/// 生成最佳可用 PDF 字节流：启用 `embedded-typst` 时优先使用沙箱 Typst 0.15 出版级引擎，
/// 若个别异常题干导致 Typst 编译报错，则自动无缝回退内置 `%PDF-1.4` 引擎确保导出永不中断。
pub fn render_pdf_bytes_best(req: &TypesetRequest) -> PdfExportOutput {
    #[cfg(feature = "embedded-typst")]
    {
        match typst_engine::render_typst_pdf(req) {
            Ok(report) => PdfExportOutput {
                bytes: report.pdf_bytes,
                engine: PdfEngineKind::Typst,
                page_count: Some(report.page_count),
                fallback_reason: None,
            },
            Err(reason) => PdfExportOutput {
                bytes: render_pdf_bytes(req),
                engine: PdfEngineKind::Legacy,
                page_count: None,
                fallback_reason: Some(reason),
            },
        }
    }
    #[cfg(not(feature = "embedded-typst"))]
    {
        PdfExportOutput {
            bytes: render_pdf_bytes(req),
            engine: PdfEngineKind::Legacy,
            page_count: None,
            fallback_reason: None,
        }
    }
}

/// 生成预览数据包（Typst 源码 + 可直接打印的 HTML）。
pub fn build_preview(req: &TypesetRequest) -> TypesetPreview {
    TypesetPreview {
        typst_source: render_typst_source(req),
        html_document: render_print_html(req),
        question_count: req.questions.len() as u32,
    }
}

fn question_type_label(qtype: &str) -> &'static str {
    match qtype {
        "single" => "单选题",
        "multiple" => "多选题",
        "boolean" => "判断题",
        "fill" => "填空题",
        "short" => "简答题",
        _ => "综合题",
    }
}

fn parse_options(question: &Question) -> Vec<ParsedOption> {
    question
        .options
        .as_ref()
        .and_then(|v| serde_json::from_value::<Vec<ParsedOption>>(v.clone()).ok())
        .unwrap_or_default()
}

fn escape_typst(input: &str) -> String {
    escape_typst_plain(input)
}

fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\n' => out.push_str("<br/>"),
            _ => out.push(ch),
        }
    }
    out
}

// ── 1. Typst `.typ` 源码生成器 ────────────────────────────────────────────────

pub(crate) fn collect_available_media_bytes(req: &TypesetRequest) -> HashMap<String, Vec<u8>> {
    let Some(media_dir) = req.media_dir.as_deref() else {
        return HashMap::new();
    };
    let mut filenames = HashSet::new();
    for q in &req.questions {
        for f in extract_media_filenames(&q.content) {
            filenames.insert(f);
        }
        for opt in parse_options(q) {
            for f in extract_media_filenames(&opt.text) {
                filenames.insert(f);
            }
        }
        for f in extract_media_filenames(&q.answer) {
            filenames.insert(f);
        }
        if let Some(ana) = q.analysis.as_deref() {
            for f in extract_media_filenames(ana) {
                filenames.insert(f);
            }
        }
    }

    let mut map = HashMap::new();
    for name in filenames {
        if !is_valid_media_filename(&name) {
            continue;
        }
        let path = media_dir.join(&name);
        if let Ok(meta) = std::fs::metadata(&path)
            && meta.is_file()
            && meta.len() <= 10 * 1024 * 1024
            && let Ok(bytes) = std::fs::read(&path)
        {
            map.insert(name, bytes);
        }
    }
    map
}

fn render_rich_html_with_media(text: &str, media_dir: Option<&Path>) -> String {
    if !text.contains("qp-media://") {
        return escape_html(text);
    }
    let mut out = String::with_capacity(text.len() + 64);
    let mut i = 0;
    while i < text.len() {
        if text.as_bytes()[i] == b'!'
            && let Some((alt, filename, end_idx)) = parse_media_token_at(text, i)
        {
            let clean_alt = if alt.trim().is_empty() {
                "配图"
            } else {
                alt.trim()
            };
            let rendered_img = media_dir.and_then(|dir| {
                let mime = media_mime_from_filename(filename)?;
                let bytes = std::fs::read(dir.join(filename)).ok()?;
                let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
                Some(format!(
                    "<img class=\"q-img\" src=\"data:{mime};base64,{b64}\" alt=\"{}\" />",
                    escape_html(clean_alt)
                ))
            });
            if let Some(tag) = rendered_img {
                out.push_str(&tag);
            } else {
                let _ = write!(
                    out,
                    "<span class=\"q-img-missing\">[{}]</span>",
                    escape_html(clean_alt)
                );
            }
            i = end_idx;
            continue;
        }
        if let Some(ch) = text[i..].chars().next() {
            match ch {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                '\'' => out.push_str("&#39;"),
                '\n' => out.push_str("<br/>"),
                _ => out.push(ch),
            }
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

pub fn render_typst_source_with_media(
    req: &TypesetRequest,
    available_media: Option<&HashSet<String>>,
) -> String {
    let mut out = String::with_capacity(4096);
    let title = req.title.trim();
    let display_title = if title.is_empty() {
        "QuestPilot 试卷"
    } else {
        title
    };

    let spec = template_spec(req.template);
    out.push_str("// Generated by QuestPilot v3 Offline Typeset Engine\n");
    out.push_str(spec.typst_page_setup);
    out.push_str("#set text(font: (\"Noto Serif SC\", \"SimSun\", \"Microsoft YaHei\", \"Libertinus Serif\", \"New Computer Modern\"), size: 10.5pt, lang: \"zh\")\n");
    out.push_str("#set par(leading: 0.8em, justify: true)\n\n");

    if req.show_sealing_line {
        out.push_str("#align(center)[\n");
        out.push_str("  #text(size: 9pt, fill: luma(90))[姓名：\\_\\_\\_\\_\\_\\_\\_\\_   班级：\\_\\_\\_\\_\\_\\_\\_\\_   考号：\\_\\_\\_\\_\\_\\_\\_\\_   得分：\\_\\_\\_\\_\\_\\_\\_\\_]\n");
        out.push_str("  #line(length: 100%, stroke: (dash: \"dashed\", paint: luma(140)))\n");
        out.push_str(
            "  #text(size: 8.5pt, fill: luma(120))[—————— 密 封 装 订 线 内 不 要 答 题 ——————]\n",
        );
        out.push_str("]\n#v(0.5em)\n\n");
    }

    let _ = writeln!(
        out,
        "#align(center)[#text(size: 16pt, weight: \"bold\")[{}]]",
        escape_typst(display_title)
    );
    if let Some(sub) = req.subtitle.as_deref().filter(|s| !s.trim().is_empty()) {
        let _ = writeln!(
            out,
            "#align(center)[#text(size: 10pt, fill: luma(100))[{}]]",
            escape_typst(sub.trim())
        );
    }
    out.push_str("#v(0.8em)\n\n");

    for (idx, q) in req.questions.iter().enumerate() {
        let num = idx + 1;
        let kind_label = question_type_label(&q.r#type);
        let _ = writeln!(
            out,
            "#block(breakable: false, below: 1em)[\n  *{num}. 【{kind_label}】* {}",
            render_rich_typst_with_media(&q.content, available_media)
        );
        let options = parse_options(q);
        if !options.is_empty() {
            out.push_str("  #v(0.3em)\n");
            for opt in &options {
                let _ = writeln!(
                    out,
                    "  #h(1.2em) *{}*. {} \\",
                    escape_typst(&opt.id),
                    render_rich_typst_with_media(&opt.text, available_media)
                );
            }
        }
        if spec.include_notes_box {
            out.push_str("  #v(0.4em)\n  #rect(width: 100%, height: 22mm, stroke: 0.5pt + luma(190), radius: 3pt)[#text(size: 8.5pt, fill: luma(140))[订正与复盘笔记：]]\n");
        }
        if matches!(req.answer_mode, TypesetAnswerMode::InlineRedAnalysis) {
            let _ = writeln!(
                out,
                "  #v(0.3em)\n  #text(fill: rgb(\"#dc2626\"), weight: \"bold\")[【参考答案】{}]",
                render_rich_typst_with_media(&q.answer, available_media)
            );
            if let Some(analysis) = q.analysis.as_deref().filter(|s| !s.trim().is_empty()) {
                let _ = writeln!(
                    out,
                    "  \\\n  #text(fill: rgb(\"#b91c1c\"))[【解析】{}]",
                    render_rich_typst_with_media(analysis.trim(), available_media)
                );
            }
        }
        out.push_str("]\n\n");
    }

    if matches!(req.answer_mode, TypesetAnswerMode::WithAnswers) && !req.questions.is_empty() {
        out.push_str("#pagebreak()\n#align(center)[#text(size: 14pt, weight: \"bold\")[参考答案与解析]]\n#v(0.6em)\n");
        for (idx, q) in req.questions.iter().enumerate() {
            let num = idx + 1;
            let _ = write!(
                out,
                "*{num}.* {}",
                render_rich_typst_with_media(&q.answer, available_media)
            );
            if let Some(analysis) = q.analysis.as_deref().filter(|s| !s.trim().is_empty()) {
                let _ = write!(
                    out,
                    " — {}",
                    render_rich_typst_with_media(analysis.trim(), available_media)
                );
            }
            out.push_str("\n\n");
        }
    }

    out
}

pub fn render_typst_source(req: &TypesetRequest) -> String {
    let available: HashSet<String> = collect_available_media_bytes(req).into_keys().collect();
    let media_opt = (!available.is_empty()).then_some(&available);
    render_typst_source_with_media(req, media_opt)
}

// ── 2. 出版级 `@page` HTML 打印稿生成器 ──────────────────────────────────────

pub fn render_print_html(req: &TypesetRequest) -> String {
    let title = req.title.trim();
    let display_title = if title.is_empty() {
        "QuestPilot 试卷"
    } else {
        title
    };
    let spec = template_spec(req.template);
    let (page_rule, body_class) = (spec.html_page_css, spec.body_class);

    let mut out = String::with_capacity(8192);
    let _ = write!(
        out,
        r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>{title_esc}</title>
  <style>
    @page {{ {page_rule} }}
    * {{ box-sizing: border-box; }}
    body {{
      font-family: "Noto Serif SC", "Songti SC", "SimSun", Georgia, serif;
      color: #0f172a;
      background: #ffffff;
      margin: 0;
      padding: 20px 28px;
      line-height: 1.7;
      font-size: 14px;
    }}
    .sheet {{ display: flex; gap: 18px; }}
    .sealing-line {{
      width: 44px;
      flex-shrink: 0;
      border-right: 1.5px dashed #94a3b8;
      padding-right: 10px;
      display: flex;
      flex-direction: column;
      justify-content: space-between;
      align-items: center;
      color: #64748b;
      font-size: 11px;
      writing-mode: vertical-rl;
      letter-spacing: 3px;
    }}
    .content {{ flex: 1; min-width: 0; }}
    .paper-header {{ text-align: center; margin-bottom: 18px; border-bottom: 2px solid #1e293b; padding-bottom: 12px; }}
    .paper-title {{ font-size: 22px; font-weight: 700; margin: 0 0 6px; }}
    .paper-subtitle {{ font-size: 13px; color: #475569; margin: 0; }}
    .meta-bar {{ display: flex; justify-content: space-around; margin-top: 10px; font-size: 12px; color: #334155; }}
    .tpl-b4 .questions {{ column-count: 2; column-gap: 28px; column-rule: 1px dashed #cbd5e1; }}
    .question-item {{ break-inside: avoid; margin-bottom: 16px; padding-bottom: 10px; border-bottom: 1px solid #f1f5f9; }}
    .stem {{ margin: 0 0 6px; }}
    .q-img {{ display: block; max-width: 78%; max-height: 240px; margin: 6px 0; border-radius: 4px; object-fit: contain; }}
    .q-img-missing {{ display: inline-block; font-size: 12px; color: #64748b; }}
    .q-badge {{ display: inline-block; font-size: 11px; font-weight: 600; color: #1d4ed8; background: #eff6ff; padding: 1px 6px; border-radius: 4px; margin-right: 6px; }}
    .options {{ list-style: none; padding-left: 20px; margin: 6px 0; }}
    .options li {{ margin-bottom: 3px; }}
    .note-box {{ margin-top: 8px; height: 64px; border: 1px dashed #94a3b8; border-radius: 6px; padding: 6px 10px; font-size: 11px; color: #94a3b8; }}
    .inline-red {{ margin-top: 8px; padding: 8px 12px; background: #fef2f2; border-left: 3px solid #dc2626; color: #b91c1c; font-size: 13px; }}
    .answer-section {{ page-break-before: always; margin-top: 28px; padding-top: 16px; border-top: 2px solid #0f172a; }}
    .answer-section h2 {{ text-align: center; font-size: 18px; margin: 0 0 14px; }}
    .answer-item {{ margin-bottom: 8px; font-size: 13px; }}
    @media print {{ body {{ padding: 0; }} .no-print {{ display: none; }} }}
  </style>
</head>
<body class="{body_class}">
  <div class="sheet">
"#,
        title_esc = escape_html(display_title),
        page_rule = page_rule,
        body_class = body_class,
    );

    if req.show_sealing_line {
        out.push_str(
            "    <aside class=\"sealing-line\"><span>密封线内不要答题</span><span>姓名：________ 班级：________ 考号：________</span></aside>\n",
        );
    }

    out.push_str("    <main class=\"content\">\n      <header class=\"paper-header\">\n");
    let _ = writeln!(
        out,
        "        <h1 class=\"paper-title\">{}</h1>",
        escape_html(display_title)
    );
    if let Some(sub) = req.subtitle.as_deref().filter(|s| !s.trim().is_empty()) {
        let _ = writeln!(
            out,
            "        <p class=\"paper-subtitle\">{}</p>",
            escape_html(sub.trim())
        );
    }
    let _ = writeln!(
        out,
        "        <div class=\"meta-bar\"><span>共 {} 题</span><span>姓名：__________</span><span>日期：__________</span><span>得分：______</span></div>",
        req.questions.len()
    );
    out.push_str("      </header>\n      <section class=\"questions\">\n");

    let media_dir = req.media_dir.as_deref();
    for (idx, q) in req.questions.iter().enumerate() {
        let num = idx + 1;
        let kind_label = question_type_label(&q.r#type);
        out.push_str("        <article class=\"question-item\">\n");
        let _ = writeln!(
            out,
            "          <p class=\"stem\"><strong>{num}.</strong> <span class=\"q-badge\">{kind_label}</span>{}</p>",
            render_rich_html_with_media(&q.content, media_dir)
        );
        let options = parse_options(q);
        if !options.is_empty() {
            out.push_str("          <ul class=\"options\">\n");
            for opt in &options {
                let _ = writeln!(
                    out,
                    "            <li><strong>{}.</strong> {}</li>",
                    escape_html(&opt.id),
                    render_rich_html_with_media(&opt.text, media_dir)
                );
            }
            out.push_str("          </ul>\n");
        }
        if spec.include_notes_box {
            out.push_str("          <div class=\"note-box\">订正思路 / 错因归纳：</div>\n");
        }
        if matches!(req.answer_mode, TypesetAnswerMode::InlineRedAnalysis) {
            let _ = write!(
                out,
                "          <div class=\"inline-red\"><strong>【参考答案】</strong>{}",
                render_rich_html_with_media(&q.answer, media_dir)
            );
            if let Some(analysis) = q.analysis.as_deref().filter(|s| !s.trim().is_empty()) {
                let _ = write!(
                    out,
                    "<br/><strong>【解析】</strong>{}",
                    render_rich_html_with_media(analysis.trim(), media_dir)
                );
            }
            out.push_str("</div>\n");
        }
        out.push_str("        </article>\n");
    }

    out.push_str("      </section>\n");

    if matches!(req.answer_mode, TypesetAnswerMode::WithAnswers) && !req.questions.is_empty() {
        out.push_str("      <section class=\"answer-section\">\n        <h2>参考答案与解析</h2>\n");
        for (idx, q) in req.questions.iter().enumerate() {
            let num = idx + 1;
            let _ = write!(
                out,
                "        <div class=\"answer-item\"><strong>{num}.</strong> {}",
                render_rich_html_with_media(&q.answer, media_dir)
            );
            if let Some(analysis) = q.analysis.as_deref().filter(|s| !s.trim().is_empty()) {
                let _ = write!(
                    out,
                    " &mdash; {}",
                    render_rich_html_with_media(analysis.trim(), media_dir)
                );
            }
            out.push_str("</div>\n");
        }
        out.push_str("      </section>\n");
    }

    out.push_str("    </main>\n  </div>\n</body>\n</html>\n");
    out
}

// ── 3. 纯 Rust 离线多页 `%PDF-1.4` 矢量排版渲染器（支持 CJK UniGB-UCS2-H） ────

#[derive(Clone, Copy)]
struct PdfColor(f32, f32, f32);

struct PdfLine {
    text: String,
    font_size: f32,
    color: PdfColor,
    indent: f32,
    spacing_after: f32,
}

fn encode_utf16be_hex(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 4 + 2);
    out.push('<');
    for unit in text.encode_utf16() {
        let _ = write!(out, "{unit:04X}");
    }
    out.push('>');
    out
}

fn wrap_text_for_width(text: &str, max_units: usize) -> Vec<String> {
    let limit = max_units.max(12);
    let mut lines = Vec::new();
    for raw_para in text.split('\n') {
        let mut current = String::new();
        let mut width = 0_usize;
        for ch in raw_para.chars() {
            let w = if ch.is_ascii() { 1 } else { 2 };
            if width + w > limit && !current.is_empty() {
                lines.push(std::mem::take(&mut current));
                width = 0;
            }
            current.push(ch);
            width += w;
        }
        if !current.is_empty() || lines.is_empty() {
            lines.push(current);
        }
    }
    lines
}

/// 生成合法的多页 `%PDF-1.4` 文档字节流（支持中英文 UTF-16BE、装订线、B4 双栏与红字解析）。
pub fn render_pdf_bytes(req: &TypesetRequest) -> Vec<u8> {
    let spec = template_spec(req.template);
    let (page_w, page_h, columns) = (spec.page_w, spec.page_h, spec.columns);
    let left_margin = if req.show_sealing_line {
        spec.left_margin_with_sealing
    } else {
        spec.left_margin
    };
    let right_margin = 44.0_f32;
    let top_margin = 54.0_f32;
    let bottom_margin = 50.0_f32;
    let col_gap = 28.0_f32;
    let usable_w = page_w - left_margin - right_margin;
    let col_w = if columns == 2 {
        (usable_w - col_gap) / 2.0
    } else {
        usable_w
    };
    let approx_units_per_line = (col_w / 5.6).floor() as usize;

    let ink_dark = PdfColor(0.08, 0.11, 0.16);
    let ink_muted = PdfColor(0.38, 0.44, 0.52);
    let ink_red = PdfColor(0.76, 0.12, 0.12);

    let title = req.title.trim();
    let display_title = if title.is_empty() {
        "QuestPilot 试卷"
    } else {
        title
    };

    let mut lines: Vec<PdfLine> = Vec::new();
    lines.push(PdfLine {
        text: display_title.to_string(),
        font_size: 16.0,
        color: ink_dark,
        indent: 0.0,
        spacing_after: 8.0,
    });
    if let Some(sub) = req.subtitle.as_deref().filter(|s| !s.trim().is_empty()) {
        lines.push(PdfLine {
            text: sub.trim().to_string(),
            font_size: 10.0,
            color: ink_muted,
            indent: 0.0,
            spacing_after: 8.0,
        });
    }
    lines.push(PdfLine {
        text: format!(
            "共 {} 题   姓名：__________   日期：__________   得分：______",
            req.questions.len()
        ),
        font_size: 9.5,
        color: ink_muted,
        indent: 0.0,
        spacing_after: 14.0,
    });

    for (idx, q) in req.questions.iter().enumerate() {
        let header = format!(
            "{}. 【{}】{}",
            idx + 1,
            question_type_label(&q.r#type),
            strip_media_tokens(&q.content)
        );
        for wrapped in wrap_text_for_width(&header, approx_units_per_line) {
            lines.push(PdfLine {
                text: wrapped,
                font_size: 10.5,
                color: ink_dark,
                indent: 0.0,
                spacing_after: 4.0,
            });
        }

        for opt in parse_options(q) {
            let opt_text = format!("{}. {}", opt.id, opt.text);
            for wrapped in wrap_text_for_width(&opt_text, approx_units_per_line.saturating_sub(4)) {
                lines.push(PdfLine {
                    text: wrapped,
                    font_size: 10.0,
                    color: ink_dark,
                    indent: 14.0,
                    spacing_after: 3.0,
                });
            }
        }

        if spec.include_notes_box {
            lines.push(PdfLine {
                text: "订正与复盘笔记：________________________________________________".into(),
                font_size: 9.0,
                color: ink_muted,
                indent: 10.0,
                spacing_after: 14.0,
            });
        }

        if matches!(req.answer_mode, TypesetAnswerMode::InlineRedAnalysis) {
            let ans_line = format!("【参考答案】{}", q.answer);
            for wrapped in wrap_text_for_width(&ans_line, approx_units_per_line.saturating_sub(2)) {
                lines.push(PdfLine {
                    text: wrapped,
                    font_size: 9.5,
                    color: ink_red,
                    indent: 10.0,
                    spacing_after: 3.0,
                });
            }
            if let Some(analysis) = q.analysis.as_deref().filter(|s| !s.trim().is_empty()) {
                let text = format!("【解析】{}", analysis.trim());
                for wrapped in wrap_text_for_width(&text, approx_units_per_line.saturating_sub(2)) {
                    lines.push(PdfLine {
                        text: wrapped,
                        font_size: 9.0,
                        color: ink_red,
                        indent: 10.0,
                        spacing_after: 3.0,
                    });
                }
            }
        }

        lines.push(PdfLine {
            text: String::new(),
            font_size: 6.0,
            color: ink_dark,
            indent: 0.0,
            spacing_after: 6.0,
        });
    }

    if matches!(req.answer_mode, TypesetAnswerMode::WithAnswers) && !req.questions.is_empty() {
        lines.push(PdfLine {
            text: "——— 参考答案与解析 ———".into(),
            font_size: 13.0,
            color: ink_dark,
            indent: 0.0,
            spacing_after: 10.0,
        });
        for (idx, q) in req.questions.iter().enumerate() {
            let mut row = format!("{}. {}", idx + 1, q.answer);
            if let Some(analysis) = q.analysis.as_deref().filter(|s| !s.trim().is_empty()) {
                row.push_str(" — ");
                row.push_str(analysis.trim());
            }
            for wrapped in wrap_text_for_width(&row, approx_units_per_line) {
                lines.push(PdfLine {
                    text: wrapped,
                    font_size: 9.5,
                    color: ink_dark,
                    indent: 0.0,
                    spacing_after: 4.0,
                });
            }
        }
    }

    // 分页与分栏排版：每页构造一个内容流
    let mut page_streams: Vec<String> = Vec::new();
    let mut current_stream = String::new();
    let mut col_idx = 0_usize;
    let mut cursor_y = page_h - top_margin;

    let init_page_decor = |stream: &mut String| {
        if req.show_sealing_line {
            let line_x = left_margin - 14.0;
            let _ = writeln!(
                stream,
                "q 0.55 0.60 0.68 RG [4 4] 0 d 0.8 w {line_x:.1} {bottom_margin:.1} m {line_x:.1} {:.1} l S Q",
                page_h - bottom_margin
            );
        }
        if columns == 2 {
            let mid_x = left_margin + col_w + col_gap / 2.0;
            let _ = writeln!(
                stream,
                "q 0.78 0.82 0.88 RG [3 3] 0 d 0.6 w {mid_x:.1} {bottom_margin:.1} m {mid_x:.1} {:.1} l S Q",
                page_h - top_margin
            );
        }
    };

    init_page_decor(&mut current_stream);

    for line in &lines {
        let needed = line.font_size + line.spacing_after;
        if cursor_y - needed < bottom_margin {
            if col_idx + 1 < columns {
                col_idx += 1;
                cursor_y = page_h - top_margin;
            } else {
                page_streams.push(std::mem::take(&mut current_stream));
                init_page_decor(&mut current_stream);
                col_idx = 0;
                cursor_y = page_h - top_margin;
            }
        }

        cursor_y -= line.font_size;
        if !line.text.is_empty() {
            let x = left_margin + (col_idx as f32) * (col_w + col_gap) + line.indent;
            let PdfColor(r, g, b) = line.color;
            let hex = encode_utf16be_hex(&line.text);
            let _ = writeln!(
                current_stream,
                "BT /F1 {:.1} Tf {r:.3} {g:.3} {b:.3} rg 1 0 0 1 {x:.1} {cursor_y:.1} Tm {hex} Tj ET",
                line.font_size
            );
        }
        cursor_y -= line.spacing_after;
    }

    if !current_stream.is_empty() || page_streams.is_empty() {
        page_streams.push(current_stream);
    }

    // 写入页码
    let total_pages = page_streams.len();
    for (idx, stream) in page_streams.iter_mut().enumerate() {
        let footer = encode_utf16be_hex(&format!("第 {} / {} 页", idx + 1, total_pages));
        let cx = page_w / 2.0 - 24.0;
        let _ = writeln!(
            stream,
            "BT /F1 8.5 Tf 0.45 0.50 0.58 rg 1 0 0 1 {cx:.1} 24.0 Tm {footer} Tj ET"
        );
    }

    assemble_pdf_document(page_w, page_h, &page_streams)
}

fn assemble_pdf_document(page_w: f32, page_h: f32, page_streams: &[String]) -> Vec<u8> {
    // 固定对象编号：
    // 1 = Catalog, 2 = Pages, 3 = Type0 CJK Font, 4 = CIDFont, 5 = FontDescriptor
    // 之后每页占 2 个对象：(Page obj, Content stream obj)
    let mut objects: Vec<String> = Vec::with_capacity(5 + page_streams.len() * 2);

    let mut kid_refs = String::new();
    for idx in 0..page_streams.len() {
        let page_obj_id = 6 + idx * 2;
        let _ = write!(kid_refs, "{page_obj_id} 0 R ");
    }

    objects.push("<< /Type /Catalog /Pages 2 0 R >>".into());
    objects.push(format!(
        "<< /Type /Pages /Kids [ {kid_refs}] /Count {} >>",
        page_streams.len()
    ));
    objects.push(
        "<< /Type /Font /Subtype /Type0 /BaseFont /STSong-Light /Encoding /UniGB-UCS2-H /DescendantFonts [4 0 R] >>"
            .into(),
    );
    objects.push(
        "<< /Type /Font /Subtype /CIDFontType0 /BaseFont /STSong-Light /CIDSystemInfo << /Registry (Adobe) /Ordering (GB1) /Supplement 2 >> /FontDescriptor 5 0 R /DW 1000 >>"
            .into(),
    );
    objects.push(
        "<< /Type /FontDescriptor /FontName /STSong-Light /Flags 4 /FontBBox [-250 -250 1000 1000] /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>"
            .into(),
    );

    for (idx, stream) in page_streams.iter().enumerate() {
        let content_obj_id = 6 + idx * 2 + 1;
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_w:.1} {page_h:.1}] /Resources << /Font << /F1 3 0 R >> >> /Contents {content_obj_id} 0 R >>"
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{stream}endstream",
            stream.len()
        ));
    }

    let mut pdf = Vec::<u8>::with_capacity(8192);
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut offsets: Vec<usize> = Vec::with_capacity(objects.len() + 1);
    offsets.push(0);
    for (i, body) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        let obj_id = i + 1;
        let _ = write!(pdf_writer(&mut pdf), "{obj_id} 0 obj\n{body}\nendobj\n");
    }

    let xref_offset = pdf.len();
    let _ = writeln!(pdf_writer(&mut pdf), "xref");
    let _ = writeln!(pdf_writer(&mut pdf), "0 {}", objects.len() + 1);
    pdf.extend_from_slice(b"0000000000 65535 f \n");
    for offset in offsets.iter().skip(1) {
        let _ = writeln!(pdf_writer(&mut pdf), "{offset:010} 00000 n ");
    }
    let _ = write!(
        pdf_writer(&mut pdf),
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
        objects.len() + 1
    );
    pdf
}

struct VecWriter<'a>(&'a mut Vec<u8>);

impl std::fmt::Write for VecWriter<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.extend_from_slice(s.as_bytes());
        Ok(())
    }
}

fn pdf_writer(buf: &mut Vec<u8>) -> VecWriter<'_> {
    VecWriter(buf)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn sample_questions(count: usize) -> Vec<Question> {
        (1..=count)
            .map(|i| Question {
                id: i as i64,
                bank_id: 1,
                r#type: "single".into(),
                content: format!(
                    "第 {i} 题：以下关于 TCP 三次握手建立连接的描述，哪一项是正确的？"
                ),
                options: Some(json!([
                    { "id": "A", "text": "客户端首先发送 SYN 报文段" },
                    { "id": "B", "text": "服务端首先发送 FIN 报文段" },
                    { "id": "C", "text": "三次握手无需确认号" },
                    { "id": "D", "text": "仅需两次即可防止历史连接" }
                ])),
                answer: "A".into(),
                analysis: Some(
                    "三次握手由客户端发起 SYN，服务端回复 SYN+ACK，客户端回复 ACK。".into(),
                ),
                created_at: "2026-01-01 00:00:00".into(),
                updated_at: "2026-01-01 00:00:00".into(),
            })
            .collect()
    }

    #[test]
    fn typst_and_html_cover_all_three_templates_and_answer_modes() {
        for template in [
            TypesetTemplate::A4Standard,
            TypesetTemplate::B4TwoColumn,
            TypesetTemplate::WrongBookSheet,
        ] {
            for answer_mode in [
                TypesetAnswerMode::QuestionsOnly,
                TypesetAnswerMode::WithAnswers,
                TypesetAnswerMode::InlineRedAnalysis,
            ] {
                let req = TypesetRequest {
                    title: "2026 计算机网络模拟卷".into(),
                    subtitle: Some("闭卷 120 分钟".into()),
                    template,
                    answer_mode,
                    show_sealing_line: true,
                    questions: sample_questions(3),
                    media_dir: None,
                };

                let typ = render_typst_source(&req);
                assert!(typ.contains("2026 计算机网络模拟卷"));
                if matches!(template, TypesetTemplate::B4TwoColumn) {
                    assert!(typ.contains("columns: 2"));
                }
                if matches!(answer_mode, TypesetAnswerMode::InlineRedAnalysis) {
                    assert!(typ.contains("#dc2626"));
                }

                let html = render_print_html(&req);
                assert!(html.contains("<!DOCTYPE html>"));
                assert!(html.contains("@page"));
                assert!(html.contains("密封线内不要答题"));
                if matches!(answer_mode, TypesetAnswerMode::WithAnswers) {
                    assert!(html.contains("参考答案与解析"));
                }
            }
        }
    }

    #[test]
    fn pdf_renderer_produces_valid_multipage_pdf_structure() {
        let req = TypesetRequest {
            title: "高数期末模拟测试卷（B4 双栏）".into(),
            subtitle: Some("含红字解析".into()),
            template: TypesetTemplate::B4TwoColumn,
            answer_mode: TypesetAnswerMode::InlineRedAnalysis,
            show_sealing_line: true,
            questions: sample_questions(24),
            media_dir: None,
        };
        let bytes = render_pdf_bytes(&req);
        assert!(bytes.starts_with(b"%PDF-1.4\n"));
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("/Type /Catalog"));
        assert!(text.contains("/MediaBox [0 0 1032.0 728.0]"));
        assert!(text.contains("/Encoding /UniGB-UCS2-H"));
        assert!(text.contains("xref"));
        assert!(text.ends_with("%%EOF\n"));
        assert!(
            text.contains("/Count 2") || text.contains("/Count 3") || text.contains("/Count 4")
        );
    }

    #[test]
    fn html_renderer_escapes_script_tags_safely() {
        let mut qs = sample_questions(1);
        qs[0].content = "<script>alert('xss')</script> 题目正文".into();
        let req = TypesetRequest {
            title: "<b>安全测试</b>".into(),
            subtitle: None,
            template: TypesetTemplate::A4Standard,
            answer_mode: TypesetAnswerMode::QuestionsOnly,
            show_sealing_line: false,
            questions: qs,
            media_dir: None,
        };
        let html = render_print_html(&req);
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;alert(&#39;xss&#39;)&lt;/script&gt;"));
    }

    #[test]
    fn html_renderer_inlines_qp_media_images_when_present() {
        let dir = tempfile::TempDir::new().unwrap();
        let filename = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef.png";
        let tiny_png = base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            "iVBORw0KGgoAAAANSUhEUgAAAAQAAAAECAIAAAAmkwkpAAAADklEQVR4nGOoQAIMxHEASVIWgdx3xewAAAAASUVORK5CYII=",
        )
        .unwrap();
        std::fs::write(dir.path().join(filename), tiny_png).unwrap();
        let mut qs = sample_questions(1);
        qs[0].content = format!("如图所示：![滤波示意图](qp-media://{filename})");
        let req = TypesetRequest {
            title: "带图试卷测试".into(),
            subtitle: None,
            template: TypesetTemplate::A4Standard,
            answer_mode: TypesetAnswerMode::QuestionsOnly,
            show_sealing_line: false,
            questions: qs,
            media_dir: Some(dir.path().to_path_buf()),
        };
        let html = render_print_html(&req);
        assert!(html.contains("<img class=\"q-img\" src=\"data:image/png;base64,"));
        assert!(html.contains("alt=\"滤波示意图\""));
    }
}
