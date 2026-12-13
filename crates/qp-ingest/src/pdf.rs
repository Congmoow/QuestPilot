//! PDF 文档解析器（基于纯 Rust `pdf_oxide`）。
//!
//! 能力覆盖：
//! - 完整中英文、CIDFont / Identity-H / ToUnicode CMap 文本与 Markdown 结构化提取；
//! - 多页阅读顺序与表格文本保留；
//! - 扫描件 / 纯图片 PDF 自动识别并提取页面内嵌图片（供多模态 AI / OCR 识别）；
//! - 结构化题目文本解析（供批量导入审核）。

use pdf_oxide::PdfDocument;
use pdf_oxide::converters::ConversionOptions;

use crate::docx::parse_paragraphs_to_questions;
use crate::{DocumentExtractResult, ExtractedDocumentImage, IngestParseResult};

const MAX_PDF_PAGES: usize = 200;
const MAX_PDF_CHARS: usize = 250_000;
const MAX_SCANNED_PDF_IMAGES: usize = 12;
const MAX_SCANNED_IMAGES_TOTAL_BASE64_BYTES: usize = 18 * 1024 * 1024;
const MIN_SCANNED_IMAGE_DIMENSION: u32 = 64;

/// 从 `.pdf` 字节流提取分页 Markdown 文本；若为扫描件/纯图 PDF，则自动提取页面图片供多模态 AI / OCR 使用。
pub fn extract_pdf_bytes(bytes: &[u8]) -> Result<DocumentExtractResult, String> {
    if bytes.len() < 8 {
        return Err("PDF 文件过小或格式无效".into());
    }

    let doc = PdfDocument::from_bytes(bytes.to_vec()).map_err(format_pdf_open_error)?;
    let total_pages = doc
        .page_count()
        .map_err(|e| format!("读取 PDF 页数失败: {e}"))?;
    if total_pages == 0 {
        return Err("PDF 文件不包含任何页面".into());
    }

    let mut warnings = Vec::new();
    let pages_to_read = total_pages.min(MAX_PDF_PAGES);
    if total_pages > MAX_PDF_PAGES {
        warnings.push(format!(
            "PDF 共 {total_pages} 页，已自动读取前 {MAX_PDF_PAGES} 页以保证性能"
        ));
    }

    let options = ConversionOptions {
        detect_headings: true,
        extract_tables: true,
        include_images: false,
        ..Default::default()
    };

    let mut page_sections: Vec<String> = Vec::with_capacity(pages_to_read);
    let mut accumulated_chars = 0usize;
    let mut truncated_by_chars = false;
    let mut non_ws_chars = 0usize;

    for page_idx in 0..pages_to_read {
        let page_text = extract_single_page_text(&doc, page_idx, &options);
        let trimmed = page_text.trim();
        if trimmed.is_empty() {
            continue;
        }
        non_ws_chars += trimmed.chars().filter(|c| !c.is_whitespace()).count();

        let formatted = if pages_to_read > 1 {
            format!("### 第 {} 页\n\n{}", page_idx + 1, trimmed)
        } else {
            trimmed.to_string()
        };

        let section_chars = formatted.chars().count();
        if accumulated_chars + section_chars > MAX_PDF_CHARS {
            let remaining = MAX_PDF_CHARS.saturating_sub(accumulated_chars);
            if remaining > 64 {
                let partial: String = formatted.chars().take(remaining).collect();
                page_sections.push(partial);
            }
            truncated_by_chars = true;
            break;
        }

        accumulated_chars += section_chars;
        page_sections.push(formatted);
    }

    if truncated_by_chars {
        warnings.push(format!(
            "PDF 正文内容较长，已截断保留前 {MAX_PDF_CHARS} 字符"
        ));
    }

    let combined_text = page_sections.join("\n\n").trim().to_string();

    // 若文本极少（典型扫描版试卷/纯图 PDF），尝试提取页面内嵌光栅图片供多模态 AI / OCR 直接识别
    let looks_scanned =
        non_ws_chars < 30 || (pages_to_read >= 2 && non_ws_chars / pages_to_read < 12);
    let mut extracted_images = Vec::new();

    if looks_scanned {
        let mut total_b64_bytes = 0usize;
        'page_loop: for page_idx in 0..pages_to_read {
            let Ok(page_images) = doc.extract_images(page_idx) else {
                continue;
            };
            for (img_idx, img) in page_images.into_iter().enumerate() {
                if extracted_images.len() >= MAX_SCANNED_PDF_IMAGES {
                    warnings.push(format!(
                        "扫描件图片较多，已提取前 {MAX_SCANNED_PDF_IMAGES} 张用于 OCR 识别"
                    ));
                    break 'page_loop;
                }
                if img.width() < MIN_SCANNED_IMAGE_DIMENSION
                    || img.height() < MIN_SCANNED_IMAGE_DIMENSION
                {
                    continue;
                }
                let Ok(data_url) = img.to_base64_data_uri() else {
                    continue;
                };
                if total_b64_bytes + data_url.len() > MAX_SCANNED_IMAGES_TOTAL_BASE64_BYTES {
                    warnings.push("扫描件图片总体积已达安全上限，已保留前序页面图片".into());
                    break 'page_loop;
                }
                let mime_type = parse_data_uri_mime(&data_url);
                let ext = if mime_type == "image/jpeg" {
                    "jpg"
                } else {
                    "png"
                };
                total_b64_bytes += data_url.len();
                extracted_images.push(ExtractedDocumentImage {
                    name: format!("PDF-第{}页-图{}.{}", page_idx + 1, img_idx + 1, ext),
                    mime_type,
                    data_url,
                    width: img.width(),
                    height: img.height(),
                });
            }
        }

        if !extracted_images.is_empty() {
            warnings.push(format!(
                "检测到该 PDF 为扫描件或纯图文档，已自动提取 {} 张页面图片供多模态 AI / OCR 识别",
                extracted_images.len()
            ));
        } else if combined_text.is_empty() {
            return Err(
                "该 PDF 未提取到可选中文字或可解码页面图片（可能为特殊编码扫描件），建议截图后通过上传图片或 Ctrl+V 贴图识别"
                    .into(),
            );
        }
    }

    let summary = if !extracted_images.is_empty() && non_ws_chars < 30 {
        format!(
            "{total_pages} 页 · 扫描件（提取 {} 张图）",
            extracted_images.len()
        )
    } else {
        format!("{total_pages} 页")
    };

    Ok(DocumentExtractResult {
        format: "pdf".into(),
        text: combined_text,
        summary,
        page_count: Some(total_pages as u32),
        sheet_count: None,
        images: extracted_images,
        warnings,
    })
}

/// 将 PDF 文档文本直接切分为结构化题目草稿（用于文档批量导入页）。
pub fn parse_pdf_bytes(bytes: &[u8]) -> Result<IngestParseResult, String> {
    if bytes.len() < 8 {
        return Err("PDF 文件过小或格式无效".into());
    }
    let doc = PdfDocument::from_bytes(bytes.to_vec()).map_err(format_pdf_open_error)?;
    let total_pages = doc
        .page_count()
        .map_err(|e| format!("读取 PDF 页数失败: {e}"))?;
    if total_pages == 0 {
        return Err("PDF 文件不包含任何页面".into());
    }

    let pages_to_read = total_pages.min(MAX_PDF_PAGES);
    let mut paragraphs: Vec<String> = Vec::new();
    for page_idx in 0..pages_to_read {
        let mut page_lines: Vec<String> = doc
            .extract_text_lines(page_idx)
            .map(|lines| {
                lines
                    .into_iter()
                    .map(|line| line.text.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        if page_lines.is_empty()
            && let Ok(fallback) = doc.extract_text(page_idx)
        {
            page_lines = fallback
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .collect();
        }
        paragraphs.extend(page_lines);
    }

    if paragraphs.is_empty() {
        return Err(
            "该 PDF 为扫描件或不含可选中文字，请前往「题目导入 → AI 智能解析」上传该 PDF，系统会自动提取页面图片进行 OCR 识别"
                .into(),
        );
    }

    let mut result = parse_paragraphs_to_questions(&paragraphs);
    result.source_format = "pdf".into();
    Ok(result)
}

fn extract_single_page_text(
    doc: &PdfDocument,
    page_idx: usize,
    options: &ConversionOptions,
) -> String {
    if let Ok(md) = doc.to_markdown(page_idx, options) {
        let cleaned = md.trim();
        if !cleaned.is_empty() {
            return cleaned.to_string();
        }
    }
    doc.extract_text(page_idx)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn parse_data_uri_mime(data_url: &str) -> String {
    if let Some(rest) = data_url.strip_prefix("data:")
        && let Some(semi) = rest.find(';')
    {
        let mime = rest[..semi].trim();
        if !mime.is_empty() {
            return mime.to_string();
        }
    }
    "image/png".to_string()
}

fn format_pdf_open_error(err: pdf_oxide::Error) -> String {
    let msg = err.to_string();
    let lower = msg.to_ascii_lowercase();
    if lower.contains("encrypt") || lower.contains("password") || lower.contains("auth") {
        "该 PDF 文档已加密受密码保护，请先解除密码后再上传".into()
    } else {
        format!("解析 PDF 文档失败: {msg}")
    }
}
