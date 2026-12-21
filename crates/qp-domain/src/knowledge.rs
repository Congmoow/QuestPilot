//! 纯领域知识点自动聚类与 TF-IDF 命名算法（零数据库/IO 依赖）。

use std::collections::{HashMap, HashSet};

use crate::media::strip_media_tokens;

pub const MAX_AUTO_CLUSTERS: usize = 8;
pub const MIN_AUTO_CLUSTERS: usize = 3;

const ZH_EXAM_STOPWORDS: &[&str] = &[
    "下列",
    "以下",
    "关于",
    "描述",
    "正确",
    "错误",
    "属于",
    "哪些",
    "一项",
    "一个",
    "一种",
    "什么",
    "如果",
    "通过",
    "用于",
    "简述",
    "为什么",
    "为何",
    "方法",
    "过程",
    "问题",
    "可以",
    "主要",
    "通常",
    "一般",
    "不会",
    "应该",
    "需要",
    "使用",
    "进行",
    "或者",
    "以及",
    "其中",
    "没有",
    "不是",
    "如何",
    "系统",
    "设计",
    "阶段",
    "操作",
    "常见",
    "常用",
    "准备",
    "这样",
    "能够",
    "时候",
    "因为",
    "所以",
    "但是",
    "而且",
    "并且",
    "同时",
    "之后",
    "之前",
    "为了",
    "导致",
    "产生",
    "表示",
    "称为",
    "包括",
    "包含",
    "具有",
    "特征",
    "情况",
    "方式",
    "作用",
    "影响",
    "有效",
    "显著",
    "不同",
    "相同",
    "比较",
    "相比",
    "更加",
    "容易",
    "避免",
    "防止",
    "提高",
    "降低",
    "减少",
    "增加",
    "增大",
    "较小",
    "较大",
    "小明",
    "小王",
    "小张",
    "工程师",
    "正在",
    "利用",
    "采用",
    "选择",
    "判断",
    "填空",
    "简答",
    "单选题",
    "多选题",
    "判断题",
    "填空题",
    "简答题",
    "答案",
    "解析",
    "说明",
    "解释",
    "说法",
    "观点",
    "特点",
    "原理",
    "基础",
    "基本",
    "概念",
    "定义",
    "应用",
    "实现",
    "分析",
    "处理",
    "计算",
    "结果",
    "数据",
    "时间",
    "空间",
    "大小",
    "数量",
    "尺寸",
    "参数",
    "输入",
    "输出",
    "过程",
    "实践",
    "策略",
    "技术",
    "结构",
    "组件",
    "架构",
    "流程",
    "步骤",
    "任务",
    "目标",
    "领域",
    "样本",
    "部分",
];

const EN_EXAM_STOPWORDS: &[&str] = &[
    "the", "and", "for", "with", "that", "this", "from", "are", "was", "were", "have", "has",
    "not", "can", "will", "into", "when", "what", "which", "where", "how", "why", "true", "false",
    "none", "null", "frac", "lfloor", "rfloor", "lambda", "mathcal", "tilde", "text", "left",
    "right", "sqrt", "cdot", "times", "http", "https", "www", "com", "png", "jpg", "jpeg", "webp",
];

/// 计算两个等长向量的余弦相似度（零范数返回 `0.0`）。
pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f64 {
    let mut dot = 0.0f64;
    let mut na = 0.0f64;
    let mut nb = 0.0f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let xf = x as f64;
        let yf = y as f64;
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

/// 对向量执行 L2 归一化。
pub fn normalize_l2(vec: &[f32]) -> Vec<f32> {
    let norm = vec
        .iter()
        .map(|v| (*v as f64) * (*v as f64))
        .sum::<f64>()
        .sqrt();
    if norm <= 1e-9 {
        return vec.to_vec();
    }
    vec.iter().map(|v| (*v as f64 / norm) as f32).collect()
}

/// 将 `v * weight` 累加到 `acc`。
pub fn add_scaled(acc: &mut [f32], v: &[f32], weight: f32) {
    for (a, b) in acc.iter_mut().zip(v.iter()) {
        *a += *b * weight;
    }
}

/// 提取文本中的候选知识术语（兼顾英文专业词与中文 2~4 字词组，过滤常见考题停用词）。
pub fn extract_candidate_terms(raw_text: &str) -> Vec<String> {
    let cleaned = strip_media_tokens(raw_text);
    // 剔除 LaTeX 命令如 \frac、\mathcal
    let mut no_latex = String::with_capacity(cleaned.len());
    let chars: Vec<char> = cleaned.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' {
            i += 1;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                i += 1;
            }
            no_latex.push(' ');
        } else {
            no_latex.push(chars[i]);
            i += 1;
        }
    }

    let mut terms = Vec::new();
    let mut ascii_buf = String::new();
    let mut zh_buf: Vec<char> = Vec::new();

    let flush_ascii = |buf: &mut String, out: &mut Vec<String>| {
        if buf.len() >= 2 && buf.len() <= 24 {
            let trimmed = buf.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '+');
            let lower = trimmed.to_ascii_lowercase();
            let has_alpha = trimmed.chars().any(|c| c.is_ascii_alphabetic());
            if has_alpha && trimmed.len() >= 2 && !EN_EXAM_STOPWORDS.contains(&lower.as_str()) {
                // 保留大写/驼峰展示，归一化匹配时再转小写
                out.push(trimmed.to_string());
            }
        }
        buf.clear();
    };

    let flush_zh = |buf: &mut Vec<char>, out: &mut Vec<String>| {
        let len = buf.len();
        if len >= 2 {
            // 取 2~4 字窗口，避免单字噪声
            for n in [2usize, 3, 4] {
                if len < n {
                    continue;
                }
                for start in 0..=(len - n) {
                    let gram: String = buf[start..start + n].iter().collect();
                    if !ZH_EXAM_STOPWORDS.contains(&gram.as_str()) {
                        out.push(gram);
                    }
                }
            }
        }
        buf.clear();
    };

    for ch in no_latex.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '+' {
            flush_zh(&mut zh_buf, &mut terms);
            ascii_buf.push(ch);
        } else if ('\u{4E00}'..='\u{9FFF}').contains(&ch) {
            flush_ascii(&mut ascii_buf, &mut terms);
            zh_buf.push(ch);
        } else {
            flush_ascii(&mut ascii_buf, &mut terms);
            flush_zh(&mut zh_buf, &mut terms);
        }
    }
    flush_ascii(&mut ascii_buf, &mut terms);
    flush_zh(&mut zh_buf, &mut terms);
    terms
}

/// 为每个聚类基于簇间 TF-IDF 自动生成清晰、不重复的知识点名称。
pub fn label_clusters_tfidf(cluster_texts: &[Vec<String>], fallback_prefix: &str) -> Vec<String> {
    let k = cluster_texts.len();
    if k == 0 {
        return Vec::new();
    }

    // 统计每个簇内的词频与跨簇文档频
    let mut cluster_tf: Vec<HashMap<String, usize>> = Vec::with_capacity(k);
    let mut canonical_display: HashMap<String, (String, usize)> = HashMap::new();
    let mut doc_freq: HashMap<String, usize> = HashMap::new();

    for docs in cluster_texts {
        let mut tf: HashMap<String, usize> = HashMap::new();
        let mut seen_in_cluster: HashSet<String> = HashSet::new();
        for doc in docs {
            let mut seen_in_doc: HashSet<String> = HashSet::new();
            for term in extract_candidate_terms(doc) {
                let key = term.to_ascii_lowercase();
                // 同题内按去重计数避免长题干刷屏
                if seen_in_doc.insert(key.clone()) {
                    *tf.entry(key.clone()).or_insert(0) += 1;
                    seen_in_cluster.insert(key.clone());
                }
                let entry = canonical_display
                    .entry(key)
                    .or_insert_with(|| (term.clone(), 0));
                entry.1 += 1;
                // 优先保留含大写的专有名词写法（如 CNN / PyTorch / Diffusion）
                let new_has_upper = term.chars().any(|c| c.is_ascii_uppercase());
                let old_has_upper = entry.0.chars().any(|c| c.is_ascii_uppercase());
                if new_has_upper && !old_has_upper {
                    entry.0 = term;
                }
            }
        }
        for key in seen_in_cluster {
            *doc_freq.entry(key).or_insert(0) += 1;
        }
        cluster_tf.push(tf);
    }

    let mut used_labels: HashSet<String> = HashSet::new();
    let mut labels = Vec::with_capacity(k);

    for (idx, tf) in cluster_tf.iter().enumerate() {
        let mut scored: Vec<(String, f64)> = tf
            .iter()
            .map(|(key, &count)| {
                let df = *doc_freq.get(key).unwrap_or(&1) as f64;
                let idf = ((1.0 + k as f64) / (1.0 + df)).ln() + 0.35;
                let display = canonical_display
                    .get(key)
                    .map(|(s, _)| s.as_str())
                    .unwrap_or(key.as_str());
                let is_ascii_tech = display.is_ascii()
                    && (display.chars().any(|c| c.is_ascii_uppercase()) || display.len() >= 3);
                let char_len = display.chars().count();
                let length_bonus = if is_ascii_tech {
                    1.35
                } else if char_len == 2 || char_len == 3 {
                    1.15
                } else {
                    1.0
                };
                (key.clone(), (count as f64) * idf * length_bonus)
            })
            .collect();

        scored.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });

        let mut picked: Vec<String> = Vec::new();
        for (key, _score) in scored {
            let display = canonical_display
                .get(&key)
                .map(|(s, _)| s.clone())
                .unwrap_or(key.clone());
            // 跳过与已选词互为子串的冗余词（如同时出现 "卷积" 与 "卷积神经"）
            let overlaps = picked.iter().any(|p| {
                let pl = p.to_ascii_lowercase();
                let dl = display.to_ascii_lowercase();
                pl.contains(&dl) || dl.contains(&pl)
            });
            if overlaps {
                continue;
            }
            picked.push(display);
            if picked.len() >= 2 {
                break;
            }
        }

        let mut candidate = if picked.is_empty() {
            format!("{fallback_prefix} 专题 {}", idx + 1)
        } else {
            picked.join(" · ")
        };

        if !used_labels.insert(candidate.to_ascii_lowercase()) {
            candidate = format!("{candidate} ({})", idx + 1);
            used_labels.insert(candidate.to_ascii_lowercase());
        }
        labels.push(candidate);
    }

    labels
}

/// 确定性余弦 K-Means++ 聚类（对 L2 归一化向量执行，不引入随机抖动）。
pub fn cluster_embeddings_deterministic(vectors: &[Vec<f32>], k: usize) -> Vec<usize> {
    let n = vectors.len();
    if n == 0 {
        return Vec::new();
    }
    let k = k.clamp(1, n);
    if k == 1 {
        return vec![0; n];
    }

    let normalized: Vec<Vec<f32>> = vectors.iter().map(|v| normalize_l2(v)).collect();
    let dim = normalized[0].len();
    if dim == 0 {
        return (0..n).map(|i| i % k).collect();
    }

    // 确定性最远点初始化（K-Means++ 确定性版本）
    let mut centroids: Vec<Vec<f32>> = Vec::with_capacity(k);
    centroids.push(normalized[0].clone());

    for _ in 1..k {
        let mut best_idx = 0usize;
        let mut best_dist = -1.0f64;
        for (i, vec) in normalized.iter().enumerate() {
            let max_sim = centroids
                .iter()
                .map(|c| cosine_similarity(vec, c))
                .fold(f64::NEG_INFINITY, f64::max);
            let dist = 1.0 - max_sim;
            if dist > best_dist {
                best_dist = dist;
                best_idx = i;
            }
        }
        centroids.push(normalized[best_idx].clone());
    }

    let mut assignments = vec![0usize; n];
    for _iter in 0..12 {
        let mut changed = false;
        for (i, vec) in normalized.iter().enumerate() {
            let mut best_c = 0usize;
            let mut best_sim = f64::NEG_INFINITY;
            for (c_idx, centroid) in centroids.iter().enumerate() {
                let sim = cosine_similarity(vec, centroid);
                if sim > best_sim {
                    best_sim = sim;
                    best_c = c_idx;
                }
            }
            if assignments[i] != best_c {
                assignments[i] = best_c;
                changed = true;
            }
        }
        if !changed {
            break;
        }

        let mut sums = vec![vec![0.0f32; dim]; k];
        let mut counts = vec![0usize; k];
        for (i, &c_idx) in assignments.iter().enumerate() {
            add_scaled(&mut sums[c_idx], &normalized[i], 1.0);
            counts[c_idx] += 1;
        }
        for c_idx in 0..k {
            if counts[c_idx] > 0 {
                centroids[c_idx] = normalize_l2(&sums[c_idx]);
            }
        }
    }

    assignments
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tfidf_cluster_labeling_filters_exam_stopwords_and_surfaces_domain_terms() {
        let clusters = vec![
            vec![
                "下列关于 CNN 卷积神经网络与感受野的描述中正确的一项是？".to_string(),
                "增大卷积核尺寸或空洞率可以扩大 CNN 感受野。".to_string(),
            ],
            vec![
                "在 Diffusion 扩散模型的前向加噪过程中，图像逼近高斯分布。".to_string(),
                "关于 Stable Diffusion 的潜空间扩散去噪过程描述正确的是？".to_string(),
            ],
            vec![
                "在 PyTorch 中调用 optimizer.zero_grad() 与 backward() 计算梯度。".to_string(),
                "在 PyTorch 评估模式下调用 model.eval() 关闭 Dropout。".to_string(),
            ],
        ];
        let labels = label_clusters_tfidf(&clusters, "深度学习");
        assert_eq!(labels.len(), 3);
        assert!(
            labels[0].contains("CNN") || labels[0].contains("感受野") || labels[0].contains("卷积"),
            "unexpected label[0]: {}",
            labels[0]
        );
        assert!(
            labels[1].contains("Diffusion") || labels[1].contains("扩散"),
            "unexpected label[1]: {}",
            labels[1]
        );
        assert!(
            labels[2].contains("PyTorch"),
            "unexpected label[2]: {}",
            labels[2]
        );
        for label in &labels {
            assert!(!label.contains("下列") && !label.contains("正确"));
        }
    }

    #[test]
    fn deterministic_cosine_clustering_separates_orthogonal_topics() {
        let vectors = vec![
            vec![1.0, 0.0, 0.0],
            vec![0.95, 0.05, 0.0],
            vec![0.0, 1.0, 0.0],
            vec![0.05, 0.95, 0.0],
            vec![0.0, 0.0, 1.0],
            vec![0.0, 0.05, 0.95],
        ];
        let clusters = cluster_embeddings_deterministic(&vectors, 3);
        assert_eq!(clusters.len(), 6);
        assert_eq!(clusters[0], clusters[1]);
        assert_eq!(clusters[2], clusters[3]);
        assert_eq!(clusters[4], clusters[5]);
        assert_ne!(clusters[0], clusters[2]);
        assert_ne!(clusters[2], clusters[4]);
        assert_ne!(clusters[0], clusters[4]);
    }
}
