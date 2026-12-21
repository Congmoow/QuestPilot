use std::collections::HashMap;

use crate::models::{DedupResult, DuplicateGroup};
use crate::question::QuestionKind;

fn normalize_ws_lower(input: &str) -> String {
    input
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// 计算任意二进制内容的 BLAKE3 十六进制哈希（用于附件去重与外置存储主键）。
pub fn compute_bytes_hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

/// 计算任意规范化文本的 BLAKE3 十六进制哈希（用于向量索引缓存失效判断）。
pub fn compute_text_hash(text: &str) -> String {
    compute_bytes_hash(text.as_bytes())
}

/// 计算题目规范化内容哈希（BLAKE3 十六进制），用于精确查重与索引去重。
pub fn compute_content_hash(stem_md: &str, kind: &QuestionKind) -> String {
    let norm_stem = normalize_ws_lower(stem_md);
    let (_, opts, ans) = kind.to_legacy_fields();
    let norm_ans = normalize_ws_lower(&ans);
    let norm_opts = opts
        .as_ref()
        .and_then(|v| serde_json::to_string(v).ok())
        .map(|s| normalize_ws_lower(&s))
        .unwrap_or_default();

    let canonical = format!(
        "{}\x00{}\x00{}\x00{}",
        kind.kind_str(),
        norm_stem,
        norm_ans,
        norm_opts
    );
    blake3::hash(canonical.as_bytes()).to_hex().to_string()
}

/// 基于已排序（按 created_at ASC, id ASC）的 `(id, content_hash, stem_md)` 列表分组出重复项。
pub fn group_duplicates(items: Vec<(i64, String, String)>) -> DedupResult {
    let mut grouped: HashMap<String, Vec<(i64, String)>> = HashMap::new();
    for (id, hash, stem) in items {
        grouped.entry(hash).or_default().push((id, stem));
    }

    let mut groups: Vec<DuplicateGroup> = grouped
        .into_values()
        .filter(|bucket| bucket.len() > 1)
        .map(|bucket| {
            let keep_id = bucket[0].0;
            let sample_content = bucket[0].1.clone();
            let duplicate_ids: Vec<i64> = bucket[1..].iter().map(|(id, _)| *id).collect();
            let count = bucket.len() as i64;
            DuplicateGroup {
                keep_id,
                duplicate_ids,
                sample_content,
                count,
            }
        })
        .collect();

    groups.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.keep_id.cmp(&b.keep_id))
    });
    let total_duplicate_count = groups.iter().map(|g| g.duplicate_ids.len() as i64).sum();

    DedupResult {
        groups,
        total_duplicate_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::question::QuestionOption;
    use proptest::prelude::*;

    #[test]
    fn hash_ignores_extra_whitespace_and_case() {
        let k1 = QuestionKind::Single {
            options: vec![
                QuestionOption {
                    id: "A".into(),
                    text: "Hello   World".into(),
                },
                QuestionOption {
                    id: "B".into(),
                    text: "Foo".into(),
                },
            ],
            answer_id: "A".into(),
        };
        let k2 = QuestionKind::Single {
            options: vec![
                QuestionOption {
                    id: "A".into(),
                    text: "hello world".into(),
                },
                QuestionOption {
                    id: "B".into(),
                    text: "foo".into(),
                },
            ],
            answer_id: "a".into(),
        };
        assert_eq!(
            compute_content_hash("  What   is   Rust? ", &k1),
            compute_content_hash("what is rust?", &k2)
        );
    }

    #[test]
    fn groups_keep_earliest_and_sort_by_count() {
        let res = group_duplicates(vec![
            (1, "h1".into(), "Q1".into()),
            (2, "h1".into(), "Q1 dup".into()),
            (3, "h2".into(), "Q2".into()),
            (4, "h2".into(), "Q2 dup1".into()),
            (5, "h2".into(), "Q2 dup2".into()),
            (6, "h3".into(), "Unique".into()),
        ]);
        assert_eq!(res.groups.len(), 2);
        assert_eq!(res.groups[0].keep_id, 3);
        assert_eq!(res.groups[0].duplicate_ids, vec![4, 5]);
        assert_eq!(res.groups[1].keep_id, 1);
        assert_eq!(res.total_duplicate_count, 3);
    }

    proptest! {
        #[test]
        fn content_hash_invariant_to_whitespace_and_ascii_case(
            w1 in "[a-zA-Z0-9]{1,12}",
            w2 in "[a-zA-Z0-9]{1,12}",
            pad_left in "[ \t\n]{0,4}",
            pad_mid in "[ \t\n]{1,4}",
            pad_right in "[ \t\n]{0,4}",
        ) {
            let kind = QuestionKind::Boolean { answer: true };
            let canonical = format!("{w1} {w2}");
            let noisy = format!("{pad_left}{}{pad_mid}{}{pad_right}", w1.to_uppercase(), w2.to_lowercase());
            prop_assert_eq!(
                compute_content_hash(&canonical, &kind),
                compute_content_hash(&noisy, &kind)
            );
        }
    }
}
