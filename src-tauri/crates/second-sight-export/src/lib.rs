//! Exportação manual do Second Sight (preview com SHA-256, MD/JSON/CSV).
//!
//! Estritamente local, sem rede e sem sobrescrita implícita (`AC16`, `AC19`).

pub mod filter;
pub mod format;
pub mod service;

pub use filter::{
    contains_forbidden_content, expected_extension, is_blocked_app_key, reject_if_forbidden,
    validate_destination,
};
pub use format::{render_payload, ExportRecord, ExportablePlan, ExportableSession};
pub use service::{ExportDataStore, LocalExportService, DEFAULT_EXPORT_PREVIEW_TTL_MS};
