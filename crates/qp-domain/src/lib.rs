pub mod dedup;
pub mod error;
pub mod grading;
pub mod knowledge;
pub mod media;
pub mod models;
pub mod question;
pub mod review;
pub mod semantic_search;
pub mod validation;

pub use dedup::{compute_bytes_hash, compute_content_hash, compute_text_hash, group_duplicates};

/// 错题本自动移出连续答对阈值在 `settings` 表中的唯一共享键名。
pub const WRONG_BOOK_THRESHOLD_KEY: &str = "wrong_book_threshold";
/// 后台自动使用 AI 归纳知识点的开关在 `settings` 表中的唯一共享键名（默认开启）。
pub const AUTO_KNOWLEDGE_AI_ENABLED_KEY: &str = "auto_knowledge_ai_enabled";
pub use error::{AppError, DomainError, ErrorCode};
pub use grading::{
    AttemptAnswer, AttemptGrade, count_fill_blanks, grade_attempt, normalize_fill_answer,
};
pub use media::{
    QP_MEDIA_URI_PREFIX, extract_media_filenames, is_valid_media_filename,
    media_mime_from_filename, parse_media_token_at, strip_media_tokens,
};
pub use models::*;
pub use question::{FillBlankSpec, QuestionKind, QuestionOption, QuestionRecord, QuestionRevision};
pub use review::{
    BKT_INITIAL_MASTERY, DEFAULT_FSRS5_WEIGHTS, FsrsOptimizationResult, FsrsOptimizationSample,
    FsrsParameters, FsrsRating, FsrsReviewOutcome, ReviewCardState, ReviewState, WrongBookPolicy,
    add_days_to_sqlite_utc, apply_practice_outcome, attempt_is_recall, elapsed_days_between_utc,
    fsrs_next_interval, fsrs_retrievability, optimize_fsrs_parameters, schedule_fsrs_review,
    synthesize_review_state_from_legacy, update_bkt_mastery,
};
pub use validation::{
    default_if_blank, normalize_description, validate_bank_name, validate_messages,
    validate_non_blank, validate_practice_counts, validate_theme,
};
