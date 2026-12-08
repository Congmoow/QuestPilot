use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum ReviewCardState {
    New,
    Learning,
    Review,
    Relearning,
}

impl ReviewCardState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Learning => "learning",
            Self::Review => "review",
            Self::Relearning => "relearning",
        }
    }
}

/// FSRS 兼容的题目复习状态（M6 接入 `fsrs` crate 优化器与精确调度，M2 已建立完整状态字段）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewState {
    pub question_id: i64,
    pub stability: f64,
    pub difficulty: f64,
    pub lapses: i64,
    pub reps: i64,
    pub consecutive_correct: i64,
    pub state: ReviewCardState,
    pub due_at: String,
    pub last_review_at: Option<String>,
}

/// 从 v1.9.x `wrong_book` 的累计错误/正确计数确定性合成初始 FSRS `ReviewState`。
pub fn synthesize_review_state_from_legacy(
    question_id: i64,
    wrong_count: i64,
    correct_count: i64,
    last_wrong_at: &str,
) -> ReviewState {
    let lapses = wrong_count.max(0);
    let correct = correct_count.max(0);
    let reps = lapses + correct;
    // 难度在 [1.0, 10.0] 之间；错得越多难度越高
    let difficulty = (5.0 + (lapses as f64 * 0.7) - (correct as f64 * 0.3)).clamp(1.0, 10.0);
    // 稳定性（天）：未掌握错题保持短周期以便立即复习
    let stability = (1.0 + correct as f64 * 1.5 - lapses as f64 * 0.25).clamp(0.4, 30.0);
    let state = if lapses > 0 {
        ReviewCardState::Relearning
    } else if reps > 0 {
        ReviewCardState::Review
    } else {
        ReviewCardState::New
    };

    ReviewState {
        question_id,
        stability,
        difficulty,
        lapses,
        reps,
        consecutive_correct: correct,
        state,
        due_at: last_wrong_at.to_string(),
        last_review_at: Some(last_wrong_at.to_string()),
    }
}

/// 在练习结果到达时更新复习状态（M2 过渡规则，M6 升级为完整 FSRS 调度公式）。
pub fn apply_practice_outcome(
    prev: Option<ReviewState>,
    question_id: i64,
    is_correct: bool,
    now_iso: &str,
) -> ReviewState {
    match (prev, is_correct) {
        (Some(mut state), true) => {
            state.reps += 1;
            state.consecutive_correct += 1;
            state.stability = (state.stability * 1.8).clamp(0.5, 365.0);
            state.difficulty = (state.difficulty - 0.3).clamp(1.0, 10.0);
            state.state = ReviewCardState::Review;
            state.last_review_at = Some(now_iso.to_string());
            state.due_at = now_iso.to_string();
            state
        }
        (Some(mut state), false) => {
            state.reps += 1;
            state.lapses += 1;
            state.consecutive_correct = 0;
            state.stability = (state.stability * 0.5).clamp(0.4, 30.0);
            state.difficulty = (state.difficulty + 0.6).clamp(1.0, 10.0);
            state.state = ReviewCardState::Relearning;
            state.last_review_at = Some(now_iso.to_string());
            state.due_at = now_iso.to_string();
            state
        }
        (None, true) => ReviewState {
            question_id,
            stability: 3.0,
            difficulty: 4.5,
            lapses: 0,
            reps: 1,
            consecutive_correct: 1,
            state: ReviewCardState::Review,
            due_at: now_iso.to_string(),
            last_review_at: Some(now_iso.to_string()),
        },
        (None, false) => ReviewState {
            question_id,
            stability: 0.5,
            difficulty: 6.0,
            lapses: 1,
            reps: 1,
            consecutive_correct: 0,
            state: ReviewCardState::Relearning,
            due_at: now_iso.to_string(),
            last_review_at: Some(now_iso.to_string()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_synthesis_keeps_bounds() {
        let s = synthesize_review_state_from_legacy(42, 100, 0, "2026-01-01 00:00:00");
        assert!((1.0..=10.0).contains(&s.difficulty));
        assert!((0.4..=30.0).contains(&s.stability));
        assert_eq!(s.lapses, 100);
        assert_eq!(s.state, ReviewCardState::Relearning);
    }

    #[test]
    fn practice_outcome_updates_lapses_and_consecutive_correct() {
        let wrong = apply_practice_outcome(None, 7, false, "2026-06-01 10:00:00");
        assert_eq!(wrong.lapses, 1);
        assert_eq!(wrong.consecutive_correct, 0);

        let right = apply_practice_outcome(Some(wrong), 7, true, "2026-06-02 10:00:00");
        assert_eq!(right.lapses, 1);
        assert_eq!(right.consecutive_correct, 1);
        assert_eq!(right.reps, 2);
    }
}
