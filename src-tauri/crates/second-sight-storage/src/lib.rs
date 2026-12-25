//! Armazenamento local do Second Sight (SQLite WAL via `rusqlite`, `ADR-002`).
//!
//! Implementa:
//! - Abertura em `%LOCALAPPDATA%\SecondSight\data\second_sight.db` com ACL Win32 restrita ao usuário.
//! - Pragmas obrigatórios: `WAL`, `foreign_keys = ON`, `secure_delete = ON`, `busy_timeout = 5000`.
//! - Migrações versionadas para as 18 tabelas normativas da `SPEC.md` §9.
//! - [`SessionIntervalizer`] sem sobreposição, debounce e lacunas `unobserved`.
//! - Reconstrução de `session_aggregates` e `transition_pairs` (`AC10`).
//! - Retenção, exclusão transacional em cascata (`AC17`) e backup/restore verificado (`AC18`).

pub mod acl;
pub mod aggregates;
pub mod backup;
pub mod db;
pub mod error;
pub mod intervalizer;
pub mod migrations;
pub mod retention;

pub use acl::{apply_user_only_acl, default_data_dir, default_db_path};
pub use db::{
    apply_and_verify_pragmas, current_utc_iso, epoch_secs_to_utc_iso, parse_utc_iso_to_epoch_secs,
    PersistedOpportunityReview, PrivacyAuditEntry, Storage, StoredSession,
};
pub use error::{map_io_err, map_sqlite_err};
pub use intervalizer::SessionIntervalizer;
pub use migrations::{
    run_migrations, verify_domain_tables, verify_required_triggers, verify_schema_version,
    CURRENT_SCHEMA_VERSION, DOMAIN_TABLES, INITIAL_SCHEMA_SQL, REQUIRED_TRIGGERS,
};
pub use retention::DELETION_LIMITATIONS_NOTICE;
