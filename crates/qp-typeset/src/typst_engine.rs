//! 嵌入式 Typst 0.15 离线排版编译器（Feature `embedded-typst`）。
//!
//! 设计要点：
//! 1. **严格文件访问沙箱**：`SandboxedTypstWorld` 仅暴露内存中的 `main.typ`，任何外部文件
//!    读取（`#read` / `#image` / `#include` / `#import` / `@preview/...`）均直接返回
//!    [`FileError::AccessDenied`]，阻断恶意题干利用 Typst 标记读取宿主磁盘；
//! 2. **混合字体策略**：进程级 `OnceLock` 缓存 `typst-kit` 内置拉丁/数学字体（`New Computer Modern Math`、
//!    `Libertinus Serif` 与 `DejaVu Sans Mono`）及 Windows 系统 CJK 字体（`Noto Serif SC` /
//!    `SimSun` / `Microsoft YaHei`），零 20MB+ 中文字体打包膨胀；
//! 3. **合规声明**：内置字体与编译器遵循 Apache-2.0 / SIL OFL 1.1，见仓库根目录 `THIRD_PARTY_NOTICES.md`。

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::Instant;

use chrono::{Datelike, FixedOffset, Timelike, Utc};
use qp_domain::is_valid_media_filename;
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration, Smart};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World, WorldExt};
use typst_kit::fonts::FontStore;
use typst_layout::PagedDocument;
use typst_pdf::PdfOptions;

use crate::{TypesetRequest, collect_available_media_bytes, render_typst_source_with_media};

struct SharedTypstEnv {
    library: LazyHash<Library>,
    fonts: FontStore,
    font_init_ms: f64,
    font_face_count: usize,
}

static SHARED_ENV: OnceLock<SharedTypstEnv> = OnceLock::new();

fn shared_env() -> &'static SharedTypstEnv {
    SHARED_ENV.get_or_init(|| {
        let started = Instant::now();
        let mut fonts = FontStore::new();
        let mut count = 0usize;

        for entry in typst_kit::fonts::embedded() {
            fonts.push(entry);
            count += 1;
        }
        for entry in typst_kit::fonts::system() {
            fonts.push(entry);
            count += 1;
        }

        let font_init_ms = (started.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;
        SharedTypstEnv {
            library: LazyHash::new(Library::default()),
            fonts,
            font_init_ms,
            font_face_count: count,
        }
    })
}

/// 严格隔离的内存沙箱 Typst World：仅允许读取虚拟主文件 `main.typ` 以及显式预加载的合法题目图片 `media/<sha256>.<ext>`。
pub struct SandboxedTypstWorld {
    env: &'static SharedTypstEnv,
    main_id: FileId,
    main_source: Source,
    main_bytes: Bytes,
    allowed_media: HashMap<FileId, Bytes>,
}

impl SandboxedTypstWorld {
    pub fn new(source_text: String) -> Self {
        Self::new_with_media(source_text, HashMap::new())
    }

    pub fn new_with_media(source_text: String, media_files: HashMap<String, Vec<u8>>) -> Self {
        let vpath = VirtualPath::new("main.typ").expect("valid virtual path");
        let main_id = FileId::new(RootedPath::new(VirtualRoot::Project, vpath));
        let main_bytes = Bytes::from_string(source_text.clone());
        let main_source = Source::new(main_id, source_text);

        let mut allowed_media = HashMap::with_capacity(media_files.len());
        for (filename, bytes) in media_files {
            if !is_valid_media_filename(&filename) {
                continue;
            }
            if let Ok(vp) = VirtualPath::new(format!("media/{filename}")) {
                let fid = FileId::new(RootedPath::new(VirtualRoot::Project, vp));
                allowed_media.insert(fid, Bytes::new(bytes));
            }
        }

        Self {
            env: shared_env(),
            main_id,
            main_source,
            main_bytes,
            allowed_media,
        }
    }
}

impl World for SandboxedTypstWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.env.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        self.env.fonts.book()
    }

    fn main(&self) -> FileId {
        self.main_id
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main_id {
            Ok(self.main_source.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if id == self.main_id {
            Ok(self.main_bytes.clone())
        } else if let Some(bytes) = self.allowed_media.get(&id) {
            Ok(bytes.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.env.fonts.font(index)
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        let now_utc = Utc::now();
        let dt = match offset {
            Some(dur) => {
                let secs = dur.seconds().clamp(-86_399.0, 86_399.0) as i32;
                let tz = FixedOffset::east_opt(secs)?;
                now_utc.with_timezone(&tz)
            }
            None => {
                let tz = FixedOffset::east_opt(8 * 3600)?;
                now_utc.with_timezone(&tz)
            }
        };
        Datetime::from_ymd_hms(
            dt.year(),
            dt.month().try_into().ok()?,
            dt.day().try_into().ok()?,
            dt.hour().try_into().ok()?,
            dt.minute().try_into().ok()?,
            dt.second().try_into().ok()?,
        )
    }
}

#[derive(Debug, Clone)]
pub struct TypstPdfReport {
    pub pdf_bytes: Vec<u8>,
    pub page_count: usize,
    pub font_init_ms: f64,
    pub loaded_font_faces: usize,
    pub compile_ms: f64,
    pub pdf_export_ms: f64,
    pub warnings: Vec<String>,
}

/// 在沙箱中将 Typst 源码直接编译并导出为出版级 PDF 字节流。
pub fn compile_typst_source_to_pdf(source: &str) -> Result<TypstPdfReport, String> {
    compile_typst_source_with_media(source, HashMap::new())
}

fn compile_typst_source_with_media(
    source: &str,
    media_files: HashMap<String, Vec<u8>>,
) -> Result<TypstPdfReport, String> {
    let world = SandboxedTypstWorld::new_with_media(source.to_string(), media_files);
    let font_init_ms = world.env.font_init_ms;
    let loaded_font_faces = world.env.font_face_count;

    let compile_start = Instant::now();
    let warned = typst::compile::<PagedDocument>(&world);
    let compile_ms = (compile_start.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;

    let warnings: Vec<String> = warned
        .warnings
        .iter()
        .map(|w| w.message.to_string())
        .collect();

    let document = warned.output.map_err(|errors| {
        let details: Vec<String> = errors
            .iter()
            .map(|e| {
                let loc = world
                    .range(e.span)
                    .and_then(|r| world.main_source.lines().byte_to_line(r.start))
                    .map(|line| format!("L{}: ", line + 1))
                    .unwrap_or_default();
                format!("{loc}{}", e.message)
            })
            .collect();
        format!("Typst 编译失败: {}", details.join("; "))
    })?;
    let page_count = document.pages().len();

    let export_start = Instant::now();
    let options = PdfOptions {
        creator: Smart::Custom(Some(
            "QuestPilot Offline Typeset Engine (Typst 0.15)".into(),
        )),
        ..PdfOptions::default()
    };
    let pdf_bytes = typst_pdf::pdf(&document, &options).map_err(|errors| {
        let details: Vec<String> = errors.iter().map(|e| e.message.to_string()).collect();
        format!("Typst PDF 导出失败: {}", details.join("; "))
    })?;
    let pdf_export_ms = (export_start.elapsed().as_secs_f64() * 1000.0 * 100.0).round() / 100.0;

    Ok(TypstPdfReport {
        pdf_bytes,
        page_count,
        font_init_ms,
        loaded_font_faces,
        compile_ms,
        pdf_export_ms,
        warnings,
    })
}

/// 将 [`TypesetRequest`] 经 Typst 源码生成 + 沙箱编译导出为出版级 PDF。
pub fn render_typst_pdf(req: &TypesetRequest) -> Result<TypstPdfReport, String> {
    let media_map = collect_available_media_bytes(req);
    let available: HashSet<String> = media_map.keys().cloned().collect();
    let media_opt = (!available.is_empty()).then_some(&available);
    let source = render_typst_source_with_media(req, media_opt);
    compile_typst_source_with_media(&source, media_map)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{TypesetAnswerMode, TypesetTemplate};
    use qp_domain::Question;

    #[test]
    fn sandbox_rejects_external_file_reads_and_imports() {
        for malicious in [
            r#"#read("C:/Windows/win.ini")"#,
            r#"#read("/etc/passwd")"#,
            r#"#include "secret.typ""#,
            r#"#import "@preview/mitex:0.2.4": *"#,
        ] {
            let err = compile_typst_source_to_pdf(malicious)
                .expect_err(&format!("expected sandbox denial for: {malicious}"));
            assert!(
                err.contains("access denied")
                    || err.contains("Typst 编译失败")
                    || err.contains("denied"),
                "unexpected error for {malicious}: {err}"
            );
        }
    }

    #[test]
    fn compiles_chinese_math_and_table_exam_to_valid_pdf() {
        let req = TypesetRequest {
            title: "2026 高等数学与算法综合试卷".into(),
            subtitle: Some("闭卷 120 分钟 · 含 LaTeX 公式与表格验证".into()),
            template: TypesetTemplate::A4Standard,
            answer_mode: TypesetAnswerMode::InlineRedAnalysis,
            show_sealing_line: true,
            questions: vec![
                Question {
                    id: 1,
                    bank_id: 1,
                    r#type: "single".into(),
                    content: "求定积分 $\\int_0^1 x^2 \\, dx$ 与二次求根公式：\n$$x = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}$$".into(),
                    options: Some(json!([
                        { "id": "A", "text": "$\\frac{1}{3}$" },
                        { "id": "B", "text": "$\\frac{1}{2}$" },
                        { "id": "C", "text": "$1$" },
                        { "id": "D", "text": "$2$" }
                    ])),
                    answer: "A".into(),
                    analysis: Some("原函数为 $\\frac{1}{3}x^3$，代入上下限 $[0, 1]$ 得 $\\frac{1}{3}$。".into()),
                    created_at: "2026-12-13 00:00:00".into(),
                    updated_at: "2026-12-13 00:00:00".into(),
                },
                Question {
                    id: 2,
                    bank_id: 1,
                    r#type: "short".into(),
                    content: "比较下列两种排序算法的时间复杂度与稳定性：\n| 算法 | 平均复杂度 | 稳定性 |\n| --- | --- | --- |\n| **快速排序** | $O(n \\log n)$ | 不稳定 |\n| **归并排序** | $O(n \\log n)$ | 稳定 |".into(),
                    options: None,
                    answer: "两者平均复杂度同为 $O(n \\log n)$，归并排序满足稳定性。".into(),
                    analysis: Some("由主定理 $T(n)=2T(n/2)+O(n)$ 推导。".into()),
                    created_at: "2026-12-13 00:00:00".into(),
                    updated_at: "2026-12-13 00:00:00".into(),
                },
            ],
            media_dir: None,
        };

        let report = render_typst_pdf(&req).expect("Typst should compile real exam cleanly");
        assert!(report.pdf_bytes.starts_with(b"%PDF-1."));
        assert!(report.page_count >= 1);
        assert!(report.pdf_bytes.len() > 4096);
    }

    #[test]
    fn compiles_exam_with_preloaded_qp_media_image_while_keeping_sandbox_sealed() {
        let dir = tempfile::TempDir::new().unwrap();
        let filename = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789.png";
        let tiny_png = base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            "iVBORw0KGgoAAAANSUhEUgAAAAQAAAAECAIAAAAmkwkpAAAADklEQVR4nGOoQAIMxHEASVIWgdx3xewAAAAASUVORK5CYII=",
        )
        .unwrap();
        std::fs::write(dir.path().join(filename), tiny_png).unwrap();

        let req = TypesetRequest {
            title: "计算机视觉带图试卷".into(),
            subtitle: None,
            template: TypesetTemplate::A4Standard,
            answer_mode: TypesetAnswerMode::QuestionsOnly,
            show_sealing_line: false,
            questions: vec![Question {
                id: 1,
                bank_id: 1,
                r#type: "single".into(),
                content: format!(
                    "如图所示滤波结果对应哪种滤波器？\n![滤波对比图](qp-media://{filename})"
                ),
                options: Some(json!([
                    { "id": "A", "text": "均值滤波" },
                    { "id": "B", "text": "双边滤波" }
                ])),
                answer: "B".into(),
                analysis: None,
                created_at: "2026-12-14 00:00:00".into(),
                updated_at: "2026-12-14 00:00:00".into(),
            }],
            media_dir: Some(dir.path().to_path_buf()),
        };

        let report = render_typst_pdf(&req).expect("Typst should render preloaded qp-media PNG");
        assert!(report.pdf_bytes.starts_with(b"%PDF-1."));
        assert!(report.page_count >= 1);
    }
}
