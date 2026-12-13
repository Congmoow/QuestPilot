//! 本地离线轻量向量嵌入与语义检索引擎（`qp-embed`）。
//!
//! 默认采用确定性多粒度特征哈希（CJK 字符 1/2/3-gram + 英文词元 + 词缀 n-gram）投影至
//! 256 维 L2 归一化稠密向量（每题仅占 1024 字节 SQLite BLOB），零外部模型下载、毫秒级响应；
//! 并通过 [`EmbeddingProvider`] Trait 隔离抽象，支持按需启用 `local-onnx`（`fastembed-rs`）或远端后端。

pub mod eval;
#[cfg(feature = "local-bert")]
pub mod local_bert;

use qp_domain::{SemanticDedupResult, SemanticDuplicateGroup};

pub const DEFAULT_EMBEDDING_DIM: usize = 256;
pub const LOCAL_MODEL_ID: &str = "qp-local-ngram-v2";

/// 按需下载的官方中文+中英混合语义模型标识与校验元数据（`BAAI/bge-small-zh-v1.5`）。
pub const BGE_SMALL_ZH_BACKEND_KEY: &str = "bge-small-zh-v1.5";
pub const BGE_SMALL_ZH_MODEL_ID: &str = "local-bert:BAAI/bge-small-zh-v1.5";
pub const BGE_SMALL_ZH_DIM: usize = 512;
pub const BGE_SMALL_ZH_HF_REPO: &str = "BAAI/bge-small-zh-v1.5";
pub const BGE_SMALL_ZH_HF_REV: &str = "7999e1d3359715c523056ef9478215996d62a620";

#[derive(Debug, Clone, Copy)]
pub struct ModelArtifactSpec {
    pub filename: &'static str,
    pub expected_bytes: u64,
    pub sha256_hex: &'static str,
}

pub const BGE_SMALL_ZH_ARTIFACTS: &[ModelArtifactSpec] = &[
    ModelArtifactSpec {
        filename: "config.json",
        expected_bytes: 776,
        sha256_hex: "3853a7979202c348751b753e36f579c41d8da7d36af617d3d907e1fc9b441f2a",
    },
    ModelArtifactSpec {
        filename: "tokenizer.json",
        expected_bytes: 439_125,
        sha256_hex: "48cea5d44424912a6fd1ea647bf4fe50b55ab8b1e5879c3275f80e339e8fae26",
    },
    ModelArtifactSpec {
        filename: "model.safetensors",
        expected_bytes: 95_827_648,
        sha256_hex: "354763b9b1357bc9c44f62c6be2276321081ed2567773608c0d0785b61d5a026",
    },
];

pub const BGE_SMALL_ZH_TOTAL_BYTES: u64 = 776 + 439_125 + 95_827_648;

/// 嵌入向量提供者抽象接口，允许无缝切换本地轻量模型、ONNX 本地语义模型或远端模型。
pub trait EmbeddingProvider: Send + Sync {
    fn model_id(&self) -> &str;
    fn dimension(&self) -> usize;
    fn embed(&self, text: &str) -> Vec<f32>;

    /// 批量编码文本列表；ONNX / 远端后端可覆写以利用批量向量化推理吞吐。
    fn embed_batch(&self, texts: &[&str]) -> Vec<Vec<f32>> {
        texts.iter().map(|t| self.embed(t)).collect()
    }
}

/// 面向中英混合题干的本地确定性 n-gram 稠密向量编码器。
#[derive(Debug, Clone)]
pub struct LocalNgramEmbedder {
    dim: usize,
}

impl Default for LocalNgramEmbedder {
    fn default() -> Self {
        Self {
            dim: DEFAULT_EMBEDDING_DIM,
        }
    }
}

impl LocalNgramEmbedder {
    pub fn new(dim: usize) -> Self {
        Self { dim: dim.max(32) }
    }
}

impl EmbeddingProvider for LocalNgramEmbedder {
    fn model_id(&self) -> &str {
        LOCAL_MODEL_ID
    }

    fn dimension(&self) -> usize {
        self.dim
    }

    fn embed(&self, text: &str) -> Vec<f32> {
        let mut vec = vec![0.0_f32; self.dim];
        let cleaned = normalize_for_embedding(text);
        if cleaned.is_empty() {
            return vec;
        }

        // 1. 英文/数字词元（权重 2.2，精准覆盖专业缩写、公式变量与英文术语）
        for token in extract_ascii_tokens(&cleaned) {
            add_hashed_feature(&mut vec, "tok:", &token, 2.2);
            let tchars: Vec<char> = token.chars().collect();
            if tchars.len() >= 4 {
                for win in tchars.windows(3) {
                    let gram: String = win.iter().collect();
                    add_hashed_feature(&mut vec, "en3:", &gram, 0.8);
                }
            }
        }

        // 2. CJK 实义字符 1/2/3-gram（剔除高频虚词，兼顾中文改写召回与区分度）
        let cjk_chars: Vec<char> = cleaned
            .chars()
            .filter(|c| is_cjk(*c) && !is_cjk_stop_char(*c))
            .collect();
        for &ch in &cjk_chars {
            let mut buf = [0_u8; 4];
            add_hashed_feature(&mut vec, "c1:", ch.encode_utf8(&mut buf), 1.3);
        }
        for win in cjk_chars.windows(2) {
            let gram: String = win.iter().collect();
            add_hashed_feature(&mut vec, "c2:", &gram, 1.5);
        }
        for win in cjk_chars.windows(3) {
            let gram: String = win.iter().collect();
            add_hashed_feature(&mut vec, "c3:", &gram, 0.9);
        }

        l2_normalize(&mut vec);
        vec
    }
}

fn normalize_for_embedding(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = true;
    for ch in input.chars() {
        if ch.is_alphanumeric() || is_cjk(ch) {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_string()
}

fn is_cjk(ch: char) -> bool {
    matches!(
        ch as u32,
        0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF
    )
}

fn is_cjk_stop_char(ch: char) -> bool {
    matches!(
        ch,
        '的' | '了'
            | '在'
            | '是'
            | '请'
            | '问'
            | '为'
            | '中'
            | '下'
            | '里'
            | '与'
            | '和'
            | '及'
            | '其'
            | '之'
            | '以'
            | '呢'
            | '吗'
            | '么'
            | '啊'
            | '吧'
            | '着'
            | '过'
            | '将'
            | '把'
    )
}

fn extract_ascii_tokens(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            current.push(ch);
        } else if !current.is_empty() {
            tokens.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn add_hashed_feature(vec: &mut [f32], prefix: &str, feature: &str, weight: f32) {
    let mut hasher = blake3::Hasher::new();
    hasher.update(prefix.as_bytes());
    hasher.update(feature.as_bytes());
    let hash = hasher.finalize();
    let bytes = hash.as_bytes();
    let idx = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize % vec.len();
    let sign = if bytes[4] & 1 == 0 { 1.0_f32 } else { -1.0_f32 };
    vec[idx] += sign * weight;
}

pub fn l2_normalize(vec: &mut [f32]) {
    let norm = vec.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm > 1e-8 {
        for v in vec.iter_mut() {
            *v /= norm;
        }
    }
}

/// 将 `f32` 向量编码为紧凑小端字节串供 SQLite `BLOB` 存储。
pub fn encode_vector_blob(vec: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vec.len() * 4);
    for &v in vec {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// 从 SQLite `BLOB` 解码 `f32` 向量。
pub fn decode_vector_blob(blob: &[u8]) -> Vec<f32> {
    let (chunks, _) = blob.as_chunks::<4>();
    chunks
        .iter()
        .map(|chunk| f32::from_le_bytes(*chunk))
        .collect()
}

/// 计算两个 L2 归一化向量的余弦相似度（范围 `[-1.0, 1.0]`）。
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f64 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let mut dot = 0.0_f64;
    let mut na = 0.0_f64;
    let mut nb = 0.0_f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let xf = f64::from(x);
        let yf = f64::from(y);
        dot += xf * yf;
        na += xf * xf;
        nb += yf * yf;
    }
    let denom = na.sqrt() * nb.sqrt();
    if denom <= 1e-12 {
        0.0
    } else {
        (dot / denom).clamp(-1.0, 1.0)
    }
}

/// 语义查重输入条目（已按 `created_at ASC, id ASC` 排序）。
pub struct EmbeddingItem {
    pub id: i64,
    pub content: String,
    pub vector: Vec<f32>,
}

/// 基于贪心簇聚类找出一组题目中的语义相似重复项（每组保留最早条目 `keep_id`）。
pub fn find_semantic_duplicates(items: &[EmbeddingItem], threshold: f64) -> SemanticDedupResult {
    let safe_threshold = threshold.clamp(0.5, 0.99);
    let mut assigned = vec![false; items.len()];
    let mut groups = Vec::new();

    for i in 0..items.len() {
        if assigned[i] {
            continue;
        }
        let mut dup_ids = Vec::new();
        let mut sim_sum = 0.0_f64;

        for j in (i + 1)..items.len() {
            if assigned[j] {
                continue;
            }
            let sim = cosine_similarity(&items[i].vector, &items[j].vector);
            if sim >= safe_threshold {
                assigned[j] = true;
                dup_ids.push(items[j].id);
                sim_sum += sim;
            }
        }

        if !dup_ids.is_empty() {
            assigned[i] = true;
            let count = (dup_ids.len() + 1) as i64;
            let avg_similarity = (sim_sum / dup_ids.len() as f64 * 1000.0).round() / 1000.0;
            groups.push(SemanticDuplicateGroup {
                keep_id: items[i].id,
                duplicate_ids: dup_ids,
                sample_content: items[i].content.clone(),
                avg_similarity,
                count,
            });
        }
    }

    groups.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| b.avg_similarity.total_cmp(&a.avg_similarity))
            .then_with(|| a.keep_id.cmp(&b.keep_id))
    });
    let total_duplicate_count = groups.iter().map(|g| g.duplicate_ids.len() as i64).sum();

    SemanticDedupResult {
        groups,
        total_duplicate_count,
        threshold: safe_threshold,
    }
}

/// 检索与目标向量最相似的 Top-K 候选题目（按余弦相似度降序）。
pub fn rank_similar_ids(
    query: &[f32],
    candidates: &[(i64, Vec<f32>)],
    exclude_id: Option<i64>,
    top_k: usize,
    min_similarity: f64,
) -> Vec<(i64, f64)> {
    let mut scored: Vec<(i64, f64)> = candidates
        .iter()
        .filter(|(id, _)| Some(*id) != exclude_id)
        .map(|(id, vec)| (*id, cosine_similarity(query, vec)))
        .filter(|(_, sim)| *sim >= min_similarity)
        .collect();

    scored.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    scored.truncate(top_k);
    scored
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blob_roundtrip_is_lossless() {
        let embedder = LocalNgramEmbedder::default();
        let v = embedder.embed("TCP 协议三次握手建立连接的过程是什么？");
        assert_eq!(v.len(), DEFAULT_EMBEDDING_DIM);
        let blob = encode_vector_blob(&v);
        assert_eq!(blob.len(), DEFAULT_EMBEDDING_DIM * 4);
        let decoded = decode_vector_blob(&blob);
        assert_eq!(v, decoded);
    }

    #[test]
    fn semantic_similarity_ranks_paraphrases_above_unrelated() {
        let embedder = LocalNgramEmbedder::default();
        let q1 = embedder.embed("快速排序在平均情况下的时间复杂度是多少？");
        let q2 = embedder.embed("请问快速排序算法的平均时间复杂度为多少？");
        let q3 = embedder.embed("操作系统中死锁产生的四个必要条件是什么？");

        let sim_close = cosine_similarity(&q1, &q2);
        let sim_far = cosine_similarity(&q1, &q3);
        assert!(
            sim_close > 0.65,
            "expected close paraphrase similarity > 0.65, got {sim_close}"
        );
        assert!(
            sim_close > sim_far + 0.35,
            "close={sim_close}, far={sim_far}"
        );
    }

    #[test]
    fn semantic_dedup_groups_paraphrased_questions() {
        let embedder = LocalNgramEmbedder::default();
        let items = vec![
            EmbeddingItem {
                id: 1,
                content: "栈遵循后进先出 LIFO 原则".into(),
                vector: embedder.embed("栈遵循后进先出 LIFO 原则"),
            },
            EmbeddingItem {
                id: 2,
                content: "栈结构遵循后进先出(LIFO)原则".into(),
                vector: embedder.embed("栈结构遵循后进先出(LIFO)原则"),
            },
            EmbeddingItem {
                id: 3,
                content: "TCP 三次握手建立可靠连接".into(),
                vector: embedder.embed("TCP 三次握手建立可靠连接"),
            },
        ];

        let res = find_semantic_duplicates(&items, 0.7);
        assert_eq!(res.groups.len(), 1);
        assert_eq!(res.groups[0].keep_id, 1);
        assert_eq!(res.groups[0].duplicate_ids, vec![2]);
        assert_eq!(res.total_duplicate_count, 1);
    }
}
