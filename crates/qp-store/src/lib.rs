pub(crate) mod chat_attachments;
pub(crate) mod knowledge_auto;
pub mod legacy_electron;
pub mod secrets;
pub mod store;
pub mod upgrade;

pub use legacy_electron::{
    LegacyDatabaseCandidate, LegacyDatabaseReplaceResult, LegacyDatabaseStatus,
    legacy_database_candidates, legacy_database_status, migrate_legacy_database,
    replace_target_with_legacy_candidate, validate_legacy_replace_candidate,
};
pub use secrets::{InMemorySecretStore, KeyringSecretStore};
pub use store::SqliteStore;

pub const DATABASE_FILE_NAME: &str = "questpilot.db";
