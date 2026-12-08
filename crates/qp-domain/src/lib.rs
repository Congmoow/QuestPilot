pub mod dedup;
pub mod error;
pub mod grading;
pub mod models;
pub mod question;
pub mod review;
pub mod validation;

pub use dedup::{compute_content_hash, group_duplicates};
pub use error::{AppError, DomainError, ErrorCode};
pub use grading::{
    AttemptAnswer, AttemptGrade, count_fill_blanks, grade_attempt, normalize_fill_answer,
};
pub use models::*;
pub use question::{FillBlankSpec, QuestionKind, QuestionOption, QuestionRecord, QuestionRevision};
pub use review::{
    ReviewCardState, ReviewState, apply_practice_outcome, synthesize_review_state_from_legacy,
};
pub use validation::{
    default_if_blank, normalize_description, validate_bank_name, validate_messages,
    validate_non_blank, validate_practice_counts, validate_theme,
};
