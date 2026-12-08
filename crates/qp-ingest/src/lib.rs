//! 多格式题库摄取与生态导出引擎（`qp-ingest`）。
//!
//! 支持：
//! - Word `.docx` 解析（含 OMML `<m:oMath>` 公式转 LaTeX）；
//! - Excel `.xlsx` 解析（支持共享字符串表与中英文表头自动映射）；
//! - Anki `.apkg` 导出（生成标准 `collection.anki2` SQLite + `media` 压缩包）。

pub mod apkg;
pub mod docx;
pub mod omml;
pub mod xlsx;
pub mod zip_io;

use std::path::Path;

use qp_domain::CreateQuestionInput;
use serde::{Deserialize, Serialize};

pub use apkg::export_anki_apkg;
pub use docx::parse_docx_bytes;
pub use omml::omml_xml_to_latex;
pub use xlsx::parse_xlsx_bytes;

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct IngestParseResult {
    pub source_format: String,
    pub questions: Vec<CreateQuestionInput>,
    pub errors: Vec<String>,
}

/// 根据文件扩展名自动分派解析 `.docx` 或 `.xlsx` 文件。
pub fn parse_document_file(path: &Path) -> Result<IngestParseResult, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("读取文档文件失败: {e}"))?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    match ext.as_str() {
        "docx" => parse_docx_bytes(&bytes),
        "xlsx" => parse_xlsx_bytes(&bytes),
        _ => Err(format!("不支持的文档扩展名 .{ext}，仅支持 .docx 与 .xlsx")),
    }
}

#[cfg(test)]
mod tests {
    use qp_domain::Question;
    use serde_json::json;
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

    use super::*;
    use crate::zip_io::{ZipArchive, write_zip_bytes};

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
    fn parses_synthetic_xlsx_with_shared_strings() {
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
          <si><t>所有权与借用检查</t></si>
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
    }

    #[tokio::test]
    async fn exports_valid_anki_apkg_with_readable_sqlite_collection() {
        let questions = vec![
            Question {
                id: 1,
                bank_id: 1,
                r#type: "single".into(),
                content: "HTTP 默认端口是多少？".into(),
                options: Some(json!([
                    { "id": "A", "text": "80" },
                    { "id": "B", "text": "443" }
                ])),
                answer: "A".into(),
                analysis: Some("HTTPS 默认 443，HTTP 默认 80".into()),
                created_at: "2026-01-01 00:00:00".into(),
                updated_at: "2026-01-01 00:00:00".into(),
            },
            Question {
                id: 2,
                bank_id: 1,
                r#type: "boolean".into(),
                content: "TCP 是面向连接的可靠传输协议".into(),
                options: None,
                answer: "正确".into(),
                analysis: None,
                created_at: "2026-01-01 00:00:00".into(),
                updated_at: "2026-01-01 00:00:00".into(),
            },
        ];

        let apkg = export_anki_apkg("网络基础牌组", &questions).await.unwrap();
        let archive = ZipArchive::parse(&apkg).unwrap();
        assert!(archive.has_entry("collection.anki2"));
        assert_eq!(archive.read_entry_utf8("media").unwrap(), "{}");

        // 解压出 collection.anki2 并用 sqlx 真实验证表结构与卡片数量
        let tmp = tempfile::tempdir().unwrap();
        let extracted = tmp.path().join("collection.anki2");
        std::fs::write(&extracted, archive.read_entry("collection.anki2").unwrap()).unwrap();

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(SqliteConnectOptions::new().filename(&extracted))
            .await
            .unwrap();
        let note_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM notes")
            .fetch_one(&pool)
            .await
            .unwrap();
        let card_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM cards")
            .fetch_one(&pool)
            .await
            .unwrap();
        pool.close().await;

        assert_eq!(note_count, 2);
        assert_eq!(card_count, 2);
    }
}
