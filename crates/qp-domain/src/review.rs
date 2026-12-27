use serde::{Deserialize, Serialize};

/// FSRS-5 遗忘曲线常量（open-spaced-repetition FSRS-5 标准参数）
const FSRS_DECAY: f64 = -0.5;
const FSRS_FACTOR: f64 = 19.0 / 81.0;

/// BKT（Bayesian Knowledge Tracing）新知识点默认初始掌握概率。
pub const BKT_INITIAL_MASTERY: f64 = 0.2;

/// 错题本移入/移出策略（领域纯函数，无 IO/数据库依赖）。
pub struct WrongBookPolicy;

/// 将历史 attempts 的 grade 与 FSRS 载荷统一映射为 BKT 的 recall 语义。
/// 普通业务的 `partial` 保持原有错误语义，只有 FSRS Hard 作为 recall 成功。
pub fn attempt_is_recall(grade: &str, answer_json: &str) -> bool {
    if grade == "correct" {
        return true;
    }
    if grade != "partial" {
        return false;
    }
    serde_json::from_str::<serde_json::Value>(answer_json)
        .ok()
        .and_then(|value| {
            value
                .get("fsrsRating")
                .and_then(serde_json::Value::as_str)
                .map(|rating| rating.eq_ignore_ascii_case("hard"))
        })
        .unwrap_or(false)
}

/// 错题本时间字段在一次作答后的确定性转移结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrongBookTimestamps {
    pub added_at: String,
    pub last_wrong_at: String,
}

impl WrongBookPolicy {
    /// 默认连续答对自动移出错题本阈值。
    pub const DEFAULT_THRESHOLD: u32 = 3;

    /// 将外部配置阈值归一化为有效值（至少为 1）。
    pub fn normalize_threshold(raw: u32) -> u32 {
        raw.max(1)
    }

    /// 根据作答前是否在错题本、本次是否答对、作答后连续答对次数与移出阈值，
    /// 计算作答后是否应保留在错题本中。
    pub fn next_in_wrong_book(
        prev_in_wrong_book: bool,
        is_correct: bool,
        consecutive_correct: u32,
        threshold: u32,
    ) -> bool {
        let safe_threshold = Self::normalize_threshold(threshold);
        !is_correct || (prev_in_wrong_book && consecutive_correct < safe_threshold)
    }

    /// 根据作答结果统一计算错题本的首次加入时间和最近答错时间。
    pub fn next_timestamps(
        prev_in_wrong_book: bool,
        prev_added_at: &str,
        prev_last_wrong_at: &str,
        is_correct: bool,
        now: &str,
    ) -> WrongBookTimestamps {
        WrongBookTimestamps {
            added_at: if !is_correct && !prev_in_wrong_book {
                now.to_string()
            } else {
                prev_added_at.to_string()
            },
            last_wrong_at: if !is_correct {
                now.to_string()
            } else {
                prev_last_wrong_at.to_string()
            },
        }
    }
}

/// FSRS-5 默认 19 维权重参数（社区大规模 Anki 数据集拟合基线）
pub const DEFAULT_FSRS5_WEIGHTS: [f64; 19] = [
    0.40255, 1.18385, 3.173, 15.69105, 7.1949, 0.5345, 1.4604, 0.0046, 1.54575, 0.1192, 1.01925,
    1.9395, 0.11, 0.29605, 2.2698, 0.2315, 2.9898, 0.51655, 0.6621,
];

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

/// FSRS 四档主观/客观记忆评分（1=Again, 2=Hard, 3=Good, 4=Easy）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum FsrsRating {
    Again,
    Hard,
    Good,
    Easy,
}

impl FsrsRating {
    pub fn grade_index(self) -> usize {
        match self {
            Self::Again => 1,
            Self::Hard => 2,
            Self::Good => 3,
            Self::Easy => 4,
        }
    }

    pub fn is_recall(self) -> bool {
        !matches!(self, Self::Again)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FsrsParameters {
    pub weights: Vec<f64>,
    pub desired_retention: f64,
    pub maximum_interval: i64,
}

impl Default for FsrsParameters {
    fn default() -> Self {
        Self {
            weights: DEFAULT_FSRS5_WEIGHTS.to_vec(),
            desired_retention: 0.9,
            maximum_interval: 36500,
        }
    }
}

impl FsrsParameters {
    pub fn resolved_weights(&self) -> [f64; 19] {
        let mut w = DEFAULT_FSRS5_WEIGHTS;
        for (idx, val) in self.weights.iter().take(19).enumerate() {
            if val.is_finite() {
                w[idx] = *val;
            }
        }
        w
    }
}

/// FSRS 兼容的题目复习状态。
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FsrsReviewOutcome {
    pub state: ReviewState,
    pub interval_days: f64,
    pub retrievability: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FsrsOptimizationSample {
    #[serde(default)]
    #[specta(optional)]
    pub question_id: Option<i64>,
    pub elapsed_days: f64,
    pub rating: FsrsRating,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct FsrsOptimizationResult {
    pub weights: Vec<f64>,
    pub sample_count: i64,
    pub initial_loss: f64,
    pub optimized_loss: f64,
}

/// FSRS-5 幂律遗忘曲线：`R(t, S) = (1 + FACTOR * t / S)^DECAY`
pub fn fsrs_retrievability(elapsed_days: f64, stability: f64) -> f64 {
    let t = elapsed_days.max(0.0);
    let s = stability.max(0.1);
    (1.0 + FSRS_FACTOR * t / s).powf(FSRS_DECAY).clamp(0.0, 1.0)
}

/// 根据目标保留率反算下一次复习间隔（天）
pub fn fsrs_next_interval(stability: f64, desired_retention: f64, max_interval: i64) -> f64 {
    let r = desired_retention.clamp(0.7, 0.99);
    let s = stability.max(0.1);
    let raw = (s / FSRS_FACTOR) * (r.powf(1.0 / FSRS_DECAY) - 1.0);
    raw.round().clamp(1.0, max_interval.max(1) as f64)
}

fn init_stability(rating: FsrsRating, w: &[f64; 19]) -> f64 {
    w[rating.grade_index() - 1].max(0.1)
}

fn init_difficulty(rating: FsrsRating, w: &[f64; 19]) -> f64 {
    let g = rating.grade_index() as f64;
    (w[4] - (w[5] * (g - 1.0)).exp() + 1.0).clamp(1.0, 10.0)
}

fn next_difficulty(d: f64, rating: FsrsRating, w: &[f64; 19]) -> f64 {
    let g = rating.grade_index() as f64;
    let delta = -w[6] * (g - 3.0);
    let damped = d + delta * ((10.0 - d) / 9.0);
    let d0_easy = init_difficulty(FsrsRating::Easy, w);
    let mean_reverted = w[7] * d0_easy + (1.0 - w[7]) * damped;
    mean_reverted.clamp(1.0, 10.0)
}

fn next_recall_stability(d: f64, s: f64, r: f64, rating: FsrsRating, w: &[f64; 19]) -> f64 {
    let hard_penalty = if matches!(rating, FsrsRating::Hard) {
        w[15]
    } else {
        1.0
    };
    let easy_bonus = if matches!(rating, FsrsRating::Easy) {
        w[16]
    } else {
        1.0
    };
    let factor = w[8].exp()
        * (11.0 - d)
        * s.max(0.1).powf(-w[9])
        * (((1.0 - r) * w[10]).exp() - 1.0)
        * hard_penalty
        * easy_bonus;
    (s * (1.0 + factor.max(0.0))).clamp(0.1, 36500.0)
}

fn next_forget_stability(d: f64, s: f64, r: f64, w: &[f64; 19]) -> f64 {
    let next = w[11] * d.powf(-w[12]) * ((s + 1.0).powf(w[13]) - 1.0) * ((1.0 - r) * w[14]).exp();
    next.min(s.max(0.1)).clamp(0.1, 3650.0)
}

fn same_day_stability(s: f64, rating: FsrsRating, w: &[f64; 19]) -> f64 {
    let g = rating.grade_index() as f64;
    (s * (w[17] * (g - 3.0 + w[18])).exp()).clamp(0.1, 36500.0)
}

/// 在 UTC SQLite 日期时间字符串（`YYYY-MM-DD HH:MM:SS`）上增加指定天数。
pub fn add_days_to_sqlite_utc(base_utc: &str, days: f64) -> String {
    let trimmed = base_utc.trim();
    let parsed = parse_sqlite_utc_ymd_hms(trimmed);
    let Some((year, month, day, hour, minute, second)) = parsed else {
        return trimmed.to_string();
    };
    let base_secs = ymd_hms_to_unix(year, month, day, hour, minute, second);
    let delta_secs = (days.max(0.0) * 86_400.0).round() as i64;
    unix_to_sqlite_utc(base_secs.saturating_add(delta_secs))
}

/// 计算两个 SQLite UTC 时间字符串之间的间隔天数（非负）。
pub fn elapsed_days_between_utc(earlier_utc: &str, later_utc: &str) -> f64 {
    let Some((y1, m1, d1, h1, mi1, s1)) = parse_sqlite_utc_ymd_hms(earlier_utc.trim()) else {
        return 0.0;
    };
    let Some((y2, m2, d2, h2, mi2, s2)) = parse_sqlite_utc_ymd_hms(later_utc.trim()) else {
        return 0.0;
    };
    let t1 = ymd_hms_to_unix(y1, m1, d1, h1, mi1, s1);
    let t2 = ymd_hms_to_unix(y2, m2, d2, h2, mi2, s2);
    ((t2 - t1).max(0) as f64) / 86_400.0
}

fn parse_sqlite_utc_ymd_hms(input: &str) -> Option<(i32, u32, u32, u32, u32, u32)> {
    let clean = input.trim_end_matches('Z').replace('T', " ");
    let (date_part, time_part) = clean
        .split_once(' ')
        .unwrap_or((clean.as_str(), "00:00:00"));
    let mut d = date_part.split('-');
    let year: i32 = d.next()?.parse().ok()?;
    let month: u32 = d.next()?.parse().ok()?;
    let day: u32 = d.next()?.parse().ok()?;
    let mut t = time_part.split(':');
    let hour: u32 = t.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let minute: u32 = t.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    let sec_raw = t.next().unwrap_or("0");
    let second: u32 = sec_raw
        .split('.')
        .next()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    Some((year, month, day, hour, minute, second))
}

fn ymd_hms_to_unix(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> i64 {
    // Howard Hinnant civil-from-days / days-from-civil 算法（公历精确无外部依赖）
    let y = i64::from(year) - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = u64::from(month);
    let d = u64::from(day);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days_since_epoch = era * 146_097 + (doe as i64) - 719_468;
    days_since_epoch * 86_400 + i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second)
}

fn unix_to_sqlite_utc(unix_secs: i64) -> String {
    let days = unix_secs.div_euclid(86_400);
    let secs_of_day = unix_secs.rem_euclid(86_400);
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    let second = secs_of_day % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02} {hour:02}:{minute:02}:{second:02}")
}

/// 核心 FSRS-5 单次复习调度入口：根据评分与距上次复习天数更新稳定度、难度、卡片状态与下次到期时间。
pub fn schedule_fsrs_review(
    prev: Option<ReviewState>,
    question_id: i64,
    rating: FsrsRating,
    now_iso: &str,
    elapsed_days_override: Option<f64>,
    params: &FsrsParameters,
) -> FsrsReviewOutcome {
    let w = params.resolved_weights();
    match prev {
        None => {
            let stability = init_stability(rating, &w);
            let difficulty = init_difficulty(rating, &w);
            let (card_state, interval_days) = match rating {
                FsrsRating::Again => (ReviewCardState::Learning, 0.0),
                FsrsRating::Hard => (
                    ReviewCardState::Learning,
                    (fsrs_next_interval(
                        stability,
                        params.desired_retention,
                        params.maximum_interval,
                    ) * 0.5)
                        .max(0.5),
                ),
                FsrsRating::Good | FsrsRating::Easy => (
                    ReviewCardState::Review,
                    fsrs_next_interval(
                        stability,
                        params.desired_retention,
                        params.maximum_interval,
                    ),
                ),
            };
            let due_at = if interval_days <= 0.0 {
                now_iso.to_string()
            } else {
                add_days_to_sqlite_utc(now_iso, interval_days)
            };
            FsrsReviewOutcome {
                state: ReviewState {
                    question_id,
                    stability,
                    difficulty,
                    lapses: if matches!(rating, FsrsRating::Again) {
                        1
                    } else {
                        0
                    },
                    reps: 1,
                    consecutive_correct: if rating.is_recall() { 1 } else { 0 },
                    state: card_state,
                    due_at,
                    last_review_at: Some(now_iso.to_string()),
                },
                interval_days,
                retrievability: 1.0,
            }
        }
        Some(mut prev_state) => {
            let elapsed = elapsed_days_override.unwrap_or_else(|| {
                prev_state
                    .last_review_at
                    .as_deref()
                    .map(|last| elapsed_days_between_utc(last, now_iso))
                    .unwrap_or(0.0)
            });
            let retrievability = fsrs_retrievability(elapsed, prev_state.stability);
            let new_d = next_difficulty(prev_state.difficulty, rating, &w);
            let new_s = if elapsed < 1.0 && prev_state.reps > 0 {
                same_day_stability(prev_state.stability, rating, &w)
            } else if rating.is_recall() {
                next_recall_stability(new_d, prev_state.stability, retrievability, rating, &w)
            } else {
                next_forget_stability(new_d, prev_state.stability, retrievability, &w)
            };

            prev_state.reps += 1;
            prev_state.difficulty = new_d;
            prev_state.stability = new_s;
            prev_state.last_review_at = Some(now_iso.to_string());

            let interval_days = if rating.is_recall() {
                prev_state.consecutive_correct += 1;
                prev_state.state = ReviewCardState::Review;
                fsrs_next_interval(new_s, params.desired_retention, params.maximum_interval)
            } else {
                prev_state.lapses += 1;
                prev_state.consecutive_correct = 0;
                prev_state.state = ReviewCardState::Relearning;
                0.0
            };

            prev_state.due_at = if interval_days <= 0.0 {
                now_iso.to_string()
            } else {
                add_days_to_sqlite_utc(now_iso, interval_days)
            };

            FsrsReviewOutcome {
                state: prev_state,
                interval_days,
                retrievability,
            }
        }
    }
}

/// 纯 Rust 个性化 FSRS 参数优化器（对真实复习序列做坐标下降最小化二元交叉熵 Log-Loss）。
pub fn optimize_fsrs_parameters(
    samples: &[FsrsOptimizationSample],
    base_params: &FsrsParameters,
) -> FsrsOptimizationResult {
    let mut best_w = base_params.resolved_weights();
    if samples.len() < 4 {
        return FsrsOptimizationResult {
            weights: best_w.to_vec(),
            sample_count: samples.len() as i64,
            initial_loss: 0.0,
            optimized_loss: 0.0,
        };
    }

    // 按 question_id 分组：每题独立重置 s/d，跳过首次学习事件，与 schedule_fsrs_review 的同日分支保持一致
    let mut grouped: Vec<Vec<&FsrsOptimizationSample>> = Vec::new();
    let mut group_index: std::collections::HashMap<i64, usize> = std::collections::HashMap::new();
    let mut legacy_group: Vec<&FsrsOptimizationSample> = Vec::new();
    for sample in samples {
        if let Some(qid) = sample.question_id {
            if let Some(&idx) = group_index.get(&qid) {
                grouped[idx].push(sample);
            } else {
                group_index.insert(qid, grouped.len());
                grouped.push(vec![sample]);
            }
        } else {
            legacy_group.push(sample);
        }
    }
    if !legacy_group.is_empty() {
        grouped.push(legacy_group);
    }

    let scored_sample_count: usize = grouped
        .iter()
        .map(|group| group.len().saturating_sub(1))
        .sum();
    if scored_sample_count == 0 {
        return FsrsOptimizationResult {
            weights: best_w.to_vec(),
            sample_count: 0,
            initial_loss: 0.0,
            optimized_loss: 0.0,
        };
    }

    let eval_loss = |w: &[f64; 19]| -> f64 {
        let mut total_loss = 0.0;
        let mut scored_count = 0usize;
        let eps = 1e-6;
        for card_samples in &grouped {
            let Some((first, rest)) = card_samples.split_first() else {
                continue;
            };
            let mut s = init_stability(first.rating, w);
            let mut d = init_difficulty(first.rating, w);
            for sample in rest {
                let r = fsrs_retrievability(sample.elapsed_days, s).clamp(eps, 1.0 - eps);
                let y = if sample.rating.is_recall() { 1.0 } else { 0.0 };
                total_loss += -(y * r.ln() + (1.0 - y) * (1.0 - r).ln());
                scored_count += 1;
                d = next_difficulty(d, sample.rating, w);
                s = if sample.elapsed_days < 1.0 {
                    same_day_stability(s, sample.rating, w)
                } else if sample.rating.is_recall() {
                    next_recall_stability(d, s, r, sample.rating, w)
                } else {
                    next_forget_stability(d, s, r, w)
                };
            }
        }
        if scored_count == 0 {
            0.0
        } else {
            total_loss / (scored_count as f64)
        }
    };

    let initial_loss = eval_loss(&best_w);
    let mut best_loss = initial_loss;

    // 针对影响遗忘曲线敏感度最高的核心权重（w[0], w[2], w[3], w[8], w[11], w[14]）执行多轮坐标搜索
    let tunable: [(usize, f64, f64); 6] = [
        (0, 0.1, 5.0),
        (2, 0.5, 15.0),
        (3, 2.0, 40.0),
        (8, 0.2, 4.0),
        (11, 0.3, 5.0),
        (14, 0.2, 5.0),
    ];

    for step_scale in [0.25_f64, 0.1, 0.04] {
        for &(idx, min_v, max_v) in &tunable {
            let current = best_w[idx];
            let delta = (current.abs() * step_scale).max(0.05);
            for candidate_val in [
                (current + delta).clamp(min_v, max_v),
                (current - delta).clamp(min_v, max_v),
            ] {
                let mut trial = best_w;
                trial[idx] = candidate_val;
                let loss = eval_loss(&trial);
                if loss + 1e-9 < best_loss {
                    best_loss = loss;
                    best_w = trial;
                }
            }
        }
    }

    FsrsOptimizationResult {
        weights: best_w.to_vec(),
        sample_count: samples.len() as i64,
        initial_loss,
        optimized_loss: best_loss,
    }
}

/// BKT（Bayesian Knowledge Tracing）知识点掌握度更新。
pub fn update_bkt_mastery(p_mastered: f64, is_correct: bool) -> f64 {
    let prior = p_mastered.clamp(0.01, 0.99);
    let p_slip = 0.10;
    let p_guess = 0.25;
    let p_transit = 0.15;

    let posterior = if is_correct {
        let num = prior * (1.0 - p_slip);
        let den = num + (1.0 - prior) * p_guess;
        num / den
    } else {
        let num = prior * p_slip;
        let den = num + (1.0 - prior) * (1.0 - p_guess);
        num / den
    };

    let updated = posterior + (1.0 - posterior) * p_transit;
    updated.clamp(0.01, 0.99)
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
    let difficulty = (5.0 + (lapses as f64 * 0.7) - (correct as f64 * 0.3)).clamp(1.0, 10.0);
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

/// 在练习结果到达时通过 FSRS-5 引擎更新复习状态。
pub fn apply_practice_outcome(
    prev: Option<ReviewState>,
    question_id: i64,
    is_correct: bool,
    now_iso: &str,
) -> ReviewState {
    let rating = if is_correct {
        FsrsRating::Good
    } else {
        FsrsRating::Again
    };
    schedule_fsrs_review(
        prev,
        question_id,
        rating,
        now_iso,
        None,
        &FsrsParameters::default(),
    )
    .state
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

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
        assert!(right.due_at.as_str() > "2026-06-02 10:00:00");
    }

    #[test]
    fn fsrs_schedule_increases_interval_on_repeated_good_ratings() {
        let params = FsrsParameters::default();
        let r1 = schedule_fsrs_review(
            None,
            1,
            FsrsRating::Good,
            "2026-01-01 09:00:00",
            None,
            &params,
        );
        assert!(r1.interval_days >= 1.0);

        let r2 = schedule_fsrs_review(
            Some(r1.state),
            1,
            FsrsRating::Good,
            "2026-01-05 09:00:00",
            Some(4.0),
            &params,
        );
        assert!(r2.interval_days > r1.interval_days);
        assert!(r2.state.stability > 3.0);

        let lapse = schedule_fsrs_review(
            Some(r2.state),
            1,
            FsrsRating::Again,
            "2026-01-20 09:00:00",
            Some(15.0),
            &params,
        );
        assert_eq!(lapse.state.state, ReviewCardState::Relearning);
        assert_eq!(lapse.interval_days, 0.0);
        assert_eq!(lapse.state.lapses, 1);
    }

    #[test]
    fn fsrs_optimizer_never_worsens_log_loss() {
        let samples = vec![
            FsrsOptimizationSample {
                question_id: Some(1),
                elapsed_days: 0.0,
                rating: FsrsRating::Good,
            },
            FsrsOptimizationSample {
                question_id: Some(1),
                elapsed_days: 3.0,
                rating: FsrsRating::Good,
            },
            FsrsOptimizationSample {
                question_id: Some(1),
                elapsed_days: 10.0,
                rating: FsrsRating::Again,
            },
            FsrsOptimizationSample {
                question_id: Some(2),
                elapsed_days: 0.0,
                rating: FsrsRating::Hard,
            },
            FsrsOptimizationSample {
                question_id: Some(2),
                elapsed_days: 6.0,
                rating: FsrsRating::Good,
            },
            FsrsOptimizationSample {
                question_id: Some(2),
                elapsed_days: 14.0,
                rating: FsrsRating::Easy,
            },
        ];
        let res = optimize_fsrs_parameters(&samples, &FsrsParameters::default());
        assert_eq!(res.weights.len(), 19);
        assert_eq!(res.sample_count, 6);
        assert!(res.optimized_loss <= res.initial_loss + 1e-9);
    }

    #[test]
    fn fsrs_optimizer_resets_state_per_question() {
        let params = FsrsParameters::default();
        let multi_card = vec![
            FsrsOptimizationSample {
                question_id: Some(10),
                elapsed_days: 0.0,
                rating: FsrsRating::Again,
            },
            FsrsOptimizationSample {
                question_id: Some(10),
                elapsed_days: 1.0,
                rating: FsrsRating::Good,
            },
            FsrsOptimizationSample {
                question_id: Some(20),
                elapsed_days: 0.0,
                rating: FsrsRating::Easy,
            },
            FsrsOptimizationSample {
                question_id: Some(20),
                elapsed_days: 5.0,
                rating: FsrsRating::Again,
            },
        ];
        let reordered = vec![
            multi_card[2].clone(),
            multi_card[3].clone(),
            multi_card[0].clone(),
            multi_card[1].clone(),
        ];
        let r1 = optimize_fsrs_parameters(&multi_card, &params);
        let r2 = optimize_fsrs_parameters(&reordered, &params);
        assert!((r1.initial_loss - r2.initial_loss).abs() < 1e-12);
        assert!((r1.optimized_loss - r2.optimized_loss).abs() < 1e-12);
    }

    #[test]
    fn bkt_mastery_moves_monotonically_with_evidence() {
        let initial = 0.3;
        let after_right = update_bkt_mastery(initial, true);
        let after_wrong = update_bkt_mastery(initial, false);
        assert!(after_right > initial);
        assert!(after_wrong < after_right);
        assert!((0.01..=0.99).contains(&after_right));
        assert!((0.01..=0.99).contains(&after_wrong));
    }

    #[test]
    fn wrong_book_policy_normalizes_and_transitions_correctly() {
        assert_eq!(WrongBookPolicy::DEFAULT_THRESHOLD, 3);
        assert_eq!(WrongBookPolicy::normalize_threshold(0), 1);
        assert_eq!(WrongBookPolicy::normalize_threshold(5), 5);

        // 答错一律进入/保留在错题本
        assert!(WrongBookPolicy::next_in_wrong_book(false, false, 0, 3));
        assert!(WrongBookPolicy::next_in_wrong_book(true, false, 0, 3));

        // 原先不在错题本且答对 -> 仍不在
        assert!(!WrongBookPolicy::next_in_wrong_book(false, true, 1, 3));

        // 原先在错题本，连续答对未达阈值 -> 保留；达到阈值 -> 移出
        assert!(WrongBookPolicy::next_in_wrong_book(true, true, 1, 3));
        assert!(WrongBookPolicy::next_in_wrong_book(true, true, 2, 3));
        assert!(!WrongBookPolicy::next_in_wrong_book(true, true, 3, 3));

        // 阈值为 0 时归一化为 1，连续答对 1 次即移出
        assert!(!WrongBookPolicy::next_in_wrong_book(true, true, 1, 0));

        assert_eq!(
            WrongBookPolicy::next_timestamps(false, "old-added", "old-wrong", false, "now"),
            WrongBookTimestamps {
                added_at: "now".into(),
                last_wrong_at: "now".into(),
            }
        );
        assert_eq!(
            WrongBookPolicy::next_timestamps(true, "old-added", "old-wrong", true, "now"),
            WrongBookTimestamps {
                added_at: "old-added".into(),
                last_wrong_at: "old-wrong".into(),
            }
        );
    }

    #[test]
    fn hard_fsrs_partial_is_recall_but_generic_partial_is_not() {
        assert!(attempt_is_recall("correct", "{}"));
        assert!(attempt_is_recall("partial", r#"{"fsrsRating":"hard"}"#));
        assert!(!attempt_is_recall("partial", r#"{"source":"manual"}"#));
        assert!(!attempt_is_recall("incorrect", r#"{"fsrsRating":"hard"}"#));
    }

    proptest! {
        #[test]
        fn fsrs_retrievability_is_monotonically_decreasing(
            s in 0.2_f64..365.0,
            t1 in 0.0_f64..100.0,
            dt in 0.0_f64..100.0,
        ) {
            let r1 = fsrs_retrievability(t1, s);
            let r2 = fsrs_retrievability(t1 + dt, s);
            prop_assert!((0.0..=1.0).contains(&r1));
            prop_assert!(r2 <= r1 + 1e-12);
        }

        #[test]
        fn date_math_roundtrip_preserves_order(days in 1_u32..3650) {
            let base = "2026-01-01 08:30:00";
            let next = add_days_to_sqlite_utc(base, f64::from(days));
            let elapsed = elapsed_days_between_utc(base, &next);
            prop_assert!((elapsed - f64::from(days)).abs() < 1e-6);
        }
    }
}
