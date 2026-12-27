//! 语义查询的纯领域规则。

const NGRAM_VECTOR_FLOOR: f64 = 0.28;
const DENSE_VECTOR_FLOOR: f64 = 0.42;
const LEXICAL_WEIGHT: f64 = 0.55;
const VECTOR_WEIGHT: f64 = 0.45;
const LEXICAL_ONLY_BASE: f64 = 0.48;
const LEXICAL_ONLY_SCALE: f64 = 0.46;
const LEXICAL_ONLY_FLOOR: f64 = 0.30;
const VECTOR_GATE_RATIO: f64 = 0.65;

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

/// 已清洗的混合查询词项。字段保持私有，避免仓储层依赖分词细节。
pub struct HybridQuery {
    ascii: Vec<String>,
    cjk_chunks: Vec<String>,
}

impl HybridQuery {
    pub fn parse(query: &str) -> Self {
        let mut ascii = Vec::new();
        let mut ascii_seen = std::collections::HashSet::new();
        let mut cur_ascii = String::new();
        let mut push_ascii = |raw: &str| {
            let token = raw.trim_matches(|c| c == '.' || c == '-' || c == '_');
            if token.len() >= 2
                && !token.chars().all(|c| c.is_ascii_digit())
                && !ASCII_QUERY_STOPWORDS.contains(&token)
                && ascii_seen.insert(token.to_string())
            {
                ascii.push(token.to_string());
            }
        };
        for ch in query.chars() {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' || ch == '-' {
                cur_ascii.push(ch.to_ascii_lowercase());
            } else if !cur_ascii.is_empty() {
                push_ascii(&cur_ascii);
                cur_ascii.clear();
            }
        }
        if !cur_ascii.is_empty() {
            push_ascii(&cur_ascii);
        }

        let mut cjk_chunks = Vec::new();
        let mut cjk_seen = std::collections::HashSet::new();
        let mut cur_cjk = String::new();
        let mut push_cjk = |chunk: &str| {
            let char_len = chunk.chars().count();
            if char_len >= 2
                && !CJK_META_STOPWORDS.contains(&chunk)
                && cjk_seen.insert(chunk.to_string())
            {
                cjk_chunks.push(chunk.to_string());
            }
        };
        for ch in query.chars() {
            if is_hybrid_cjk(ch) && !is_hybrid_cjk_stop(ch) {
                cur_cjk.push(ch);
            } else if !cur_cjk.is_empty() {
                push_cjk(&cur_cjk);
                cur_cjk.clear();
            }
        }
        if !cur_cjk.is_empty() {
            push_cjk(&cur_cjk);
        }
        Self { ascii, cjk_chunks }
    }

    pub fn score(&self, haystack_lower: &str) -> f64 {
        if self.ascii.is_empty() && self.cjk_chunks.is_empty() {
            return 0.0;
        }
        let mut total_weight = 0.0_f64;
        let mut matched_weight = 0.0_f64;
        for token in &self.ascii {
            total_weight += 3.0;
            if haystack_lower.contains(token) {
                matched_weight += 3.0;
            }
        }
        for chunk in &self.cjk_chunks {
            let chars: Vec<char> = chunk.chars().collect();
            let weight = if chars.len() >= 4 { 3.0 } else { 2.5 };
            total_weight += weight;
            if haystack_lower.contains(chunk) {
                matched_weight += weight;
            } else if chars.len() >= 4 {
                let mut sub_hits = 0usize;
                let mut sub_total = 0usize;
                for window in chars.windows(2) {
                    let gram: String = window.iter().collect();
                    if CJK_META_STOPWORDS.contains(&gram.as_str()) {
                        continue;
                    }
                    sub_total += 1;
                    if haystack_lower.contains(&gram) {
                        sub_hits += 1;
                    }
                }
                if sub_hits > 0 && sub_total > 0 {
                    matched_weight +=
                        weight * ((sub_hits as f64 / sub_total as f64) * 0.85).min(0.85);
                }
            }
        }
        if total_weight <= 1e-9 || matched_weight < 1.2 {
            return 0.0;
        }
        (matched_weight / total_weight).clamp(0.0, 1.0)
    }
}

pub fn extract_explicit_question_ids(query: &str) -> Vec<i64> {
    let chars: Vec<char> = query.chars().collect();
    let n = chars.len();
    let mut ids = Vec::new();
    let mut seen = std::collections::HashSet::new();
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
        let mut index = start;
        while index < n
            && (chars[index].is_whitespace()
                || matches!(chars[index], ':' | '：' | '=' | '#' | '＃'))
        {
            index += 1;
        }
        let digit_start = index;
        while index < n && chars[index].is_ascii_digit() {
            index += 1;
        }
        (chars[digit_start..index].iter().collect(), index)
    };
    let mut index = 0;
    while index < n {
        let ch = chars[index];
        if ch == '#' || ch == '＃' {
            let (digits, next) = read_digits(index + 1);
            if !digits.is_empty() {
                push_id(&digits);
                index = next;
                continue;
            }
        }
        if ch == '题' {
            let prefix_len = if index + 1 < n && matches!(chars[index + 1], '目' | '号') {
                2
            } else if index + 1 < n && matches!(chars[index + 1], '#' | '＃') {
                1
            } else {
                0
            };
            if prefix_len > 0 {
                let (digits, next) = read_digits(index + prefix_len);
                if !digits.is_empty() {
                    push_id(&digits);
                    index = next;
                    continue;
                }
            }
        }
        if ch == '第' {
            let (digits, next) = read_digits(index + 1);
            if !digits.is_empty() {
                let mut tail = next;
                while tail < n && chars[tail].is_whitespace() {
                    tail += 1;
                }
                if tail < n && chars[tail] == '题' {
                    push_id(&digits);
                    index = tail + 1;
                    continue;
                }
            }
        }
        if (ch == 'i' || ch == 'I')
            && index + 1 < n
            && (chars[index + 1] == 'd' || chars[index + 1] == 'D')
            && (index == 0 || !chars[index - 1].is_ascii_alphanumeric())
            && index + 2 < n
            && matches!(chars[index + 2], ':' | '：' | '=' | '#' | '＃')
        {
            let (digits, next) = read_digits(index + 3);
            if !digits.is_empty() {
                push_id(&digits);
                index = next;
                continue;
            }
        }
        index += 1;
    }
    ids
}

pub fn hybrid_vector_floor(is_dense_model: bool) -> f64 {
    if is_dense_model {
        DENSE_VECTOR_FLOOR
    } else {
        NGRAM_VECTOR_FLOOR
    }
}

pub fn combine_hybrid_score(lexical: f64, vector: f64, vector_floor: f64) -> f64 {
    if lexical > 0.0 && vector >= vector_floor * VECTOR_GATE_RATIO {
        (LEXICAL_WEIGHT * lexical + VECTOR_WEIGHT * vector).clamp(0.0, 0.99)
    } else if lexical >= LEXICAL_ONLY_FLOOR {
        (LEXICAL_ONLY_BASE + LEXICAL_ONLY_SCALE * lexical).min(0.95)
    } else if vector >= vector_floor {
        vector
    } else {
        0.0
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_explicit_question_ids_in_supported_forms() {
        assert_eq!(
            extract_explicit_question_ids("#388 题号 42 第12题 ID:7"),
            vec![388, 42, 12, 7]
        );
        assert_eq!(extract_explicit_question_ids("id:1 id=1 #1"), vec![1]);
    }

    #[test]
    fn hybrid_query_filters_stop_words_and_scores_only_matching_terms() {
        let query = HybridQuery::parse("how to find 双边滤波");
        assert!(query.score("双边滤波与高斯核") > 0.0);
        assert_eq!(HybridQuery::parse("你好 这 是").score("任意题干"), 0.0);
        assert!(combine_hybrid_score(0.8, 0.8, 0.4) > 0.7);
        assert_eq!(combine_hybrid_score(0.0, 0.1, 0.4), 0.0);
    }
}
