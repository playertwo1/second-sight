//! Núcleo de domínio do Second Sight.
//!
//! `S02` implementa os tipos de domínio congelados, erros discriminados,
//! SHA-256 puro, `PolicyEngine` fail-closed com `HardDenyList`,
//! `ConsentManager` determinístico e os traits internos (`SPEC.md` §10).

pub mod consent;
pub mod domain;
pub mod error;
pub mod policy;
pub mod sha256;
pub mod traits;

pub use consent::{
    ConsentManager, FakeClock, MonotonicClock, SystemMonotonicClock, DEFAULT_PREVIEW_TTL_MS,
    MAX_IDEMPOTENCY_ENTRIES,
};
pub use domain::{
    ActivityInterval, ActivityState, AllowedDurationMinutes, AppProfile, AutomationPlan,
    ConsentMode, ConsentPreview, ConsentRecord, DeleteReport, DeleteScope, DoctorCheck,
    DoctorReport, ExportFormat, ExportPreview, ExportReceipt, ExportSelection, FeedbackVerdict,
    MinimumActivityEvent, ObservationQuality, OpaqueAppId, Opportunity, OpportunityConfidence,
    OpportunityEvidence, OpportunityStatus, OsFlags, OsLifecycleEvent, OsState, RetentionPolicy,
    SessionAggregate, SessionSnapshot, SessionState, ShortcutItem, StopReason, TransitionPair,
    TrialRecord, TrialSummary, UserTask, DEFAULT_DEBOUNCE_MS, DEFAULT_IDLE_THRESHOLD_MS,
    POLICY_VERSION, SCHEMA_VERSION,
};
pub use error::{DomainError, ErrorCode};
pub use policy::{
    classify_app, evaluate_policy, normalize_app_key, AppClassification, DefaultPolicyEngine,
    HardDenyCategory, HardDenyList, KnownSafeCatalog, PolicyConfig, PolicyDecision,
    KNOWN_SAFE_APP_KEYS,
};
pub use sha256::{sha256, sha256_hex};
pub use traits::{
    ActivitySource, ConsentService, ExportService, HealthService, Intervalizer, PatternEngine,
    PlanService, PolicyEngine, PrivacyService, ReportService, ShortcutCatalog, SuggestionService,
    TrialService,
};

use uuid::Uuid;

/// Identificador opaco de uma execução de medição (não contém dados do usuário).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RunId(Uuid);

impl RunId {
    /// Gera um identificador aleatório (UUID v4).
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    /// Representação textual canônica (forma hifenizada).
    #[must_use]
    pub fn as_hyphenated(&self) -> String {
        self.0.as_hyphenated().to_string()
    }
}

impl Default for RunId {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::RunId;

    #[test]
    fn run_ids_are_unique_and_hyphenated() {
        let a = RunId::new();
        let b = RunId::new();
        assert_ne!(a, b);
        let text = a.as_hyphenated();
        assert_eq!(text.len(), 36);
        assert_eq!(text.matches('-').count(), 4);
    }
}
