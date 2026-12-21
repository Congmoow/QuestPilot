use std::collections::{BTreeMap, HashMap, HashSet};

use qp_domain::{
    AutoKnowledgeAssignment, AutoKnowledgeResult, BankKnowledgeOverview, DomainError, ErrorCode,
    KnowledgePoint, QuestionKnowledgeLink, strip_media_tokens, update_bkt_mastery,
};
use qp_embed::cosine_similarity;
use sqlx::Row;

use crate::store::{SqliteStore, record_change_tx};

const BKT_INITIAL_MASTERY: f64 = 0.2;
const MAX_AUTO_CLUSTERS: usize = 8;
const MIN_AUTO_CLUSTERS: usize = 3;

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

fn normalize_l2(vec: &[f32]) -> Vec<f32> {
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

fn add_scaled(acc: &mut [f32], v: &[f32], weight: f32) {
    for (a, b) in acc.iter_mut().zip(v.iter()) {
        *a += *b * weight;
    }
}

/// 按历史 `attempts` 顺序重放题库内所有知识点的 BKT 掌握度（`mastery_states`）。
pub(crate) async fn replay_bank_bkt_mastery_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    bank_id: i64,
) -> Result<i64, DomainError> {
    let kp_ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM knowledge_points WHERE bank_id = ?1 ORDER BY id ASC")
            .bind(bank_id)
            .fetch_all(&mut **tx)
            .await
            .map_err(|e| DomainError::Database(format!("读取题库知识点列表失败: {e}")))?;

    if kp_ids.is_empty() {
        return Ok(0);
    }

    let rows = sqlx::query(
        "SELECT qkp.kp_id, a.grade
         FROM question_knowledge_points qkp
         INNER JOIN knowledge_points kp ON kp.id = qkp.kp_id
         INNER JOIN questions q ON q.id = qkp.question_id AND q.deleted_at IS NULL
         INNER JOIN attempts a ON a.question_id = qkp.question_id
         WHERE kp.bank_id = ?1
           AND a.grade IN ('correct', 'partial', 'incorrect')
         ORDER BY a.answered_at ASC, a.id ASC",
    )
    .bind(bank_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(|e| DomainError::Database(format!("读取知识点历史作答失败: {e}")))?;

    let mut state_by_kp: HashMap<i64, (f64, i64)> = HashMap::with_capacity(kp_ids.len());
    for &kp_id in &kp_ids {
        state_by_kp.insert(kp_id, (BKT_INITIAL_MASTERY, 0));
    }

    for row in rows {
        let kp_id: i64 = row.get("kp_id");
        let grade: String = row.get("grade");
        let is_correct = grade == "correct";
        if let Some((p_mastered, evidence_count)) = state_by_kp.get_mut(&kp_id) {
            *p_mastered = update_bkt_mastery(*p_mastered, is_correct);
            *evidence_count += 1;
        }
    }

    for &kp_id in &kp_ids {
        let (p_mastered, evidence_count) = state_by_kp
            .get(&kp_id)
            .copied()
            .unwrap_or((BKT_INITIAL_MASTERY, 0));
        sqlx::query(
            "INSERT INTO mastery_states (kp_id, p_mastered, evidence_count, updated_at)
             VALUES (?1, ?2, ?3, datetime('now'))
             ON CONFLICT(kp_id) DO UPDATE SET
               p_mastered = excluded.p_mastered,
               evidence_count = excluded.evidence_count,
               updated_at = datetime('now')",
        )
        .bind(kp_id)
        .bind(p_mastered)
        .bind(evidence_count)
        .execute(&mut **tx)
        .await
        .map_err(|e| DomainError::Database(format!("回算知识点 BKT 掌握度失败: {e}")))?;
    }

    Ok(kp_ids.len() as i64)
}

/// 提取文本中的候选知识术语（兼顾英文专业词与中文 2~4 字词组，过滤常见考题停用词）。
pub(crate) fn extract_candidate_terms(raw_text: &str) -> Vec<String> {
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
pub(crate) fn label_clusters_tfidf(
    cluster_texts: &[Vec<String>],
    fallback_prefix: &str,
) -> Vec<String> {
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
pub(crate) fn cluster_embeddings_deterministic(vectors: &[Vec<f32>], k: usize) -> Vec<usize> {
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
                .map(|c| cosine_similarity(vec, c) as f64)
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

impl SqliteStore {
    pub(crate) async fn rename_knowledge_point_impl(
        &self,
        id: i64,
        name: &str,
    ) -> Result<KnowledgePoint, DomainError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(DomainError::validation(
                ErrorCode::ValidationFailed,
                "知识点名称不能为空",
            ));
        }

        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启重命名知识点事务失败: {e}")))?;

        let existing = sqlx::query(
            "SELECT id, bank_id, parent_id, created_at FROM knowledge_points WHERE id = ?1",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("查询知识点失败: {e}")))?;
        let Some(row) = existing else {
            return Err(DomainError::not_found(
                ErrorCode::ValidationFailed,
                "知识点不存在",
            ));
        };
        let bank_id: i64 = row.get("bank_id");
        let parent_id: Option<i64> = row.get("parent_id");
        let created_at: String = row.get("created_at");

        let dup_exists: i64 = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM knowledge_points WHERE bank_id = ?1 AND lower(name) = lower(?2) AND id != ?3)",
        )
        .bind(bank_id)
        .bind(trimmed)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("校验重名知识点失败: {e}")))?;
        if dup_exists == 1 {
            return Err(DomainError::validation(
                ErrorCode::ValidationFailed,
                "同题库下已存在同名知识点，请直接使用合并功能或更换名称",
            ));
        }

        sqlx::query("UPDATE knowledge_points SET name = ?1, source = 'manual' WHERE id = ?2")
            .bind(trimmed)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("更新知识点名称失败: {e}")))?;

        let change = record_change_tx(&mut tx, "knowledge_points", id, "update").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交重命名知识点事务失败: {e}")))?;
        self.publish_changes(vec![change]);

        Ok(KnowledgePoint {
            id,
            bank_id,
            parent_id,
            name: trimmed.to_string(),
            source: "manual".to_string(),
            created_at,
        })
    }

    pub(crate) async fn merge_knowledge_points_impl(
        &self,
        source_id: i64,
        target_id: i64,
    ) -> Result<KnowledgePoint, DomainError> {
        if source_id == target_id {
            return Err(DomainError::validation(
                ErrorCode::ValidationFailed,
                "源知识点与目标知识点不能相同",
            ));
        }

        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启合并知识点事务失败: {e}")))?;

        let src_bank: Option<i64> =
            sqlx::query_scalar("SELECT bank_id FROM knowledge_points WHERE id = ?1")
                .bind(source_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(e.to_string()))?;
        let dst_row = sqlx::query(
            "SELECT id, bank_id, parent_id, name, created_at FROM knowledge_points WHERE id = ?1",
        )
        .bind(target_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(e.to_string()))?;

        let (Some(src_bank_id), Some(dst)) = (src_bank, dst_row) else {
            return Err(DomainError::validation(
                ErrorCode::ValidationFailed,
                "指定的知识点不存在",
            ));
        };
        let dst_bank_id: i64 = dst.get("bank_id");
        if src_bank_id != dst_bank_id {
            return Err(DomainError::validation(
                ErrorCode::ValidationFailed,
                "仅支持合并同一题库下的知识点",
            ));
        }

        // 将源知识点下的题目归属迁移至目标知识点并升级为 manual 保护
        sqlx::query(
            "INSERT INTO question_knowledge_points (question_id, kp_id, source)
             SELECT question_id, ?1, 'manual'
             FROM question_knowledge_points
             WHERE kp_id = ?2
             ON CONFLICT(question_id, kp_id) DO UPDATE SET source = 'manual'",
        )
        .bind(target_id)
        .bind(source_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(format!("迁移知识点题目关联失败: {e}")))?;

        sqlx::query("UPDATE knowledge_points SET source = 'manual' WHERE id = ?1")
            .bind(target_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("更新目标知识点来源失败: {e}")))?;

        sqlx::query("DELETE FROM knowledge_points WHERE id = ?1")
            .bind(source_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("删除已合并的源知识点失败: {e}")))?;

        replay_bank_bkt_mastery_tx(&mut tx, dst_bank_id).await?;

        let c1 = record_change_tx(&mut tx, "knowledge_points", source_id, "delete").await?;
        let c2 = record_change_tx(&mut tx, "knowledge_points", target_id, "update").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交合并知识点事务失败: {e}")))?;
        self.publish_changes(vec![c1, c2]);

        Ok(KnowledgePoint {
            id: target_id,
            bank_id: dst_bank_id,
            parent_id: dst.get("parent_id"),
            name: dst.get("name"),
            source: "manual".to_string(),
            created_at: dst.get("created_at"),
        })
    }

    pub(crate) async fn list_bank_question_knowledge_links_impl(
        &self,
        bank_id: i64,
    ) -> Result<Vec<QuestionKnowledgeLink>, DomainError> {
        let rows = sqlx::query(
            "SELECT qkp.question_id, qkp.kp_id, kp.name AS kp_name, qkp.source
             FROM question_knowledge_points qkp
             INNER JOIN knowledge_points kp ON kp.id = qkp.kp_id
             INNER JOIN questions q ON q.id = qkp.question_id AND q.deleted_at IS NULL
             WHERE kp.bank_id = ?1
             ORDER BY qkp.question_id ASC, kp.id ASC",
        )
        .bind(bank_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("查询题库题目知识点关联失败: {e}")))?;

        Ok(rows
            .into_iter()
            .map(|r| QuestionKnowledgeLink {
                question_id: r.get("question_id"),
                kp_id: r.get("kp_id"),
                kp_name: r.get("kp_name"),
                source: r.get("source"),
            })
            .collect())
    }

    pub(crate) async fn get_bank_knowledge_overview_impl(
        &self,
        bank_id: i64,
    ) -> Result<BankKnowledgeOverview, DomainError> {
        let total_questions: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM questions WHERE bank_id = ?1 AND deleted_at IS NULL",
        )
        .bind(bank_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("统计题库题目数失败: {e}")))?;

        let linked_questions: i64 = sqlx::query_scalar(
            "SELECT COUNT(DISTINCT q.id)
             FROM questions q
             INNER JOIN question_knowledge_points qkp ON qkp.question_id = q.id
             INNER JOIN knowledge_points kp ON kp.id = qkp.kp_id AND kp.bank_id = q.bank_id
             WHERE q.bank_id = ?1 AND q.deleted_at IS NULL",
        )
        .bind(bank_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("统计已归类题目数失败: {e}")))?;

        let kp_counts = sqlx::query(
            "SELECT source, COUNT(*) AS cnt
             FROM knowledge_points
             WHERE bank_id = ?1
             GROUP BY source",
        )
        .bind(bank_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(format!("统计知识点来源分布失败: {e}")))?;

        let mut manual_point_count = 0i64;
        let mut auto_ai_point_count = 0i64;
        let mut auto_local_point_count = 0i64;
        for row in kp_counts {
            let source: String = row.get("source");
            let cnt: i64 = row.get("cnt");
            match source.as_str() {
                "auto_ai" => auto_ai_point_count += cnt,
                "auto_local" => auto_local_point_count += cnt,
                _ => manual_point_count += cnt,
            }
        }

        Ok(BankKnowledgeOverview {
            bank_id,
            total_questions,
            linked_questions,
            unlinked_questions: (total_questions - linked_questions).max(0),
            manual_point_count,
            auto_ai_point_count,
            auto_local_point_count,
        })
    }

    pub(crate) async fn auto_classify_bank_local_impl(
        &self,
        bank_id: i64,
        force_rebuild: bool,
    ) -> Result<AutoKnowledgeResult, DomainError> {
        let bank_name: Option<String> = sqlx::query_scalar("SELECT name FROM banks WHERE id = ?1")
            .bind(bank_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| DomainError::Database(format!("查询题库失败: {e}")))?;
        let Some(bank_name) = bank_name else {
            return Err(DomainError::not_found(
                ErrorCode::BankNotFound,
                "题库不存在",
            ));
        };

        let embedded = self.ensure_embeddings(Some(bank_id), true).await?;
        if embedded.is_empty() {
            return Ok(AutoKnowledgeResult {
                bank_id,
                mode: "auto_local".to_string(),
                created_points: 0,
                linked_questions: 0,
                skipped_manual_questions: 0,
                replayed_points: 0,
            });
        }

        // 读取当前知识点与已有归属
        let existing_kps = sqlx::query(
            "SELECT id, name, source FROM knowledge_points WHERE bank_id = ?1 ORDER BY id ASC",
        )
        .bind(bank_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(e.to_string()))?;

        let existing_links = sqlx::query(
            "SELECT qkp.question_id, qkp.kp_id, qkp.source
             FROM question_knowledge_points qkp
             INNER JOIN knowledge_points kp ON kp.id = qkp.kp_id
             WHERE kp.bank_id = ?1",
        )
        .bind(bank_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DomainError::Database(e.to_string()))?;

        let mut manual_qids: HashSet<i64> = HashSet::new();
        let mut any_linked_qids: HashSet<i64> = HashSet::new();
        let mut qids_by_kp: HashMap<i64, Vec<i64>> = HashMap::new();
        for row in &existing_links {
            let qid: i64 = row.get("question_id");
            let kp_id: i64 = row.get("kp_id");
            let source: String = row.get("source");
            any_linked_qids.insert(qid);
            if source == "manual" {
                manual_qids.insert(qid);
            }
            qids_by_kp.entry(kp_id).or_default().push(qid);
        }

        let emb_by_qid: HashMap<i64, (&str, &Vec<f32>)> = embedded
            .iter()
            .map(|(qid, _stem, searchable, vec)| (*qid, (searchable.as_str(), vec)))
            .collect();

        // 分支 1：已有知识点且非强制重建 -> 仅将未归类题目按向量质心挂靠至现有知识点（0 token 增量）
        if !existing_kps.is_empty() && !force_rebuild {
            let unlinked_qids: Vec<i64> = embedded
                .iter()
                .map(|(qid, _, _, _)| *qid)
                .filter(|qid| !any_linked_qids.contains(qid))
                .collect();

            if unlinked_qids.is_empty() {
                let mut tx = self
                    .pool
                    .begin_with("BEGIN IMMEDIATE")
                    .await
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                let replayed = replay_bank_bkt_mastery_tx(&mut tx, bank_id).await?;
                tx.commit()
                    .await
                    .map_err(|e| DomainError::Database(e.to_string()))?;
                return Ok(AutoKnowledgeResult {
                    bank_id,
                    mode: "auto_local_incremental".to_string(),
                    created_points: 0,
                    linked_questions: 0,
                    skipped_manual_questions: manual_qids.len() as i64,
                    replayed_points: replayed,
                });
            }

            let embedder = self.current_embedder();
            let dim = embedder.dimension();
            let mut centroids: Vec<(i64, Vec<f32>)> = Vec::with_capacity(existing_kps.len());
            for row in &existing_kps {
                let kp_id: i64 = row.get("id");
                let kp_name: String = row.get("name");
                let mut acc = vec![0.0f32; dim];
                let name_vec = embedder.embed(&kp_name);
                if !name_vec.is_empty() {
                    let nvec = normalize_l2(&name_vec);
                    add_scaled(&mut acc, &nvec, 0.5);
                }
                if let Some(qids) = qids_by_kp.get(&kp_id) {
                    for qid in qids {
                        if let Some((_, vec)) = emb_by_qid.get(qid) {
                            add_scaled(&mut acc, &normalize_l2(vec), 1.0);
                        }
                    }
                }
                centroids.push((kp_id, normalize_l2(&acc)));
            }

            let mut tx = self
                .pool
                .begin_with("BEGIN IMMEDIATE")
                .await
                .map_err(|e| DomainError::Database(e.to_string()))?;

            let mut linked_count = 0i64;
            for qid in unlinked_qids {
                if manual_qids.contains(&qid) {
                    continue;
                }
                let Some((_, qvec)) = emb_by_qid.get(&qid) else {
                    continue;
                };
                let norm_q = normalize_l2(qvec);
                let best_kp = centroids
                    .iter()
                    .max_by(|a, b| {
                        cosine_similarity(&norm_q, &a.1)
                            .partial_cmp(&cosine_similarity(&norm_q, &b.1))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .map(|(id, _)| *id);
                if let Some(kp_id) = best_kp {
                    sqlx::query(
                        "INSERT OR IGNORE INTO question_knowledge_points (question_id, kp_id, source)
                         VALUES (?1, ?2, 'auto_local')",
                    )
                    .bind(qid)
                    .bind(kp_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| DomainError::Database(format!("增量归类题目失败: {e}")))?;
                    linked_count += 1;
                }
            }

            let replayed = replay_bank_bkt_mastery_tx(&mut tx, bank_id).await?;
            let change = record_change_tx(&mut tx, "knowledge_points", bank_id, "update").await?;
            tx.commit()
                .await
                .map_err(|e| DomainError::Database(e.to_string()))?;
            self.publish_changes(vec![change]);

            return Ok(AutoKnowledgeResult {
                bank_id,
                mode: "auto_local_incremental".to_string(),
                created_points: 0,
                linked_questions: linked_count,
                skipped_manual_questions: manual_qids.len() as i64,
                replayed_points: replayed,
            });
        }

        // 分支 2：首次本地聚类或强制重建（仅清理非 manual 自动项，绝不动 manual 知识点与归属）
        let target_items: Vec<(i64, String, Vec<f32>)> = embedded
            .into_iter()
            .filter(|(qid, _, _, _)| !manual_qids.contains(qid))
            .map(|(qid, _stem, searchable, vec)| (qid, searchable, vec))
            .collect();

        if target_items.is_empty() {
            let mut tx = self
                .pool
                .begin_with("BEGIN IMMEDIATE")
                .await
                .map_err(|e| DomainError::Database(e.to_string()))?;
            let replayed = replay_bank_bkt_mastery_tx(&mut tx, bank_id).await?;
            tx.commit()
                .await
                .map_err(|e| DomainError::Database(e.to_string()))?;
            return Ok(AutoKnowledgeResult {
                bank_id,
                mode: "auto_local".to_string(),
                created_points: 0,
                linked_questions: 0,
                skipped_manual_questions: manual_qids.len() as i64,
                replayed_points: replayed,
            });
        }

        let n = target_items.len();
        let k = if n <= 2 {
            1
        } else {
            (((n as f64) / 2.5).sqrt().round() as usize)
                .clamp(MIN_AUTO_CLUSTERS, MAX_AUTO_CLUSTERS)
                .min(n)
        };
        let vectors: Vec<Vec<f32>> = target_items.iter().map(|(_, _, v)| v.clone()).collect();
        let cluster_ids = cluster_embeddings_deterministic(&vectors, k);

        let mut grouped: BTreeMap<usize, Vec<(i64, String)>> = BTreeMap::new();
        for ((qid, text, _), cid) in target_items.into_iter().zip(cluster_ids) {
            grouped.entry(cid).or_default().push((qid, text));
        }

        let cluster_entries: Vec<Vec<(i64, String)>> = grouped.into_values().collect();
        let cluster_texts: Vec<Vec<String>> = cluster_entries
            .iter()
            .map(|items| items.iter().map(|(_, t)| t.clone()).collect())
            .collect();
        let labels = label_clusters_tfidf(&cluster_texts, &bank_name);

        let assignments: Vec<AutoKnowledgeAssignment> = labels
            .into_iter()
            .zip(cluster_entries)
            .map(|(kp_name, items)| AutoKnowledgeAssignment {
                kp_name,
                question_ids: items.into_iter().map(|(qid, _)| qid).collect(),
            })
            .collect();

        self.apply_taxonomy_with_source(bank_id, &assignments, true, "auto_local")
            .await
    }

    pub(crate) async fn apply_ai_knowledge_taxonomy_impl(
        &self,
        bank_id: i64,
        assignments: &[AutoKnowledgeAssignment],
        replace_auto: bool,
    ) -> Result<AutoKnowledgeResult, DomainError> {
        self.apply_taxonomy_with_source(bank_id, assignments, replace_auto, "auto_ai")
            .await
    }

    async fn apply_taxonomy_with_source(
        &self,
        bank_id: i64,
        assignments: &[AutoKnowledgeAssignment],
        replace_auto: bool,
        auto_source: &str,
    ) -> Result<AutoKnowledgeResult, DomainError> {
        let mut tx = self
            .pool
            .begin_with("BEGIN IMMEDIATE")
            .await
            .map_err(|e| DomainError::Database(format!("开启应用知识点归类事务失败: {e}")))?;

        let bank_ok: i64 = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM banks WHERE id = ?1)")
            .bind(bank_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        if bank_ok == 0 {
            return Err(DomainError::not_found(
                ErrorCode::BankNotFound,
                "题库不存在",
            ));
        }

        // 所有属于本库的有效题目 ID
        let valid_qids: HashSet<i64> = sqlx::query_scalar(
            "SELECT id FROM questions WHERE bank_id = ?1 AND deleted_at IS NULL",
        )
        .bind(bank_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(e.to_string()))?
        .into_iter()
        .collect();

        // 严格保护人工编辑过的题目归属：任何含 manual 关联的题目不予覆盖
        let manual_qids: HashSet<i64> = sqlx::query_scalar(
            "SELECT DISTINCT qkp.question_id
             FROM question_knowledge_points qkp
             INNER JOIN knowledge_points kp ON kp.id = qkp.kp_id
             WHERE kp.bank_id = ?1 AND qkp.source = 'manual'",
        )
        .bind(bank_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| DomainError::Database(e.to_string()))?
        .into_iter()
        .collect();

        if replace_auto {
            // 仅清除非 manual 题目上的自动关联
            sqlx::query(
                "DELETE FROM question_knowledge_points
                 WHERE kp_id IN (SELECT id FROM knowledge_points WHERE bank_id = ?1)
                   AND source != 'manual'
                   AND question_id NOT IN (
                     SELECT qkp2.question_id
                     FROM question_knowledge_points qkp2
                     INNER JOIN knowledge_points kp2 ON kp2.id = qkp2.kp_id
                     WHERE kp2.bank_id = ?1 AND qkp2.source = 'manual'
                   )",
            )
            .bind(bank_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("清理旧自动知识点关联失败: {e}")))?;

            // 清理没有任何题目的旧自动知识点，保留全部 manual 知识点
            sqlx::query(
                "DELETE FROM knowledge_points
                 WHERE bank_id = ?1
                   AND source != 'manual'
                   AND id NOT IN (SELECT DISTINCT kp_id FROM question_knowledge_points)",
            )
            .bind(bank_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(format!("清理孤立自动知识点失败: {e}")))?;
        }

        // 建立现有知识点名称映射（忽略大小写）
        let mut kp_id_by_lower: HashMap<String, i64> = HashMap::new();
        let existing_rows = sqlx::query("SELECT id, name FROM knowledge_points WHERE bank_id = ?1")
            .bind(bank_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| DomainError::Database(e.to_string()))?;
        for row in existing_rows {
            let id: i64 = row.get("id");
            let name: String = row.get("name");
            kp_id_by_lower.insert(name.trim().to_ascii_lowercase(), id);
        }

        let mut created_points = 0i64;
        let mut linked_qids: HashSet<i64> = HashSet::new();
        let mut skipped_manual: HashSet<i64> = HashSet::new();

        for group in assignments {
            let kp_name = group.kp_name.trim();
            if kp_name.is_empty() {
                continue;
            }
            let valid_targets: Vec<i64> = group
                .question_ids
                .iter()
                .copied()
                .filter(|qid| {
                    if !valid_qids.contains(qid) {
                        return false;
                    }
                    if manual_qids.contains(qid) {
                        skipped_manual.insert(*qid);
                        return false;
                    }
                    true
                })
                .collect();
            if valid_targets.is_empty() {
                continue;
            }

            let lower_key = kp_name.to_ascii_lowercase();
            let kp_id = if let Some(&existing_id) = kp_id_by_lower.get(&lower_key) {
                existing_id
            } else {
                let res = sqlx::query(
                    "INSERT INTO knowledge_points (bank_id, parent_id, name, source, created_at)
                     VALUES (?1, NULL, ?2, ?3, datetime('now'))",
                )
                .bind(bank_id)
                .bind(kp_name)
                .bind(auto_source)
                .execute(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(format!("写入自动知识点失败: {e}")))?;
                let new_id = res.last_insert_rowid();
                sqlx::query(
                    "INSERT OR IGNORE INTO mastery_states (kp_id, p_mastered, evidence_count, updated_at)
                     VALUES (?1, ?2, 0, datetime('now'))",
                )
                .bind(new_id)
                .bind(BKT_INITIAL_MASTERY)
                .execute(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(e.to_string()))?;
                kp_id_by_lower.insert(lower_key, new_id);
                created_points += 1;
                new_id
            };

            for qid in valid_targets {
                sqlx::query(
                    "INSERT OR IGNORE INTO question_knowledge_points (question_id, kp_id, source)
                     VALUES (?1, ?2, ?3)",
                )
                .bind(qid)
                .bind(kp_id)
                .bind(auto_source)
                .execute(&mut *tx)
                .await
                .map_err(|e| DomainError::Database(format!("写入题目自动归类失败: {e}")))?;
                linked_qids.insert(qid);
            }
        }

        let replayed_points = replay_bank_bkt_mastery_tx(&mut tx, bank_id).await?;
        let change = record_change_tx(&mut tx, "knowledge_points", bank_id, "update").await?;
        tx.commit()
            .await
            .map_err(|e| DomainError::Database(format!("提交自动知识点归纳事务失败: {e}")))?;
        self.publish_changes(vec![change]);

        Ok(AutoKnowledgeResult {
            bank_id,
            mode: auto_source.to_string(),
            created_points,
            linked_questions: linked_qids.len() as i64,
            skipped_manual_questions: skipped_manual.len() as i64,
            replayed_points,
        })
    }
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
        // 绝不包含停用词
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
