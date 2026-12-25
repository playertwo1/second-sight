//! Análise determinística do Second Sight (`S05`: regras `R01`/`R02`, evidências,
//! deduplicação e feedback; `S06`: catálogo `R05`, tarefas `R03`/`R04`, ensaios pareados
//! e planos Markdown `R06`).
//!
//! Zero dependência de LLM, GPU ou rede.

pub mod engine;
pub mod plans;
pub mod r01;
pub mod r02;
pub mod review;
pub mod shortcuts;
pub mod tasks;
pub mod trials;

pub use engine::{
    is_valid_status_transition, DeduplicationKey, DeterministicPatternEngine,
    MAX_SESSION_SUGGESTIONS,
};
pub use plans::{MarkdownPlanService, MAX_PLAN_DESCRIPTION_LEN, SAFE_TEMPLATE_IDS};
pub use r01::{
    evaluate_r01, total_observed_active_ms, R01Config, R01Match, UnorderedAppPair,
    R01_MIN_OBSERVED_MS, R01_MIN_TRANSITIONS, R01_WINDOW_MS, RULE_KEY as R01_RULE_KEY,
    RULE_VERSION as R01_RULE_VERSION,
};
pub use r02::{
    evaluate_r02, R02Config, R02Match, R02_MIN_OBSERVED_MS, R02_MIN_RETURNS,
    R02_SHORT_RETURN_MAX_MS, RULE_KEY as R02_RULE_KEY, RULE_VERSION as R02_RULE_VERSION,
};
pub use review::{FeedbackEntry, ReviewManager, MAX_NOTE_LEN};
pub use shortcuts::{
    default_seed_entries, seed_app_id, version_matches, CatalogEntry, InMemoryShortcutCatalog,
    ShortcutLookup,
};
pub use tasks::{
    ErrorOccurrence, TaskSuggestion, TaskSuggestionKind, VoluntaryTaskRegistry, MAX_CATEGORY_LEN,
    MAX_TASK_TITLE_LEN, R03_MIN_TRIALS, R04_MIN_ERROR_OCCURRENCES, TASK_RULE_VERSION,
};
pub use trials::{
    classify_trial_result, compute_delta_ms, summarize_trials, InMemoryTrialService,
    MIN_COMPARABLE_TRIALS,
};
