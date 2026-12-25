//! Gerador determinístico de dataset rotulado (S01.3, §18 PR-01).
//!
//! Produz uma linha do tempo contígua e sem sobreposição com atividades de apps
//! permitidos, ociosidade, bloqueio de sessão e lacunas anônimas (`unobserved`,
//! usadas para apps bloqueados e pausas). Cada troca entre dois apps permitidos
//! é rotulada como `necessary` (troca de contexto real) ou `incidental`.
//!
//! O mesmo `seed` sempre produz o mesmo JSON (PRNG SplitMix64, sem dependências).

use serde::Serialize;

use crate::apps::{allowed_apps, SimApp};

/// Versão do esquema do JSON gerado.
pub const SCHEMA_VERSION: u32 = 1;

/// Configuração do gerador.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatasetConfig {
    pub seed: u64,
    pub segments: usize,
}

impl Default for DatasetConfig {
    fn default() -> Self {
        Self {
            seed: 42,
            segments: 120,
        }
    }
}

/// Atividade de um segmento da linha do tempo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Activity {
    /// App permitido em primeiro plano (nome-base do processo).
    App { process: String },
    /// Sem entrada do usuário acima do limiar de ociosidade.
    Idle,
    /// Sessão bloqueada.
    Locked,
    /// Lacuna anônima: app bloqueado, coleta pausada ou dado não observado.
    Unobserved,
}

/// Segmento contíguo `[start_ms, end_ms)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Segment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub activity: Activity,
}

/// Rótulo de ground truth para uma troca entre apps permitidos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionLabel {
    /// Troca necessária para a tarefa (oportunidade de melhoria candidata).
    Necessary,
    /// Troca incidental, sem valor de tarefa.
    Incidental,
}

/// Troca rotulada `from -> to` em `at_ms`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LabeledTransition {
    pub at_ms: u64,
    pub from: String,
    pub to: String,
    pub label: TransitionLabel,
}

/// Contagens-resumo do dataset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub segments: usize,
    pub total_ms: u64,
    pub app_ms: u64,
    pub idle_ms: u64,
    pub locked_ms: u64,
    pub unobserved_ms: u64,
    pub transitions: usize,
    pub necessary_transitions: usize,
    pub incidental_transitions: usize,
}

/// Dataset completo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LabeledDataset {
    pub schema_version: u32,
    pub seed: u64,
    pub segments: Vec<Segment>,
    pub transitions: Vec<LabeledTransition>,
    pub summary: Summary,
}

/// PRNG SplitMix64: pequeno, determinístico e sem dependências.
#[derive(Debug, Clone)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Valor uniforme em `[0, bound)`. `bound` deve ser maior que zero.
    pub fn below(&mut self, bound: u64) -> u64 {
        self.next_u64() % bound.max(1)
    }

    /// Valor uniforme em `[lo, hi)`. Se `hi <= lo`, retorna `lo`.
    pub fn range(&mut self, lo: u64, hi: u64) -> u64 {
        if hi <= lo {
            lo
        } else {
            lo + self.below(hi - lo)
        }
    }
}

/// Gera o dataset rotulado para a configuração dada.
#[must_use]
pub fn generate(config: DatasetConfig) -> LabeledDataset {
    let apps: Vec<SimApp> = allowed_apps();
    let mut rng = SplitMix64::new(config.seed);
    let mut segments = Vec::with_capacity(config.segments);
    let mut transitions = Vec::new();

    let mut now_ms: u64 = 0;
    let mut current_app: Option<usize> = None;
    let mut previous_was_app = false;

    for _ in 0..config.segments {
        let roll = rng.below(100);
        let (activity, duration_ms) = match roll {
            // Permanência ou troca entre apps permitidos.
            0..=54 => {
                let idx = match current_app {
                    Some(c) if rng.below(100) < 60 => c,
                    _ => rng.below(apps.len() as u64) as usize,
                };
                let process = apps[idx].process_name.to_owned();
                let duration = rng.range(30_000, 300_000);

                if previous_was_app {
                    if let Some(prev) = current_app {
                        if prev != idx {
                            let label = if rng.below(100) < 60 {
                                TransitionLabel::Necessary
                            } else {
                                TransitionLabel::Incidental
                            };
                            transitions.push(LabeledTransition {
                                at_ms: now_ms,
                                from: apps[prev].process_name.to_owned(),
                                to: process.clone(),
                                label,
                            });
                        }
                    }
                }
                current_app = Some(idx);
                (Activity::App { process }, duration)
            }
            55..=69 => (Activity::Idle, rng.range(60_000, 600_000)),
            70..=73 => (Activity::Locked, rng.range(120_000, 900_000)),
            _ => (Activity::Unobserved, rng.range(20_000, 180_000)),
        };

        previous_was_app = matches!(activity, Activity::App { .. });
        if !previous_was_app {
            current_app = None;
        }
        let end_ms = now_ms + duration_ms;
        segments.push(Segment {
            start_ms: now_ms,
            end_ms,
            activity,
        });
        now_ms = end_ms;
    }

    let summary = summarize(&segments, &transitions);
    LabeledDataset {
        schema_version: SCHEMA_VERSION,
        seed: config.seed,
        segments,
        transitions,
        summary,
    }
}

fn summarize(segments: &[Segment], transitions: &[LabeledTransition]) -> Summary {
    let mut s = Summary {
        segments: segments.len(),
        total_ms: 0,
        app_ms: 0,
        idle_ms: 0,
        locked_ms: 0,
        unobserved_ms: 0,
        transitions: transitions.len(),
        necessary_transitions: 0,
        incidental_transitions: 0,
    };
    for seg in segments {
        let d = seg.end_ms - seg.start_ms;
        s.total_ms += d;
        match seg.activity {
            Activity::App { .. } => s.app_ms += d,
            Activity::Idle => s.idle_ms += d,
            Activity::Locked => s.locked_ms += d,
            Activity::Unobserved => s.unobserved_ms += d,
        }
    }
    for t in transitions {
        match t.label {
            TransitionLabel::Necessary => s.necessary_transitions += 1,
            TransitionLabel::Incidental => s.incidental_transitions += 1,
        }
    }
    s
}

/// Serializa o dataset como JSON indentado.
#[must_use]
pub fn to_pretty_json(dataset: &LabeledDataset) -> String {
    serde_json::to_string_pretty(dataset).unwrap_or_else(|_| "{}".to_owned())
}

#[cfg(test)]
mod tests {
    use super::{generate, to_pretty_json, Activity, DatasetConfig, SplitMix64, TransitionLabel};
    use crate::apps::{blocked_apps, SIM_APPS};
    use crate::canaries::canaries_found_in;

    fn config(seed: u64, segments: usize) -> DatasetConfig {
        DatasetConfig { seed, segments }
    }

    #[test]
    fn splitmix_is_deterministic_and_seed_sensitive() {
        let mut a = SplitMix64::new(7);
        let mut b = SplitMix64::new(7);
        let mut c = SplitMix64::new(8);
        let seq_a: Vec<u64> = (0..8).map(|_| a.next_u64()).collect();
        let seq_b: Vec<u64> = (0..8).map(|_| b.next_u64()).collect();
        let seq_c: Vec<u64> = (0..8).map(|_| c.next_u64()).collect();
        assert_eq!(seq_a, seq_b);
        assert_ne!(seq_a, seq_c);
    }

    #[test]
    fn same_seed_produces_byte_identical_json() {
        let first = to_pretty_json(&generate(config(42, 200)));
        let second = to_pretty_json(&generate(config(42, 200)));
        assert_eq!(first, second);
    }

    #[test]
    fn different_seeds_produce_different_datasets() {
        let a = generate(config(1, 200));
        let b = generate(config(2, 200));
        assert_ne!(a.segments, b.segments);
    }

    #[test]
    fn timeline_is_contiguous_non_overlapping_and_non_empty() {
        let ds = generate(config(42, 300));
        assert_eq!(ds.segments.len(), 300);
        let mut expected_start = 0u64;
        for seg in &ds.segments {
            assert_eq!(
                seg.start_ms, expected_start,
                "lacuna ou sobreposição na linha do tempo"
            );
            assert!(seg.end_ms > seg.start_ms);
            expected_start = seg.end_ms;
        }
        assert_eq!(ds.summary.total_ms, expected_start);
        assert_eq!(
            ds.summary.total_ms,
            ds.summary.app_ms
                + ds.summary.idle_ms
                + ds.summary.locked_ms
                + ds.summary.unobserved_ms
        );
    }

    #[test]
    fn covers_every_activity_kind() {
        let ds = generate(config(42, 300));
        let has = |pred: fn(&Activity) -> bool| ds.segments.iter().any(|s| pred(&s.activity));
        assert!(has(|a| matches!(a, Activity::App { .. })), "sem apps");
        assert!(has(|a| matches!(a, Activity::Idle)), "sem idle");
        assert!(has(|a| matches!(a, Activity::Locked)), "sem lock");
        assert!(has(|a| matches!(a, Activity::Unobserved)), "sem lacunas");
    }

    #[test]
    fn transitions_are_labeled_between_consecutive_distinct_allowed_apps() {
        let ds = generate(config(42, 400));
        assert!(!ds.transitions.is_empty(), "sem transições");
        let has_necessary = ds
            .transitions
            .iter()
            .any(|t| t.label == TransitionLabel::Necessary);
        let has_incidental = ds
            .transitions
            .iter()
            .any(|t| t.label == TransitionLabel::Incidental);
        assert!(
            has_necessary && has_incidental,
            "ambos os rótulos devem existir"
        );

        for t in &ds.transitions {
            assert_ne!(t.from, t.to);
            // A troca acontece no início de um segmento App precedido por outro App.
            let idx = ds
                .segments
                .iter()
                .position(|s| s.start_ms == t.at_ms)
                .expect("transição sem segmento correspondente");
            assert_eq!(
                ds.segments[idx].activity,
                Activity::App {
                    process: t.to.clone()
                }
            );
            assert!(idx > 0);
            assert_eq!(
                ds.segments[idx - 1].activity,
                Activity::App {
                    process: t.from.clone()
                }
            );
        }
        assert_eq!(
            ds.summary.necessary_transitions + ds.summary.incidental_transitions,
            ds.transitions.len()
        );
    }

    #[test]
    fn dataset_never_names_blocked_apps_or_contains_canaries() {
        let ds = generate(config(42, 400));
        let json = to_pretty_json(&ds);
        for blocked in blocked_apps() {
            assert!(
                !json.contains(blocked.process_name),
                "app bloqueado no dataset"
            );
        }
        assert!(canaries_found_in(&json).is_empty(), "canário no dataset");
        let allowed: Vec<&str> = SIM_APPS
            .iter()
            .filter(|a| a.class == crate::apps::AppClass::Allowed)
            .map(|a| a.process_name)
            .collect();
        for seg in &ds.segments {
            if let Activity::App { process } = &seg.activity {
                assert!(allowed.contains(&process.as_str()));
            }
        }
    }

    #[test]
    fn default_config_is_the_documented_baseline() {
        let cfg = DatasetConfig::default();
        assert_eq!(cfg.seed, 42);
        assert_eq!(cfg.segments, 120);
    }
}
