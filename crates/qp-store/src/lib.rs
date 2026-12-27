pub mod anki_export;
pub(crate) mod change_log;
pub(crate) mod chat_attachments;
pub(crate) mod embeddings;
pub mod legacy_electron;
pub(crate) mod practice_tx;
pub(crate) mod repos;
pub(crate) mod rows;
pub mod secrets;
pub mod store;
pub mod upgrade;

pub use anki_export::export_anki_apkg;
pub use legacy_electron::{
    legacy_database_candidates, legacy_database_status, migrate_legacy_database,
    replace_target_with_legacy_candidate, validate_legacy_replace_candidate,
};
pub use qp_domain::{LegacyDatabaseCandidate, LegacyDatabaseReplaceResult, LegacyDatabaseStatus};
pub use secrets::{InMemorySecretStore, KeyringSecretStore};
pub use store::SqliteStore;

pub const DATABASE_FILE_NAME: &str = "questpilot.db";
