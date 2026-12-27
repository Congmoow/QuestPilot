//! 题目向量缓存与嵌入文本构建。

use std::sync::{Arc, RwLock as StdRwLock};

use qp_domain::{DomainError, QuestionKind, compute_text_hash, strip_media_tokens};
use qp_embed::{EmbeddingProvider, decode_vector_blob, encode_vector_blob};
use sqlx::{Row, SqlitePool};

pub(crate) fn current_embedder_from(
    embedder: &Arc<StdRwLock<Arc<dyn EmbeddingProvider>>>,
) -> Arc<dyn EmbeddingProvider> {
    embedder
        .read()
        .map(|guard| guard.clone())
        .unwrap_or_else(|_| Arc::new(qp_embed::LocalNgramEmbedder::default()))
}

const EMBEDDING_INDEX_VERSION: &str = "v3";
const EMBEDDING_UPSERT_CHUNK_SIZE: usize = 128;

/// 从强类型题目载荷中提取选项与文本答案，确保向量索引与混合检索覆盖选项关键词。
fn extract_searchable_payload_text(payload_json: &str) -> String {
    let Ok(kind) = serde_json::from_str::<QuestionKind>(payload_json) else {
        return String::new();
    };
    let mut parts: Vec<String> = Vec::new();
    match kind {
        QuestionKind::Single { options, .. } | QuestionKind::Multiple { options, .. } => {
            for opt in options {
                let text = opt.text.trim();
                if !text.is_empty() {
                    parts.push(text.to_string());
                }
            }
        }
        QuestionKind::Fill { blanks } => {
            for blank in blanks {
                for ans in blank.acceptable_answers {
                    let text = ans.trim();
                    if !text.is_empty() {
                        parts.push(text.to_string());
                    }
                }
            }
        }
        QuestionKind::Short {
            reference_answer,
            rubric,
        } => {
            let ans = reference_answer.trim();
            if !ans.is_empty() {
                parts.push(ans.to_string());
            }
            if let Some(r) = rubric.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                parts.push(r.to_string());
            }
        }
        QuestionKind::Boolean { .. } => {}
    }
    parts.join(" ")
}

fn build_question_embedding_text(
    stem_md: &str,
    payload_json: &str,
    analysis_md: Option<&str>,
) -> String {
    let mut sections = Vec::with_capacity(3);
    let stem = strip_media_tokens(stem_md.trim());
    if !stem.is_empty() {
        sections.push(stem);
    }
    let payload_text = strip_media_tokens(&extract_searchable_payload_text(payload_json));
    if !payload_text.is_empty() {
        sections.push(payload_text);
    }
    if let Some(analysis) = analysis_md.map(str::trim).filter(|s| !s.is_empty()) {
        sections.push(strip_media_tokens(analysis));
    }
    sections.join("\n")
}

/// 从当前 provider 快照加载并同步指定范围内的题目本地向量缓存。
/// 返回 `(question_id, stem_md, full_searchable_text, vector)`。
pub(crate) async fn ensure_embeddings_with_pool(
    pool: &SqlitePool,
    embedder: &Arc<StdRwLock<Arc<dyn EmbeddingProvider>>>,
    bank_id: Option<i64>,
    include_searchable_text: bool,
) -> Result<Vec<(i64, String, String, Vec<f32>)>, DomainError> {
    let active_embedder = current_embedder_from(embedder);
    ensure_embeddings_with_provider(pool, active_embedder, bank_id, include_searchable_text).await
}

/// 使用调用方已经捕获的 provider 快照构建向量，避免同一次查询热切换到不同模型。
pub(crate) async fn ensure_embeddings_with_provider(
    pool: &SqlitePool,
    active_embedder: Arc<dyn EmbeddingProvider>,
    bank_id: Option<i64>,
    include_searchable_text: bool,
) -> Result<Vec<(i64, String, String, Vec<f32>)>, DomainError> {
    let model_id = active_embedder.model_id().to_string();
    let expected_dim = active_embedder.dimension();
    let expected_blob_len = expected_dim * 4;

    let rows = if let Some(bid) = bank_id.filter(|v| *v > 0) {
        sqlx::query(
            "SELECT q.id, q.stem_md, q.payload, q.analysis_md,
                    qe.model_id AS emb_model, qe.dim AS emb_dim,
                    qe.content_hash AS emb_hash, qe.vector
             FROM questions q
             LEFT JOIN question_embeddings qe ON qe.question_id = q.id
             WHERE q.bank_id = ?1 AND q.deleted_at IS NULL
             ORDER BY q.created_at ASC, q.id ASC",
        )
        .bind(bid)
        .fetch_all(pool)
        .await
    } else {
        sqlx::query(
            "SELECT q.id, q.stem_md, q.payload, q.analysis_md,
                    qe.model_id AS emb_model, qe.dim AS emb_dim,
                    qe.content_hash AS emb_hash, qe.vector
             FROM questions q
             LEFT JOIN question_embeddings qe ON qe.question_id = q.id
             WHERE q.deleted_at IS NULL
             ORDER BY q.created_at ASC, q.id ASC",
        )
        .fetch_all(pool)
        .await
    }
    .map_err(|e| DomainError::Database(format!("读取题目向量缓存失败: {e}")))?;

    let mut results: Vec<(i64, String, String, Option<Vec<f32>>)> = Vec::with_capacity(rows.len());
    let mut stale_inputs: Vec<(usize, i64, String, String)> = Vec::new();

    for (idx, row) in rows.into_iter().enumerate() {
        let id: i64 = row.get("id");
        let stem_md: String = row.get("stem_md");
        let payload_json: String = row.get("payload");
        let analysis_md: Option<String> = row.get("analysis_md");
        let emb_model: Option<String> = row.get("emb_model");
        let emb_dim: Option<i64> = row.get("emb_dim");
        let emb_hash: Option<String> = row.get("emb_hash");
        let raw_blob: Option<Vec<u8>> = row.get("vector");
        let decoded_blob = raw_blob.as_deref().map(decode_vector_blob);

        let searchable_text =
            build_question_embedding_text(&stem_md, &payload_json, analysis_md.as_deref());
        let versioned_hash = format!(
            "{EMBEDDING_INDEX_VERSION}:{}",
            compute_text_hash(&searchable_text)
        );

        let cache_valid = emb_model.as_deref() == Some(model_id.as_str())
            && emb_dim == Some(expected_dim as i64)
            && emb_hash.as_deref() == Some(versioned_hash.as_str())
            && raw_blob.as_ref().is_some_and(|blob| {
                blob.len() == expected_blob_len
                    && decoded_blob
                        .as_deref()
                        .is_some_and(|vector| is_valid_embedding_vector(vector, expected_dim))
            });

        let stored_text = if include_searchable_text {
            searchable_text.clone()
        } else {
            String::new()
        };

        if cache_valid {
            results.push((id, stem_md, stored_text, decoded_blob));
        } else {
            stale_inputs.push((idx, id, versioned_hash, searchable_text));
            results.push((id, stem_md, stored_text, None));
        }
    }

    if !stale_inputs.is_empty() {
        let texts: Vec<String> = stale_inputs
            .iter()
            .map(|(_, _, _, text)| text.clone())
            .collect();
        let embedder_bg = active_embedder.clone();
        let computed = tokio::task::spawn_blocking(move || {
            let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
            embedder_bg.embed_batch(&refs)
        })
        .await
        .map_err(|e| DomainError::Database(format!("后台计算题目向量失败: {e}")))?;

        validate_embedding_batch(&computed, stale_inputs.len(), expected_dim)?;
        let dim = expected_dim as i64;
        let pairs: Vec<_> = stale_inputs.into_iter().zip(computed).collect();
        for chunk in pairs.chunks(EMBEDDING_UPSERT_CHUNK_SIZE) {
            let mut tx = pool
                .begin_with("BEGIN IMMEDIATE")
                .await
                .map_err(|e| DomainError::Database(format!("开启向量缓存写入事务失败: {e}")))?;

            for ((slot_idx, qid, hash, _), vec) in chunk {
                let blob = encode_vector_blob(vec);
                sqlx::query(
                    "INSERT INTO question_embeddings (question_id, model_id, dim, vector, content_hash, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, datetime('now'))
                     ON CONFLICT(question_id) DO UPDATE SET
                       model_id = excluded.model_id,
                       dim = excluded.dim,
                       vector = excluded.vector,
                       content_hash = excluded.content_hash,
                       updated_at = excluded.updated_at",
                )
                .bind(*qid)
                .bind(&model_id)
                .bind(dim)
                .bind(blob)
                .bind(hash)
                .execute(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(format!("写入题目向量缓存失败: {e}")))?;
                results[*slot_idx].3 = Some(vec.clone());
            }

            tx.commit()
                .await
                .map_err(|e| DomainError::Database(format!("提交向量缓存事务失败: {e}")))?;
        }
    }

    results
        .into_iter()
        .map(|(id, stem, searchable, vec)| {
            let vec = vec.ok_or_else(|| {
                DomainError::Database(format!("题目 {id} 的向量未生成，拒绝返回全零向量"))
            })?;
            if !is_valid_embedding_vector(&vec, expected_dim) {
                return Err(DomainError::Database(format!(
                    "题目 {id} 的向量维度或数值异常"
                )));
            }
            Ok((id, stem, searchable, vec))
        })
        .collect()
}

fn is_valid_embedding_vector(vector: &[f32], expected_dim: usize) -> bool {
    vector.len() == expected_dim && vector.iter().all(|value| value.is_finite())
}

fn validate_embedding_batch(
    vectors: &[Vec<f32>],
    expected_count: usize,
    expected_dim: usize,
) -> Result<(), DomainError> {
    if vectors.len() != expected_count {
        return Err(DomainError::Database(format!(
            "嵌入模型返回向量数量异常：期望 {expected_count}，实际 {}",
            vectors.len()
        )));
    }
    if let Some((index, vector)) = vectors
        .iter()
        .enumerate()
        .find(|(_, vector)| !is_valid_embedding_vector(vector, expected_dim))
    {
        return Err(DomainError::Database(format!(
            "嵌入模型返回向量维度异常：第 {} 个向量期望 {expected_dim}，实际 {}",
            index + 1,
            vector.len()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedding_batch_validation_rejects_missing_or_wrong_dimension_vectors() {
        let error = validate_embedding_batch(&[vec![0.0; 3]], 2, 2).expect_err("缺少向量必须失败");
        assert!(error.to_string().contains("数量"));

        let error = validate_embedding_batch(&[vec![0.0; 2], vec![0.0; 3]], 2, 2)
            .expect_err("向量维度错误必须失败");
        assert!(error.to_string().contains("维度"));
    }
}
