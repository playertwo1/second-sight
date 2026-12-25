//! Análise determinística do Second Sight (`S05`: regras `R01`/`R02`, evidências,
//! deduplicação e feedback).
//!
//! Zero dependência de LLM, GPU ou rede.

pub mod engine;
pub mod r01;
pub mod r02;
pub mod review;

pub use engine::{
    is_valid_status_transition, DeduplicationKey, DeterministicPatternEngine,
    MAX_SESSION_SUGGESTIONS,
};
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
