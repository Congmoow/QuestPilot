//! 多格式题库摄取引擎（`qp-ingest`）。
//!
//! 完整支持：
//! - Word `.docx`（正文段落、标题层级、Word 表格、OMML `<m:oMath>` 公式转 LaTeX 与纯图内嵌提取）及 `.doc`（OLE2/CFB Piece Table / RTF / HTML）；
//! - PDF `.pdf`（基于 `pdf_oxide` 的完整中英文 ToUnicode / CJK 分页 Markdown 提取与扫描件页面图片提取）；
//! - Excel `.xlsx` / `.xlsm` / `.xls` / `.xlsb` / `.ods`（基于 `calamine` 的多工作表解析与 Markdown 表格输出）。

pub mod csv_tools;
pub mod doc;
pub mod docx;
pub mod omml;
pub mod pdf;
pub mod toml_tools;
pub mod xlsx;
pub mod zip_io;

use std::path::Path;

use encoding_rs::{GBK, UTF_16BE, UTF_16LE};
use qp_domain::CreateQuestionInput;
use serde::{Deserialize, Serialize};

pub use csv_tools::{
    CsvParseError, CsvParseResult, export_questions_to_csv, generate_template, parse_csv_content,
};
pub use doc::{extract_doc_bytes, parse_doc_bytes};
pub use docx::{extract_docx_bytes, parse_docx_bytes};
pub use omml::omml_xml_to_latex;
pub use pdf::{extract_pdf_bytes, parse_pdf_bytes};
pub use toml_tools::{TomlParseError, TomlParseResult, parse_toml_content};
pub use xlsx::{extract_spreadsheet_bytes, parse_spreadsheet_bytes, parse_xlsx_bytes};

pub(crate) fn normalize_question_type(value: &str) -> Option<&'static str> {
    match value.trim() {
        "单选题" | "单选" | "single" => Some("single"),
        "多选题" | "多选" | "multiple" => Some("multiple"),
        "判断题" | "判断" | "boolean" => Some("boolean"),
        "填空题" | "填空" | "fill" => Some("fill"),
        "简答题" | "简答" | "short" => Some("short"),
        _ => None,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct IngestParseResult {
    pub source_format: String,
    pub questions: Vec<CreateQuestionInput>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ExtractedDocumentImage {
    pub name: String,
    pub mime_type: String,
    pub data_url: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct DocumentExtractResult {
    pub format: String,
    pub text: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "specta", specta(optional))]
    pub page_count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "specta", specta(optional))]
    pub sheet_count: Option<u32>,
    pub images: Vec<ExtractedDocumentImage>,
    pub warnings: Vec<String>,
}

/// 统一文档格式注册表条目（单源驱动文档提取、题库解析与宿主文件弹窗过滤器）。
#[derive(Debug, Clone, Copy)]
pub struct DocumentFormatSpec {
    pub extension: &'static str,
    pub family: &'static str,
    pub extract: fn(&[u8], &str) -> Result<DocumentExtractResult, String>,
    pub parse: fn(&[u8], &str) -> Result<IngestParseResult, String>,
}

fn extract_docx_adapter(bytes: &[u8], _ext: &str) -> Result<DocumentExtractResult, String> {
    extract_docx_bytes(bytes)
}

fn parse_docx_adapter(bytes: &[u8], _ext: &str) -> Result<IngestParseResult, String> {
    parse_docx_bytes(bytes)
}

fn extract_doc_adapter(bytes: &[u8], _ext: &str) -> Result<DocumentExtractResult, String> {
    extract_doc_bytes(bytes)
}

fn parse_doc_adapter(bytes: &[u8], _ext: &str) -> Result<IngestParseResult, String> {
    parse_doc_bytes(bytes)
}

fn extract_pdf_adapter(bytes: &[u8], _ext: &str) -> Result<DocumentExtractResult, String> {
    extract_pdf_bytes(bytes)
}

fn parse_pdf_adapter(bytes: &[u8], _ext: &str) -> Result<IngestParseResult, String> {
    parse_pdf_bytes(bytes)
}

pub const DOCUMENT_FORMATS: &[DocumentFormatSpec] = &[
    DocumentFormatSpec {
        extension: "docx",
        family: "word",
        extract: extract_docx_adapter,
        parse: parse_docx_adapter,
    },
    DocumentFormatSpec {
        extension: "doc",
        family: "word",
        extract: extract_doc_adapter,
        parse: parse_doc_adapter,
    },
    DocumentFormatSpec {
        extension: "pdf",
        family: "pdf",
        extract: extract_pdf_adapter,
        parse: parse_pdf_adapter,
    },
    DocumentFormatSpec {
        extension: "xlsx",
        family: "spreadsheet",
        extract: extract_spreadsheet_bytes,
        parse: parse_spreadsheet_bytes,
    },
    DocumentFormatSpec {
        extension: "xlsm",
        family: "spreadsheet",
        extract: extract_spreadsheet_bytes,
        parse: parse_spreadsheet_bytes,
    },
    DocumentFormatSpec {
        extension: "xls",
        family: "spreadsheet",
        extract: extract_spreadsheet_bytes,
        parse: parse_spreadsheet_bytes,
    },
    DocumentFormatSpec {
        extension: "xlsb",
        family: "spreadsheet",
        extract: extract_spreadsheet_bytes,
        parse: parse_spreadsheet_bytes,
    },
    DocumentFormatSpec {
        extension: "ods",
        family: "spreadsheet",
        extract: extract_spreadsheet_bytes,
        parse: parse_spreadsheet_bytes,
    },
];

/// 返回全部受支持文档扩展名列表（供 Tauri 文件选择对话框等消费端单源复用）。
pub fn supported_document_extensions() -> Vec<&'static str> {
    DOCUMENT_FORMATS.iter().map(|spec| spec.extension).collect()
}

fn find_format_spec(ext: &str) -> Option<&'static DocumentFormatSpec> {
    DOCUMENT_FORMATS.iter().find(|spec| spec.extension == ext)
}

/// 根据文件名与内存字节流自动提取文档内容（支持 Word / PDF / Excel 及纯文本编码回退）。
pub fn extract_document_bytes(
    file_name: &str,
    bytes: &[u8],
) -> Result<DocumentExtractResult, String> {
    let ext = Path::new(file_name)
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    if let Some(spec) = find_format_spec(&ext) {
        (spec.extract)(bytes, &ext)
    } else {
        extract_plain_text_bytes(bytes, &ext)
    }
}

/// 读取本地授权路径并提取文档内容（供 Tauri 拖拽与系统文件对话框零拷贝调用）。
pub fn extract_document_file(path: &Path) -> Result<DocumentExtractResult, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("读取文档文件失败: {e}"))?;
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("document");
    extract_document_bytes(file_name, &bytes)
}

/// 从字节数组按文件扩展名分派解析 Word / PDF / Excel 文档为结构化题目草稿（避免 TOCTOU）。
pub fn parse_document_bytes(file_name: &str, bytes: &[u8]) -> Result<IngestParseResult, String> {
    let ext = Path::new(file_name)
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    if let Some(spec) = find_format_spec(&ext) {
        (spec.parse)(bytes, &ext)
    } else {
        Err(format!(
            "不支持的文档扩展名 .{ext}，仅支持 {}",
            supported_document_extensions().join(" / ")
        ))
    }
}

/// 根据文件扩展名自动分派解析 Word / PDF / Excel 文档为结构化题目草稿。
pub fn parse_document_file(path: &Path) -> Result<IngestParseResult, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("读取文档文件失败: {e}"))?;
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("document");
    parse_document_bytes(file_name, &bytes)
}

fn extract_plain_text_bytes(bytes: &[u8], ext: &str) -> Result<DocumentExtractResult, String> {
    let text = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(&bytes[3..]).into_owned()
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        UTF_16LE.decode(&bytes[2..]).0.into_owned()
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        UTF_16BE.decode(&bytes[2..]).0.into_owned()
    } else if let Ok(utf8) = std::str::from_utf8(bytes) {
        utf8.to_string()
    } else {
        GBK.decode(bytes).0.into_owned()
    };

    let line_count = text.lines().count();
    Ok(DocumentExtractResult {
        format: if ext.is_empty() {
            "text".into()
        } else {
            ext.to_string()
        },
        text,
        summary: format!("{line_count} 行文本"),
        page_count: None,
        sheet_count: None,
        images: Vec::new(),
        warnings: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Write};

    use cfb::CompoundFile;

    use super::*;
    use crate::zip_io::write_zip_bytes;

    #[test]
    fn parses_synthetic_docx_with_omml_formula_into_structured_questions() {
        let doc_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
        <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
                    xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math">
          <w:body>
            <w:p>
              <w:r><w:t>1. 计算积分 </w:t></w:r>
              <m:oMath>
                <m:f>
                  <m:num><m:r><m:t>1</m:t></m:r></m:num>
                  <m:den><m:r><m:t>2</m:t></m:r></m:den>
                </m:f>
              </m:oMath>
              <w:r><w:t> 的等价小数是？</w:t></w:r>
            </w:p>
            <w:p><w:r><w:t>A. 0.25</w:t></w:r></w:p>
            <w:p><w:r><w:t>B. 0.5</w:t></w:r></w:p>
            <w:p><w:r><w:t>答案：B</w:t></w:r></w:p>
            <w:p><w:r><w:t>解析：二分之一等于 0.5</w:t></w:r></w:p>
          </w:body>
        </w:document>"#;

        let docx_bytes = write_zip_bytes(&[("word/document.xml", doc_xml.as_bytes())]).unwrap();
        let res = parse_docx_bytes(&docx_bytes).unwrap();
        assert_eq!(res.source_format, "docx");
        assert!(res.errors.is_empty());
        assert_eq!(res.questions.len(), 1);
        assert_eq!(res.questions[0].r#type, "single");
        assert!(res.questions[0].content.contains(r"$\frac{1}{2}$"));
        assert_eq!(res.questions[0].answer, "B");
    }

    #[test]
    fn extracts_docx_headings_tables_and_parses_table_questions() {
        let doc_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
        <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
          <w:body>
            <w:p>
              <w:pPr><w:pStyle w:val="Heading1"/></w:pPr>
              <w:r><w:t>操作系统期末复习</w:t></w:r>
            </w:p>
            <w:tbl>
              <w:tr>
                <w:tc><w:p><w:r><w:t>题型</w:t></w:r></w:p></w:tc>
                <w:tc><w:p><w:r><w:t>题干</w:t></w:r></w:p></w:tc>
                <w:tc><w:p><w:r><w:t>答案</w:t></w:r></w:p></w:tc>
              </w:tr>
              <w:tr>
                <w:tc><w:p><w:r><w:t>判断题</w:t></w:r></w:p></w:tc>
                <w:tc><w:p><w:r><w:t>死锁产生必须同时满足四个必要条件。</w:t></w:r></w:p></w:tc>
                <w:tc><w:p><w:r><w:t>正确</w:t></w:r></w:p></w:tc>
              </w:tr>
            </w:tbl>
          </w:body>
        </w:document>"#;

        let docx_bytes = write_zip_bytes(&[("word/document.xml", doc_xml.as_bytes())]).unwrap();
        let extracted = extract_document_bytes("os-review.docx", &docx_bytes).unwrap();
        assert_eq!(extracted.format, "docx");
        assert!(extracted.text.contains("# 操作系统期末复习"));
        assert!(extracted.text.contains("| 题型 | 题干 | 答案 |"));
        assert!(
            extracted
                .text
                .contains("死锁产生必须同时满足四个必要条件。")
        );

        let parsed = parse_docx_bytes(&docx_bytes).unwrap();
        assert_eq!(parsed.questions.len(), 1);
        assert_eq!(parsed.questions[0].r#type, "boolean");
        assert_eq!(parsed.questions[0].answer, "正确");
    }

    #[test]
    fn extracts_images_from_image_only_docx() {
        let doc_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
        <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
          <w:body><w:p/></w:body>
        </w:document>"#;
        let fake_png = [0x89u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let docx_bytes = write_zip_bytes(&[
            ("word/document.xml", doc_xml.as_bytes()),
            ("word/media/image1.png", &fake_png),
        ])
        .unwrap();

        let extracted = extract_document_bytes("scan.docx", &docx_bytes).unwrap();
        assert_eq!(extracted.images.len(), 1);
        assert_eq!(extracted.images[0].mime_type, "image/png");
        assert!(
            extracted.images[0]
                .data_url
                .starts_with("data:image/png;base64,")
        );
        assert!(!extracted.warnings.is_empty());
    }

    #[test]
    fn extracts_legacy_ole2_doc_with_utf16_chinese_and_rtf_doc() {
        // 1. 构造标准 MS-DOC OLE2/CFB 文件（WordDocument FIB + 0Table Clx Piece Table）
        let text = "1. HTTP 协议默认端口是？\rA. 80\rB. 443\r答案：A\r";
        let utf16_units: Vec<u16> = text.encode_utf16().collect();
        let ccp_text = utf16_units.len() as u32;
        let text_offset: u32 = 0x0200;

        let mut word_doc = vec![0u8; text_offset as usize + utf16_units.len() * 2];
        // wIdent = 0xA5EC
        word_doc[0x0000..0x0002].copy_from_slice(&0xA5ECu16.to_le_bytes());
        // flags = 0 (unencrypted, 0Table)
        word_doc[0x000A..0x000C].copy_from_slice(&0x0000u16.to_le_bytes());
        // ccpText
        word_doc[0x004C..0x0050].copy_from_slice(&ccp_text.to_le_bytes());

        // 构造 Clx: Pcdt(0x02) + lcb(16) + [cp0=0, cp1=ccp_text] + PCD(8 bytes with fc=text_offset, fCompressed=0)
        let mut clx = Vec::new();
        clx.push(0x02u8);
        clx.extend_from_slice(&16u32.to_le_bytes());
        clx.extend_from_slice(&0u32.to_le_bytes());
        clx.extend_from_slice(&ccp_text.to_le_bytes());
        clx.extend_from_slice(&0u16.to_le_bytes());
        clx.extend_from_slice(&text_offset.to_le_bytes());
        clx.extend_from_slice(&0u16.to_le_bytes());

        word_doc[0x01A2..0x01A6].copy_from_slice(&0u32.to_le_bytes());
        word_doc[0x01A6..0x01AA].copy_from_slice(&(clx.len() as u32).to_le_bytes());

        let mut cursor_pos = text_offset as usize;
        for u in utf16_units {
            word_doc[cursor_pos..cursor_pos + 2].copy_from_slice(&u.to_le_bytes());
            cursor_pos += 2;
        }

        let mut cursor = Cursor::new(Vec::new());
        {
            let mut comp = CompoundFile::create(&mut cursor).unwrap();
            comp.create_stream("WordDocument")
                .unwrap()
                .write_all(&word_doc)
                .unwrap();
            comp.create_stream("0Table")
                .unwrap()
                .write_all(&clx)
                .unwrap();
            comp.flush().unwrap();
        }
        let doc_bytes = cursor.into_inner();

        let extracted = extract_document_bytes("legacy.doc", &doc_bytes).unwrap();
        assert_eq!(extracted.format, "doc");
        assert!(extracted.text.contains("HTTP 协议默认端口是？"));
        assert!(extracted.text.contains("答案：A"));

        let parsed = parse_doc_bytes(&doc_bytes).unwrap();
        assert_eq!(parsed.source_format, "doc");
        assert_eq!(parsed.questions.len(), 1);
        assert_eq!(parsed.questions[0].answer, "A");

        // 2. 构造 RTF 伪装的 .doc（含中文 \u Unicode 转义）
        let rtf = br#"{\rtf1\ansi{\fonttbl\f0 SimSun;}1. \u25805?\u20316?\u31995?\u32479? OS\par \u31572?\u26696?\u65306?Linux\par}"#;
        let rtf_res = extract_document_bytes("export.doc", rtf).unwrap();
        assert!(rtf_res.text.contains("操作系统 OS"));
        assert!(rtf_res.text.contains("答案：Linux"));
    }

    #[test]
    fn parses_synthetic_xlsx_with_shared_strings_and_extracts_markdown() {
        let shared = r#"<?xml version="1.0" encoding="UTF-8"?>
        <sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
          <si><t>题型</t></si>
          <si><t>题干</t></si>
          <si><t>选项A</t></si>
          <si><t>选项B</t></si>
          <si><t>答案</t></si>
          <si><t>解析</t></si>
          <si><t>单选题</t></si>
          <si><t>Rust 的内存安全依靠什么机制？</t></si>
          <si><t>所有权 &amp; 借用检查</t></si>
          <si><t>运行时 GC</t></si>
          <si><t>A</t></si>
          <si><t>编译期静态检查零开销</t></si>
        </sst>"#;

        let sheet = r#"<?xml version="1.0" encoding="UTF-8"?>
        <worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
          <sheetData>
            <row r="1">
              <c r="A1" t="s"><v>0</v></c>
              <c r="B1" t="s"><v>1</v></c>
              <c r="C1" t="s"><v>2</v></c>
              <c r="D1" t="s"><v>3</v></c>
              <c r="E1" t="s"><v>4</v></c>
              <c r="F1" t="s"><v>5</v></c>
            </row>
            <row r="2">
              <c r="A2" t="s"><v>6</v></c>
              <c r="B2" t="s"><v>7</v></c>
              <c r="C2" t="s"><v>8</v></c>
              <c r="D2" t="s"><v>9</v></c>
              <c r="E2" t="s"><v>10</v></c>
              <c r="F2" t="s"><v>11</v></c>
            </row>
          </sheetData>
        </worksheet>"#;

        let xlsx_bytes = write_zip_bytes(&[
            ("xl/sharedStrings.xml", shared.as_bytes()),
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
        ])
        .unwrap();

        let res = parse_xlsx_bytes(&xlsx_bytes).unwrap();
        assert_eq!(res.source_format, "xlsx");
        assert!(res.errors.is_empty());
        assert_eq!(res.questions.len(), 1);
        assert_eq!(res.questions[0].r#type, "single");
        assert_eq!(res.questions[0].answer, "A");
        assert_eq!(
            res.questions[0].analysis.as_deref(),
            Some("编译期静态检查零开销")
        );

        let md = extract_document_bytes("rust-bank.xlsx", &xlsx_bytes).unwrap();
        assert_eq!(md.format, "xlsx");
        assert_eq!(md.sheet_count, Some(1));
        assert!(md.text.contains("所有权 & 借用检查"));
    }

    #[test]
    fn extracts_and_parses_real_pdf_bytes() {
        // 使用标准最小 PDF 1.4 字节流验证 pdf_oxide 解析与结构化切题
        let content_stream = "BT /F1 12 Tf 72 720 Td (1. What is the default HTTP port?) Tj 0 -18 Td (A. 80) Tj 0 -18 Td (B. 443) Tj 0 -18 Td (Answer: A) Tj ET";
        let mut pdf = Vec::<u8>::new();
        pdf.extend_from_slice(b"%PDF-1.4\n");
        let mut offsets = Vec::new();

        let push_obj = |buf: &mut Vec<u8>, offs: &mut Vec<usize>, num: usize, body: &str| {
            offs.push(buf.len());
            buf.extend_from_slice(format!("{num} 0 obj\n{body}\nendobj\n").as_bytes());
        };

        push_obj(
            &mut pdf,
            &mut offsets,
            1,
            "<< /Type /Catalog /Pages 2 0 R >>",
        );
        push_obj(
            &mut pdf,
            &mut offsets,
            2,
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        );
        push_obj(
            &mut pdf,
            &mut offsets,
            3,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>",
        );
        push_obj(
            &mut pdf,
            &mut offsets,
            4,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        );
        push_obj(
            &mut pdf,
            &mut offsets,
            5,
            &format!(
                "<< /Length {} >>\nstream\n{content_stream}\nendstream",
                content_stream.len()
            ),
        );

        let xref_pos = pdf.len();
        pdf.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes(),
        );
        for off in &offsets {
            pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
                offsets.len() + 1
            )
            .as_bytes(),
        );

        let extracted = extract_document_bytes("exam.pdf", &pdf).unwrap();
        assert_eq!(extracted.format, "pdf");
        assert_eq!(extracted.page_count, Some(1));
        assert!(extracted.text.contains("default HTTP port"));
        assert!(extracted.text.contains("Answer: A"));

        let parsed = parse_pdf_bytes(&pdf).unwrap();
        assert_eq!(parsed.source_format, "pdf");
        assert_eq!(parsed.questions.len(), 1);
        assert_eq!(parsed.questions[0].r#type, "single");
        assert_eq!(parsed.questions[0].answer, "A");
    }

    #[test]
    fn extracts_images_from_scanned_image_only_pdf() {
        // 构造不含任何文字、仅嵌入 80x80 RGB 图像 XObject 的扫描件 PDF
        let raw_rgb = vec![180u8; 80 * 80 * 3];
        let content_stream = "q 80 0 0 80 72 600 cm /Im0 Do Q";
        let mut pdf = Vec::<u8>::new();
        pdf.extend_from_slice(b"%PDF-1.4\n");
        let mut offsets = Vec::new();

        let push_obj = |buf: &mut Vec<u8>, offs: &mut Vec<usize>, num: usize, body: &[u8]| {
            offs.push(buf.len());
            buf.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
            buf.extend_from_slice(body);
            buf.extend_from_slice(b"\nendobj\n");
        };

        push_obj(
            &mut pdf,
            &mut offsets,
            1,
            b"<< /Type /Catalog /Pages 2 0 R >>",
        );
        push_obj(
            &mut pdf,
            &mut offsets,
            2,
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        );
        push_obj(
            &mut pdf,
            &mut offsets,
            3,
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>",
        );

        let mut img_obj = Vec::new();
        img_obj.extend_from_slice(
            format!(
                "<< /Type /XObject /Subtype /Image /Width 80 /Height 80 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length {} >>\nstream\n",
                raw_rgb.len()
            )
            .as_bytes(),
        );
        img_obj.extend_from_slice(&raw_rgb);
        img_obj.extend_from_slice(b"\nendstream");
        push_obj(&mut pdf, &mut offsets, 4, &img_obj);

        push_obj(
            &mut pdf,
            &mut offsets,
            5,
            format!(
                "<< /Length {} >>\nstream\n{content_stream}\nendstream",
                content_stream.len()
            )
            .as_bytes(),
        );

        let xref_pos = pdf.len();
        pdf.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes(),
        );
        for off in &offsets {
            pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
                offsets.len() + 1
            )
            .as_bytes(),
        );

        let extracted = extract_document_bytes("scanned-exam.pdf", &pdf).unwrap();
        assert_eq!(extracted.format, "pdf");
        assert_eq!(extracted.page_count, Some(1));
        assert!(extracted.text.trim().is_empty());
        assert_eq!(extracted.images.len(), 1);
        assert!(extracted.images[0].data_url.starts_with("data:image/"));
        assert!(!extracted.warnings.is_empty());

        let parse_err = parse_pdf_bytes(&pdf).unwrap_err();
        assert!(parse_err.contains("扫描件"));
    }

    #[test]
    fn parses_multi_sheet_standard_xlsx_via_calamine() {
        let content_types = r#"<?xml version="1.0" encoding="UTF-8"?>
        <Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
          <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
          <Default Extension="xml" ContentType="application/xml"/>
          <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
          <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
          <Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
        </Types>"#;
        let root_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
        </Relationships>"#;
        let workbook = r#"<?xml version="1.0" encoding="UTF-8"?>
        <workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"
                  xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
          <sheets>
            <sheet name="网络基础" sheetId="1" r:id="rId1"/>
            <sheet name="算法题" sheetId="2" r:id="rId2"/>
          </sheets>
        </workbook>"#;
        let wb_rels = r#"<?xml version="1.0" encoding="UTF-8"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
          <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
          <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/>
        </Relationships>"#;
        let sheet1 = r#"<?xml version="1.0" encoding="UTF-8"?>
        <worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
          <sheetData>
            <row r="1">
              <c r="A1" t="inlineStr"><is><t>题型</t></is></c>
              <c r="B1" t="inlineStr"><is><t>题干</t></is></c>
              <c r="C1" t="inlineStr"><is><t>答案</t></is></c>
            </row>
            <row r="2">
              <c r="A2" t="inlineStr"><is><t>判断题</t></is></c>
              <c r="B2" t="inlineStr"><is><t>TCP 提供可靠传输</t></is></c>
              <c r="C2" t="inlineStr"><is><t>正确</t></is></c>
            </row>
          </sheetData>
        </worksheet>"#;
        let sheet2 = r#"<?xml version="1.0" encoding="UTF-8"?>
        <worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
          <sheetData>
            <row r="1">
              <c r="A1" t="inlineStr"><is><t>题型</t></is></c>
              <c r="B1" t="inlineStr"><is><t>题干</t></is></c>
              <c r="C1" t="inlineStr"><is><t>答案</t></is></c>
            </row>
            <row r="2">
              <c r="A2" t="inlineStr"><is><t>简答题</t></is></c>
              <c r="B2" t="inlineStr"><is><t>归并排序的时间复杂度是多少？</t></is></c>
              <c r="C2" t="inlineStr"><is><t>O(n log n)</t></is></c>
            </row>
          </sheetData>
        </worksheet>"#;

        let xlsx_bytes = write_zip_bytes(&[
            ("[Content_Types].xml", content_types.as_bytes()),
            ("_rels/.rels", root_rels.as_bytes()),
            ("xl/workbook.xml", workbook.as_bytes()),
            ("xl/_rels/workbook.xml.rels", wb_rels.as_bytes()),
            ("xl/worksheets/sheet1.xml", sheet1.as_bytes()),
            ("xl/worksheets/sheet2.xml", sheet2.as_bytes()),
        ])
        .unwrap();

        let extracted = extract_document_bytes("multi.xlsx", &xlsx_bytes).unwrap();
        assert_eq!(extracted.sheet_count, Some(2));
        assert!(extracted.text.contains("## 工作表：网络基础"));
        assert!(extracted.text.contains("## 工作表：算法题"));
        assert!(extracted.text.contains("O(n log n)"));

        let parsed = parse_spreadsheet_bytes(&xlsx_bytes, "xlsx").unwrap();
        assert!(parsed.errors.is_empty());
        assert_eq!(parsed.questions.len(), 2);
        assert_eq!(parsed.questions[0].r#type, "boolean");
        assert_eq!(parsed.questions[1].r#type, "short");
    }
}
