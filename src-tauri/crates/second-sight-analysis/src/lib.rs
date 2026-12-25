//! Análise determinística do Second Sight (catálogo R05, tarefas R03/R04,
//! ensaios pareados e planos Markdown R06).
//!
//! As regras `R01`/`R02`, `engine` e `review` são implementadas em S05.

pub mod plans;
pub mod shortcuts;
pub mod tasks;
pub mod trials;

pub use plans::{MarkdownPlanService, MAX_PLAN_DESCRIPTION_LEN, SAFE_TEMPLATE_IDS};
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
