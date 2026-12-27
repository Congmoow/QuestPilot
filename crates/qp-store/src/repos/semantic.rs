use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock as StdRwLock};

use async_trait::async_trait;
use qp_app::SemanticPort;
use qp_domain::semantic_search::{
    HybridQuery, combine_hybrid_score, extract_explicit_question_ids, hybrid_vector_floor,
};
use qp_domain::{DomainError, ErrorCode, Question, SemanticDedupResult, SimilarQuestion};
use qp_embed::{
    EmbeddingItem, EmbeddingProvider, cosine_similarity,
    find_semantic_duplicates as cluster_semantic_duplicates, rank_similar_ids,
};
use sqlx::SqlitePool;

use crate::embeddings::{current_embedder_from, ensure_embeddings_with_provider};
use crate::rows::{find_question_by_id, find_questions_by_ids};

pub struct SemanticRepo {
    pool: SqlitePool,
    embedder: Arc<StdRwLock<Arc<dyn EmbeddingProvider>>>,
}

impl SemanticRepo {
    pub(crate) fn new(
        pool: SqlitePool,
        embedder: Arc<StdRwLock<Arc<dyn EmbeddingProvider>>>,
    ) -> Self {
        Self { pool, embedder }
    }

    async fn load_similar_questions(
        &self,
        ranked: Vec<(i64, f64)>,
    ) -> Result<Vec<SimilarQuestion>, DomainError> {
        let ids: Vec<i64> = ranked.iter().map(|(qid, _)| *qid).collect();
        let questions = find_questions_by_ids(&self.pool, &ids).await?;
        let mut by_id: HashMap<i64, Question> = questions.into_iter().map(|q| (q.id, q)).collect();
        let mut out = Vec::with_capacity(ranked.len());
        for (qid, similarity) in ranked {
            if let Some(question) = by_id.remove(&qid) {
                out.push(SimilarQuestion {
                    question,
                    similarity: (similarity * 1000.0).round() / 1000.0,
                });
            }
        }
        Ok(out)
    }
}

#[async_trait]
impl SemanticPort for SemanticRepo {
    async fn find_semantic_duplicates(
        &self,
        bank_id: i64,
        threshold: f64,
    ) -> Result<SemanticDedupResult, DomainError> {
        let active_embedder = current_embedder_from(&self.embedder);
        let embedded =
            ensure_embeddings_with_provider(&self.pool, active_embedder, Some(bank_id), false)
                .await?;
        let items: Vec<EmbeddingItem> = embedded
            .into_iter()
            .map(|(id, content, _, vector)| EmbeddingItem {
                id,
                content,
                vector,
            })
            .collect();
        Ok(cluster_semantic_duplicates(&items, threshold))
    }

    async fn find_similar_questions(
        &self,
        question_id: i64,
        limit: u32,
    ) -> Result<Vec<SimilarQuestion>, DomainError> {
        let Some(target) = find_question_by_id(&self.pool, question_id).await? else {
            return Err(DomainError::not_found(
                ErrorCode::QuestionNotFound,
                "题目不存在",
            ));
        };
        let safe_limit = limit.clamp(1, 50) as usize;
        let active_embedder = current_embedder_from(&self.embedder);
        let embedded = ensure_embeddings_with_provider(
            &self.pool,
            active_embedder.clone(),
            Some(target.bank_id),
            false,
        )
        .await?;

        let target_vec = match embedded
            .iter()
            .find(|(id, _, _, _)| *id == question_id)
            .map(|(_, _, _, v)| v.clone())
        {
            Some(v) => v,
            None => {
                let embedder_bg = active_embedder;
                let content = target.content.clone();
                tokio::task::spawn_blocking(move || embedder_bg.embed(&content))
                    .await
                    .map_err(|e| DomainError::Database(format!("计算目标题目向量失败: {e}")))?
            }
        };

        let candidates: Vec<(i64, Vec<f32>)> = embedded
            .into_iter()
            .map(|(id, _, _, vec)| (id, vec))
            .collect();
        let ranked = rank_similar_ids(
            &target_vec,
            &candidates,
            Some(question_id),
            safe_limit,
            0.15,
        );
        self.load_similar_questions(ranked).await
    }

    async fn search_questions_semantic(
        &self,
        bank_id: Option<i64>,
        query: &str,
        limit: u32,
    ) -> Result<Vec<SimilarQuestion>, DomainError> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let safe_limit = limit.clamp(1, 50) as usize;
        let active_embedder = current_embedder_from(&self.embedder);
        let embedder_bg = active_embedder.clone();
        let query_owned = trimmed.to_string();
        let query_vec = tokio::task::spawn_blocking(move || embedder_bg.embed(&query_owned))
            .await
            .map_err(|e| DomainError::Database(format!("计算查询向量失败: {e}")))?;
        let embedded =
            ensure_embeddings_with_provider(&self.pool, active_embedder, bank_id, false).await?;
        let candidates: Vec<(i64, Vec<f32>)> = embedded
            .into_iter()
            .map(|(id, _, _, vec)| (id, vec))
            .collect();
        let ranked = rank_similar_ids(&query_vec, &candidates, None, safe_limit, 0.1);
        self.load_similar_questions(ranked).await
    }

    async fn search_questions_hybrid(
        &self,
        bank_id: Option<i64>,
        query: &str,
        limit: u32,
    ) -> Result<Vec<SimilarQuestion>, DomainError> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let safe_limit = limit.clamp(1, 50) as usize;

        let mut ranked: Vec<(i64, f64)> = Vec::new();
        let mut seen_ids: HashSet<i64> = HashSet::new();

        let explicit_ids = extract_explicit_question_ids(trimmed);
        if !explicit_ids.is_empty() {
            let exact_questions = find_questions_by_ids(&self.pool, &explicit_ids).await?;
            for q in exact_questions {
                if bank_id.filter(|b| *b > 0).is_none_or(|b| q.bank_id == b)
                    && seen_ids.insert(q.id)
                {
                    ranked.push((q.id, 1.0));
                }
            }
            if ranked.len() >= safe_limit {
                ranked.truncate(safe_limit);
                return self.load_similar_questions(ranked).await;
            }
        }

        let active_embedder = current_embedder_from(&self.embedder);
        let is_dense_bert = active_embedder.dimension() >= 384;
        let vec_floor = hybrid_vector_floor(is_dense_bert);

        let query_owned = trimmed.to_string();
        let embedder_bg = active_embedder.clone();
        let query_vec = tokio::task::spawn_blocking(move || embedder_bg.embed(&query_owned))
            .await
            .map_err(|e| DomainError::Database(format!("计算混合检索查询向量失败: {e}")))?;

        let terms = HybridQuery::parse(trimmed);
        let embedded =
            ensure_embeddings_with_provider(&self.pool, active_embedder, bank_id, true).await?;

        let mut scored: Vec<(i64, f64)> = Vec::new();
        for (id, _, searchable, vec) in &embedded {
            if seen_ids.contains(id) {
                continue;
            }
            let vec_sim = cosine_similarity(&query_vec, vec);
            let haystack_lower = searchable.to_lowercase();
            let combined = combine_hybrid_score(terms.score(&haystack_lower), vec_sim, vec_floor);

            if combined > 0.0 {
                scored.push((*id, combined));
            }
        }

        scored.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let remaining = safe_limit.saturating_sub(ranked.len());
        for (qid, score) in scored.into_iter().take(remaining) {
            if seen_ids.insert(qid) {
                ranked.push((qid, score));
            }
        }

        self.load_similar_questions(ranked).await
    }

    fn active_embedder_id(&self) -> String {
        current_embedder_from(&self.embedder).model_id().to_string()
    }
}
