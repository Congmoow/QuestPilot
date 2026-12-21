use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock as StdRwLock};

use async_trait::async_trait;
use qp_app::SemanticPort;
use qp_domain::{DomainError, ErrorCode, Question, SemanticDedupResult, SimilarQuestion};
use qp_embed::{
    EmbeddingItem, EmbeddingProvider, cosine_similarity,
    find_semantic_duplicates as cluster_semantic_duplicates, rank_similar_ids,
};
use sqlx::SqlitePool;

use crate::tx::{
    current_embedder_from, ensure_embeddings_with_pool, find_question_by_id, find_questions_by_ids,
};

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

/// 解析用户提问中显式指定的题号（如 `#388`、`题目#325`、`题号 42`、`第12题`、`ID:388`）。
pub fn extract_explicit_question_ids(query: &str) -> Vec<i64> {
    let chars: Vec<char> = query.chars().collect();
    let n = chars.len();
    let mut ids = Vec::new();
    let mut seen = HashSet::new();

    let mut push_id = |digits: &str| {
        if let Ok(id) = digits.parse::<i64>()
            && id > 0
            && seen.insert(id)
            && ids.len() < 12
        {
            ids.push(id);
        }
    };

    let read_digits = |start: usize| -> (String, usize) {
        let mut idx = start;
        while idx < n
            && (chars[idx].is_whitespace() || matches!(chars[idx], ':' | '：' | '=' | '#' | '＃'))
        {
            idx += 1;
        }
        let digit_start = idx;
        while idx < n && chars[idx].is_ascii_digit() {
            idx += 1;
        }
        (chars[digit_start..idx].iter().collect(), idx)
    };

    let mut i = 0;
    while i < n {
        let ch = chars[i];
        if ch == '#' || ch == '＃' {
            let (digits, next) = read_digits(i + 1);
            if !digits.is_empty() {
                push_id(&digits);
                i = next;
                continue;
            }
        }
        if ch == '题' {
            let prefix_len = if i + 1 < n && matches!(chars[i + 1], '目' | '号') {
                2
            } else if i + 1 < n && matches!(chars[i + 1], '#' | '＃') {
                1
            } else {
                0
            };
            if prefix_len > 0 {
                let (digits, next) = read_digits(i + prefix_len);
                if !digits.is_empty() {
                    push_id(&digits);
                    i = next;
                    continue;
                }
            }
        }
        if ch == '第' {
            let (digits, next) = read_digits(i + 1);
            if !digits.is_empty() {
                let mut tail = next;
                while tail < n && chars[tail].is_whitespace() {
                    tail += 1;
                }
                if tail < n && chars[tail] == '题' {
                    push_id(&digits);
                    i = tail + 1;
                    continue;
                }
            }
        }
        if (ch == 'i' || ch == 'I')
            && i + 1 < n
            && (chars[i + 1] == 'd' || chars[i + 1] == 'D')
            && (i == 0 || !chars[i - 1].is_ascii_alphanumeric())
            && i + 2 < n
            && matches!(chars[i + 2], ':' | '：' | '=' | '#' | '＃')
        {
            let (digits, next) = read_digits(i + 3);
            if !digits.is_empty() {
                push_id(&digits);
                i = next;
                continue;
            }
        }
        i += 1;
    }

    ids
}

fn is_hybrid_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF)
}

fn is_hybrid_cjk_stop(ch: char) -> bool {
    matches!(
        ch,
        '的' | '了'
            | '在'
            | '是'
            | '有'
            | '没'
            | '不'
            | '能'
            | '可'
            | '会'
            | '要'
            | '就'
            | '都'
            | '也'
            | '还'
            | '很'
            | '最'
            | '更'
            | '请'
            | '帮'
            | '我'
            | '你'
            | '他'
            | '她'
            | '它'
            | '这'
            | '那'
            | '哪'
            | '什'
            | '么'
            | '为'
            | '怎'
            | '样'
            | '吗'
            | '呢'
            | '啊'
            | '吧'
            | '里'
            | '中'
            | '上'
            | '下'
            | '与'
            | '和'
            | '及'
            | '或'
            | '但'
            | '而'
            | '并'
            | '把'
            | '被'
            | '对'
            | '给'
            | '让'
            | '向'
            | '从'
            | '到'
            | '题'
            | '库'
            | '目'
            | '解'
            | '析'
            | '答'
            | '案'
            | '编'
            | '号'
            | '问'
            | '看'
            | '一'
            | '个'
            | '些'
            | '所'
            | '关'
            | '于'
            | '否'
            | '好'
            | '做'
    )
}

const ASCII_QUERY_STOPWORDS: &[&str] = &[
    "id", "is", "of", "in", "to", "on", "at", "by", "as", "or", "an", "be", "do", "it", "the",
    "and", "for", "are", "was", "not", "can", "you", "how", "why", "what", "when", "with", "from",
    "this", "that", "have", "about",
];

const CJK_META_STOPWORDS: &[&str] = &[
    "你好", "您好", "谢谢", "详细", "讲解", "说明", "介绍", "总结", "梳理", "分析", "评估", "检查",
    "查找", "找出", "搜索", "检索", "查询", "浏览", "列出", "导入", "导出", "合理", "正常", "完整",
    "获取", "信息", "子集", "全部", "所有", "考点", "重点", "内容", "情况", "记录", "表现",
];

struct HybridQueryTerms {
    ascii: Vec<String>,
    cjk_chunks: Vec<String>,
}

fn extract_hybrid_query_terms(query: &str) -> HybridQueryTerms {
    let mut ascii = Vec::new();
    let mut ascii_seen = HashSet::new();
    let mut cur_ascii = String::new();

    for ch in query.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' || ch == '-' {
            cur_ascii.push(ch.to_ascii_lowercase());
        } else if !cur_ascii.is_empty() {
            let tok = cur_ascii.trim_matches(|c| c == '.' || c == '-' || c == '_');
            if tok.len() >= 2
                && !tok.chars().all(|c| c.is_ascii_digit())
                && !ASCII_QUERY_STOPWORDS.contains(&tok)
                && ascii_seen.insert(tok.to_string())
            {
                ascii.push(tok.to_string());
            }
            cur_ascii.clear();
        }
    }
    if !cur_ascii.is_empty() {
        let tok = cur_ascii.trim_matches(|c| c == '.' || c == '-' || c == '_');
        if tok.len() >= 2
            && !tok.chars().all(|c| c.is_ascii_digit())
            && !ASCII_QUERY_STOPWORDS.contains(&tok)
            && ascii_seen.insert(tok.to_string())
        {
            ascii.push(tok.to_string());
        }
    }

    let mut cjk_chunks = Vec::new();
    let mut cjk_seen = HashSet::new();
    let mut cur_cjk = String::new();
    for ch in query.chars() {
        if is_hybrid_cjk(ch) && !is_hybrid_cjk_stop(ch) {
            cur_cjk.push(ch);
        } else if !cur_cjk.is_empty() {
            let char_len = cur_cjk.chars().count();
            if char_len >= 2
                && !CJK_META_STOPWORDS.contains(&cur_cjk.as_str())
                && cjk_seen.insert(cur_cjk.clone())
            {
                cjk_chunks.push(cur_cjk.clone());
            }
            cur_cjk.clear();
        }
    }
    if !cur_cjk.is_empty() {
        let char_len = cur_cjk.chars().count();
        if char_len >= 2
            && !CJK_META_STOPWORDS.contains(&cur_cjk.as_str())
            && cjk_seen.insert(cur_cjk.clone())
        {
            cjk_chunks.push(cur_cjk);
        }
    }

    HybridQueryTerms { ascii, cjk_chunks }
}

fn score_hybrid_lexical(terms: &HybridQueryTerms, haystack_lower: &str) -> f64 {
    if terms.ascii.is_empty() && terms.cjk_chunks.is_empty() {
        return 0.0;
    }

    let mut total_weight = 0.0_f64;
    let mut matched_weight = 0.0_f64;

    for tok in &terms.ascii {
        total_weight += 3.0;
        if haystack_lower.contains(tok.as_str()) {
            matched_weight += 3.0;
        }
    }

    for chunk in &terms.cjk_chunks {
        let chars: Vec<char> = chunk.chars().collect();
        let w = if chars.len() >= 4 { 3.0 } else { 2.5 };
        total_weight += w;
        if haystack_lower.contains(chunk.as_str()) {
            matched_weight += w;
        } else if chars.len() >= 4 {
            let mut sub_hits = 0usize;
            let mut sub_total = 0usize;
            for win in chars.windows(2) {
                let gram: String = win.iter().collect();
                if CJK_META_STOPWORDS.contains(&gram.as_str()) {
                    continue;
                }
                sub_total += 1;
                if haystack_lower.contains(&gram) {
                    sub_hits += 1;
                }
            }
            if sub_hits > 0 && sub_total > 0 {
                matched_weight += w * ((sub_hits as f64 / sub_total as f64) * 0.85).min(0.85);
            }
        }
    }

    if total_weight <= 1e-9 || matched_weight < 1.2 {
        return 0.0;
    }
    (matched_weight / total_weight).clamp(0.0, 1.0)
}

#[async_trait]
impl SemanticPort for SemanticRepo {
    async fn find_semantic_duplicates(
        &self,
        bank_id: i64,
        threshold: f64,
    ) -> Result<SemanticDedupResult, DomainError> {
        let embedded =
            ensure_embeddings_with_pool(&self.pool, &self.embedder, Some(bank_id), false).await?;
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
        let embedded =
            ensure_embeddings_with_pool(&self.pool, &self.embedder, Some(target.bank_id), false)
                .await?;

        let target_vec = match embedded
            .iter()
            .find(|(id, _, _, _)| *id == question_id)
            .map(|(_, _, _, v)| v.clone())
        {
            Some(v) => v,
            None => {
                let embedder_bg = current_embedder_from(&self.embedder);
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
        let embedder_bg = current_embedder_from(&self.embedder);
        let query_owned = trimmed.to_string();
        let query_vec = tokio::task::spawn_blocking(move || embedder_bg.embed(&query_owned))
            .await
            .map_err(|e| DomainError::Database(format!("计算查询向量失败: {e}")))?;
        let embedded =
            ensure_embeddings_with_pool(&self.pool, &self.embedder, bank_id, false).await?;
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
        let vec_floor = if is_dense_bert { 0.42 } else { 0.28 };

        let query_owned = trimmed.to_string();
        let embedder_bg = active_embedder.clone();
        let query_vec = tokio::task::spawn_blocking(move || embedder_bg.embed(&query_owned))
            .await
            .map_err(|e| DomainError::Database(format!("计算混合检索查询向量失败: {e}")))?;

        let terms = extract_hybrid_query_terms(trimmed);
        let embedded =
            ensure_embeddings_with_pool(&self.pool, &self.embedder, bank_id, true).await?;

        let mut scored: Vec<(i64, f64)> = Vec::new();
        for (id, _, searchable, vec) in &embedded {
            if seen_ids.contains(id) {
                continue;
            }
            let vec_sim = cosine_similarity(&query_vec, vec);
            let haystack_lower = searchable.to_lowercase();
            let lex_score = score_hybrid_lexical(&terms, &haystack_lower);

            let combined = if lex_score > 0.0 && vec_sim >= vec_floor * 0.65 {
                (0.55 * lex_score + 0.45 * vec_sim).clamp(0.0, 0.99)
            } else if lex_score >= 0.30 {
                (0.48 + 0.46 * lex_score).min(0.95)
            } else if vec_sim >= vec_floor {
                vec_sim
            } else {
                0.0
            };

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
