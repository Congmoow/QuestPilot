//! AI 导题预览与直接入库共用的分块错误和题目转换规则。

use qp_domain::{AppError, CreateQuestionInput, ImportResult};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::AppServices;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiParseChunkError {
    pub chunk_index: u32,
    pub message: String,
}

#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AiImportResult {
    pub import: ImportResult,
    pub chunk_errors: Vec<AiParseChunkError>,
    pub parsed_count: usize,
}

impl AppServices {
    /// 保留原始题目条数，格式不完整的条目不影响同一批次中的有效题目。
    pub fn extract_ai_response(
        ai_result: Value,
    ) -> (Vec<CreateQuestionInput>, Vec<AiParseChunkError>, usize) {
        let rows = ai_result
            .get("questions")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let questions = rows
            .iter()
            .filter_map(|row| CreateQuestionInput::deserialize(row).ok())
            .collect();
        let chunk_errors = ai_result
            .get("chunkErrors")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|item| AiParseChunkError::deserialize(item).ok())
            .collect();
        (questions, chunk_errors, rows.len())
    }

    pub async fn import_from_ai_result(
        &self,
        bank_id: i64,
        questions: Vec<CreateQuestionInput>,
        chunk_errors: Vec<AiParseChunkError>,
        parsed_count: usize,
    ) -> Result<AiImportResult, AppError> {
        let import = if questions.is_empty() {
            ImportResult {
                success: 0,
                failed: 0,
                errors: Vec::new(),
            }
        } else {
            self.import_questions(bank_id, questions).await?
        };
        Ok(AiImportResult {
            import,
            chunk_errors,
            parsed_count,
        })
    }
}
