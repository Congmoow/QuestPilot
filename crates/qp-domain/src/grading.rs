use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::question::QuestionKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AttemptGrade {
    Correct,
    Partial,
    Incorrect,
    Unreviewed,
}

impl AttemptGrade {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Correct => "correct",
            Self::Partial => "partial",
            Self::Incorrect => "incorrect",
            Self::Unreviewed => "unreviewed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum AttemptAnswer {
    Single(String),
    Multiple(Vec<String>),
    Boolean(bool),
    Fill(Vec<String>),
    Short(String),
}

/// 统计填空题空栏数量（与前端 `fillBlank.ts` 规则对齐，避免误判 `user_id`、`__init__`、`main()`）。
pub fn count_fill_blanks(content: &str) -> usize {
    let chars: Vec<char> = content.chars().collect();
    let mut count = 0;
    let mut index = 0;

    let is_ident_char = |ch: char| ch.is_ascii_alphanumeric() || ch == '_';
    let is_call_ident_char = |ch: char| ch.is_ascii_alphanumeric() || ch == '_' || ch == '$';

    while index < chars.len() {
        match chars[index] {
            '_' => {
                let mut end = index;
                while end < chars.len() && chars[end] == '_' {
                    end += 1;
                }
                let run_len = end - index;
                let prev = index.checked_sub(1).map(|i| chars[i]);
                let next = chars.get(end).copied();
                if run_len >= 2 {
                    let prev_ok = prev.is_none_or(|c| !is_ident_char(c));
                    let next_ok = next.is_none_or(|c| !is_ident_char(c));
                    if prev_ok && next_ok {
                        count += 1;
                    }
                } else {
                    let prev_ok = prev.is_some_and(char::is_whitespace);
                    let next_ok = next.is_none_or(char::is_whitespace);
                    if prev_ok && next_ok {
                        count += 1;
                    }
                }
                index = end;
            }
            '＿' => {
                count += 1;
                while index < chars.len() && chars[index] == '＿' {
                    index += 1;
                }
            }
            '（' => {
                let mut cursor = index + 1;
                while cursor < chars.len() && chars[cursor].is_whitespace() {
                    cursor += 1;
                }
                if cursor < chars.len() && chars[cursor] == '）' {
                    count += 1;
                    index = cursor + 1;
                } else {
                    index += 1;
                }
            }
            '(' => {
                let prev_ok = index
                    .checked_sub(1)
                    .map(|i| chars[i])
                    .is_none_or(|c| !is_call_ident_char(c));
                let mut cursor = index + 1;
                while cursor < chars.len() && chars[cursor].is_whitespace() {
                    cursor += 1;
                }
                if prev_ok && cursor < chars.len() && chars[cursor] == ')' {
                    count += 1;
                    index = cursor + 1;
                } else {
                    index += 1;
                }
            }
            _ => index += 1,
        }
    }

    count
}

pub fn normalize_fill_answer(input: &str) -> String {
    input
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// 纯函数客观题/常规填空题判分；简答题默认返回 `Unreviewed`（交由自评或 AI 评分）。
pub fn grade_attempt(kind: &QuestionKind, answer: &AttemptAnswer) -> AttemptGrade {
    match (kind, answer) {
        (QuestionKind::Single { answer_id, .. }, AttemptAnswer::Single(user)) => {
            if answer_id.trim().eq_ignore_ascii_case(user.trim()) {
                AttemptGrade::Correct
            } else {
                AttemptGrade::Incorrect
            }
        }
        (QuestionKind::Multiple { answer_ids, .. }, AttemptAnswer::Multiple(users)) => {
            let expected: BTreeSet<String> = answer_ids
                .iter()
                .map(|s| s.trim().to_uppercase())
                .filter(|s| !s.is_empty())
                .collect();
            let actual: BTreeSet<String> = users
                .iter()
                .map(|s| s.trim().to_uppercase())
                .filter(|s| !s.is_empty())
                .collect();
            if !expected.is_empty() && expected == actual {
                AttemptGrade::Correct
            } else if !actual.is_empty() && actual.is_subset(&expected) {
                AttemptGrade::Partial
            } else {
                AttemptGrade::Incorrect
            }
        }
        (QuestionKind::Boolean { answer: expected }, AttemptAnswer::Boolean(actual)) => {
            if expected == actual {
                AttemptGrade::Correct
            } else {
                AttemptGrade::Incorrect
            }
        }
        (QuestionKind::Fill { blanks }, AttemptAnswer::Fill(user_blanks)) => {
            if blanks.is_empty() || blanks.len() != user_blanks.len() {
                return AttemptGrade::Incorrect;
            }
            let matched = blanks
                .iter()
                .zip(user_blanks.iter())
                .filter(|(spec, u)| {
                    let norm_u = normalize_fill_answer(u);
                    spec.acceptable_answers
                        .iter()
                        .any(|acc| normalize_fill_answer(acc) == norm_u)
                })
                .count();
            if matched == blanks.len() {
                AttemptGrade::Correct
            } else if matched > 0 {
                AttemptGrade::Partial
            } else {
                AttemptGrade::Incorrect
            }
        }
        (QuestionKind::Short { .. }, AttemptAnswer::Short(_)) => AttemptGrade::Unreviewed,
        _ => AttemptGrade::Incorrect,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::question::{FillBlankSpec, QuestionOption};
    use proptest::prelude::*;

    #[test]
    fn multiple_choice_is_order_insensitive_and_supports_partial() {
        let kind = QuestionKind::Multiple {
            options: vec![
                QuestionOption {
                    id: "A".into(),
                    text: "1".into(),
                },
                QuestionOption {
                    id: "B".into(),
                    text: "2".into(),
                },
                QuestionOption {
                    id: "C".into(),
                    text: "3".into(),
                },
            ],
            answer_ids: vec!["A".into(), "C".into()],
        };
        assert_eq!(
            grade_attempt(
                &kind,
                &AttemptAnswer::Multiple(vec!["c".into(), "A".into()])
            ),
            AttemptGrade::Correct
        );
        assert_eq!(
            grade_attempt(&kind, &AttemptAnswer::Multiple(vec!["A".into()])),
            AttemptGrade::Partial
        );
        assert_eq!(
            grade_attempt(
                &kind,
                &AttemptAnswer::Multiple(vec!["A".into(), "B".into()])
            ),
            AttemptGrade::Incorrect
        );
    }

    #[test]
    fn fill_blank_counts_various_markers() {
        assert_eq!(count_fill_blanks("A ___ B ＿＿ C ( ) D （  ） E _"), 5);
        assert_eq!(count_fill_blanks("函数 f(x) 不算空栏"), 0);
        assert_eq!(
            count_fill_blanks("变量 user_id 和 __init__ 以及 main() 不算空栏"),
            0
        );
    }

    proptest! {
        #[test]
        fn normalize_fill_answer_is_idempotent(s in ".*") {
            let once = normalize_fill_answer(&s);
            let twice = normalize_fill_answer(&once);
            prop_assert_eq!(once, twice);
        }

        #[test]
        fn fill_exact_answer_always_grades_correct(ans in "[a-zA-Z0-9]{1,20}") {
            let kind = QuestionKind::Fill {
                blanks: vec![FillBlankSpec { acceptable_answers: vec![ans.clone()] }],
            };
            prop_assert_eq!(
                grade_attempt(&kind, &AttemptAnswer::Fill(vec![format!("  {}  ", ans.to_uppercase())])),
                AttemptGrade::Correct
            );
        }

        #[test]
        fn multiple_choice_is_order_and_case_invariant(reverse in any::<bool>(), lowercase in any::<bool>()) {
            let kind = QuestionKind::Multiple {
                options: vec![
                    QuestionOption { id: "A".into(), text: "1".into() },
                    QuestionOption { id: "B".into(), text: "2".into() },
                    QuestionOption { id: "C".into(), text: "3".into() },
                    QuestionOption { id: "D".into(), text: "4".into() },
                ],
                answer_ids: vec!["A".into(), "C".into()],
            };
            let mut submitted = vec!["A".to_string(), "C".to_string()];
            if reverse {
                submitted.reverse();
            }
            if lowercase {
                submitted = submitted.into_iter().map(|s| s.to_lowercase()).collect();
            }
            prop_assert_eq!(
                grade_attempt(&kind, &AttemptAnswer::Multiple(submitted)),
                AttemptGrade::Correct
            );
            prop_assert_eq!(
                grade_attempt(&kind, &AttemptAnswer::Multiple(vec!["a".into()])),
                AttemptGrade::Partial
            );
            prop_assert_eq!(
                grade_attempt(&kind, &AttemptAnswer::Multiple(vec!["A".into(), "D".into()])),
                AttemptGrade::Incorrect
            );
        }

        #[test]
        fn boolean_grading_matches_exact_truth_value(expected in any::<bool>(), actual in any::<bool>()) {
            let kind = QuestionKind::Boolean { answer: expected };
            let expected_grade = if expected == actual {
                AttemptGrade::Correct
            } else {
                AttemptGrade::Incorrect
            };
            prop_assert_eq!(grade_attempt(&kind, &AttemptAnswer::Boolean(actual)), expected_grade);
        }
    }
}
