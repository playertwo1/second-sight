//! Regra determinística `R01@1`: alternância frequente `A ↔ B` (`SPEC.md` §6, `AC10`).
//!
//! Detecta pares não ordenados `A ↔ B` (`A != B`) com pelo menos 4 transições
//! adjacentes estritas `Active(A) -> Active(B)` ou `Active(B) -> Active(A)`
//! dentro de uma janela deslizante de 10 minutos (`600_000 ms`) observados,
//! exigindo no mínimo 5 minutos (`300_000 ms`) observados na sessão.
//!
//! Invariante (`AC10`): nunca cruza sessão, `Idle`, `Unobserved`, bloqueio ou
//! lacuna temporal (`prev.end_ms != next.start_ms`).

use std::collections::{BTreeMap, HashSet};

use second_sight_core::{ActivityInterval, ActivityState, OpaqueAppId};
use uuid::Uuid;

/// Chave canônica da regra `R01`.
pub const RULE_KEY: &str = "R01";

/// Versão congelada da regra `R01@1`.
pub const RULE_VERSION: u32 = 1;

/// Número mínimo de transições adjacentes `A ↔ B` na janela.
pub const R01_MIN_TRANSITIONS: usize = 4;

/// Tamanho da janela deslizante em milissegundos (10 min).
pub const R01_WINDOW_MS: u64 = 600_000;

/// Tempo mínimo observado (`Active`) na sessão em milissegundos (5 min).
pub const R01_MIN_OBSERVED_MS: u64 = 300_000;

/// Par não ordenado e normalizado `(low, high)` com `low < high`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnorderedAppPair {
    pub first: OpaqueAppId,
    pub second: OpaqueAppId,
}

impl UnorderedAppPair {
    /// Constrói o par normalizado, retornando `None` se `a == b`.
    #[must_use]
    pub fn new(a: OpaqueAppId, b: OpaqueAppId) -> Option<Self> {
        if a == b {
            None
        } else if a < b {
            Some(Self {
                first: a,
                second: b,
            })
        } else {
            Some(Self {
                first: b,
                second: a,
            })
        }
    }

    /// Chave estável para deduplicação.
    #[must_use]
    pub fn dedup_token(&self) -> String {
        format!("{}<->{}", self.first, self.second)
    }
}

/// Detecção bruta da regra `R01@1` antes da montagem da `Opportunity`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct R01Match {
    pub session_id: Uuid,
    pub pair: UnorderedAppPair,
    pub count: u64,
    pub window_start_ms: u64,
    pub window_end_ms: u64,
    pub window_ms: u64,
    pub observed_ms: u64,
    pub coverage_bps: u16,
    pub interval_ids: Vec<Uuid>,
}

/// Transição adjacente estrita dentro de uma corrida contígua de intervalos `Active`.
#[derive(Debug, Clone, Copy)]
struct AdjacentTransition {
    at_ms: u64,
    from_interval_id: Uuid,
    to_interval_id: Uuid,
}

/// Candidato escalar de janela vencedora para diferir a coleta de `interval_ids`.
#[derive(Debug, Clone, Copy)]
struct R01WindowCandidate {
    left: usize,
    right: usize,
    count: u64,
    window_start_ms: u64,
    window_end_ms: u64,
    observed_ms: u64,
    coverage_bps: u16,
}

/// Pré-computa somas de prefixo das durações de uma corrida contígua de intervalos `Active`.
#[must_use]
pub(crate) fn build_duration_prefix_sums(run: &[&ActivityInterval]) -> Vec<u64> {
    let mut prefix = Vec::with_capacity(run.len() + 1);
    prefix.push(0u64);
    let mut acc = 0u64;
    for iv in run {
        acc = acc.saturating_add(iv.end_ms.saturating_sub(iv.start_ms));
        prefix.push(acc);
    }
    prefix
}

/// Calcula o tempo observado dentro de `[window_start_ms, window_end_ms]` em `O(log N)`
/// usando `partition_point` e somas de prefixo pré-computadas.
#[must_use]
pub(crate) fn observed_ms_in_window(
    run: &[&ActivityInterval],
    prefix: &[u64],
    window_start_ms: u64,
    window_end_ms: u64,
) -> u64 {
    if run.is_empty() || window_end_ms <= window_start_ms {
        return 0;
    }

    let lo = run.partition_point(|iv| iv.end_ms <= window_start_ms);
    let hi = run.partition_point(|iv| iv.start_ms < window_end_ms);
    if lo >= hi {
        return 0;
    }

    if lo + 1 == hi {
        let iv = run[lo];
        return iv
            .end_ms
            .min(window_end_ms)
            .saturating_sub(iv.start_ms.max(window_start_ms));
    }

    let first = run[lo];
    let first_ms = first
        .end_ms
        .min(window_end_ms)
        .saturating_sub(first.start_ms.max(window_start_ms));

    let last = run[hi - 1];
    let last_ms = last
        .end_ms
        .min(window_end_ms)
        .saturating_sub(last.start_ms.max(window_start_ms));

    let middle_ms = prefix[hi - 1].saturating_sub(prefix[lo + 1]);
    first_ms.saturating_add(middle_ms).saturating_add(last_ms)
}

/// Critério determinístico de desempate entre janelas candidatas:
/// maior `count`, depois maior `coverage_bps`, depois menor `window_start_ms`.
#[must_use]
pub(crate) fn is_better_window(
    cand_count: u64,
    cand_coverage_bps: u16,
    cand_window_start_ms: u64,
    existing_count: u64,
    existing_coverage_bps: u16,
    existing_window_start_ms: u64,
) -> bool {
    cand_count > existing_count
        || (cand_count == existing_count && cand_coverage_bps > existing_coverage_bps)
        || (cand_count == existing_count
            && cand_coverage_bps == existing_coverage_bps
            && cand_window_start_ms < existing_window_start_ms)
}

/// Parâmetros configuráveis da regra `R01@1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R01Config {
    pub min_transitions: usize,
    pub window_ms: u64,
    pub min_observed_ms: u64,
}

impl Default for R01Config {
    fn default() -> Self {
        Self {
            min_transitions: R01_MIN_TRANSITIONS,
            window_ms: R01_WINDOW_MS,
            min_observed_ms: R01_MIN_OBSERVED_MS,
        }
    }
}

/// Calcula o total de tempo `Active` observado da sessão em milissegundos.
#[must_use]
pub fn total_observed_active_ms(session_id: Uuid, intervals: &[ActivityInterval]) -> u64 {
    intervals
        .iter()
        .filter(|iv| iv.session_id == session_id && iv.state == ActivityState::Active)
        .filter(|iv| iv.app_id.is_some() && iv.end_ms > iv.start_ms)
        .map(|iv| iv.end_ms.saturating_sub(iv.start_ms))
        .fold(0u64, u64::saturating_add)
}

/// Avalia a regra `R01@1` sobre os intervalos de uma sessão.
///
/// Retorna apenas correspondências cujas transições são estritamente adjacentes
/// dentro da mesma corrida contígua de intervalos `Active` permitidos.
#[must_use]
pub fn evaluate_r01(
    session_id: Uuid,
    intervals: &[ActivityInterval],
    config: R01Config,
) -> Vec<R01Match> {
    let mut session_intervals: Vec<&ActivityInterval> = intervals
        .iter()
        .filter(|iv| iv.session_id == session_id && iv.end_ms > iv.start_ms)
        .collect();
    session_intervals.sort_by_key(|iv| (iv.start_ms, iv.end_ms));

    let session_observed_ms = total_observed_active_ms(session_id, intervals);
    if session_observed_ms < config.min_observed_ms {
        return Vec::new();
    }

    // Divide a linha do tempo em corridas contíguas estritas de `Active(app)`.
    // Qualquer `Idle`, `Unobserved`, `app_id == None` ou lacuna temporal quebra a corrida.
    let mut runs: Vec<Vec<&ActivityInterval>> = Vec::new();
    let mut current_run: Vec<&ActivityInterval> = Vec::new();

    for iv in session_intervals {
        let is_valid_active = iv.state == ActivityState::Active && iv.app_id.is_some();
        if !is_valid_active {
            if !current_run.is_empty() {
                runs.push(std::mem::take(&mut current_run));
            }
            continue;
        }

        if let Some(prev) = current_run.last() {
            if prev.end_ms != iv.start_ms {
                runs.push(std::mem::take(&mut current_run));
            }
        }
        current_run.push(iv);
    }
    if !current_run.is_empty() {
        runs.push(current_run);
    }

    let mut best_by_pair: BTreeMap<UnorderedAppPair, R01Match> = BTreeMap::new();

    for run in runs {
        if run.len() < 2 {
            continue;
        }

        // Agrupa transições adjacentes `A <-> B` dentro desta corrida contígua.
        let mut by_pair: BTreeMap<UnorderedAppPair, Vec<AdjacentTransition>> = BTreeMap::new();
        for pair_window in run.windows(2) {
            let prev = pair_window[0];
            let next = pair_window[1];
            if prev.end_ms != next.start_ms {
                continue;
            }
            if let (Some(a), Some(b)) = (prev.app_id, next.app_id) {
                if let Some(pair) = UnorderedAppPair::new(a, b) {
                    by_pair.entry(pair).or_default().push(AdjacentTransition {
                        at_ms: next.start_ms,
                        from_interval_id: prev.id,
                        to_interval_id: next.id,
                    });
                }
            }
        }

        if by_pair.is_empty() {
            continue;
        }

        let prefix = build_duration_prefix_sums(&run);
        let run_start_ms = run.first().map_or(0, |iv| iv.start_ms);
        let run_end_ms = run.last().map_or(0, |iv| iv.end_ms);
        let span_denom = config.window_ms.max(1);
        let run_span_clamped = run_end_ms
            .saturating_sub(run_start_ms)
            .min(config.window_ms);

        for (pair, transitions) in by_pair {
            if transitions.len() < config.min_transitions {
                continue;
            }

            // Encontra a melhor janela deslizante de `config.window_ms` com >= min_transitions
            // por par `(A <-> B)` em toda a sessão (sem depender de buckets de 10 min).
            let mut left = 0usize;
            let mut best_in_run: Option<R01WindowCandidate> = None;

            for right in 0..transitions.len() {
                while left < right
                    && transitions[right]
                        .at_ms
                        .saturating_sub(transitions[left].at_ms)
                        > config.window_ms
                {
                    left += 1;
                }

                let count = right - left + 1;
                if count < config.min_transitions {
                    continue;
                }

                let window_start_ms = transitions[left].at_ms;
                let window_end_ms = transitions[right].at_ms;

                let observed_ms =
                    observed_ms_in_window(&run, &prefix, window_start_ms, window_end_ms);

                // Se a corrida inteira cobre a janela, a cobertura é baseada na proporção
                // observada sobre a janela configurada (limitada a 10_000 bps).
                let effective_obs = observed_ms.max(run_span_clamped);
                let coverage_bps =
                    ((effective_obs.saturating_mul(10_000)) / span_denom).min(10_000) as u16;

                let candidate = R01WindowCandidate {
                    left,
                    right,
                    count: count as u64,
                    window_start_ms,
                    window_end_ms,
                    observed_ms,
                    coverage_bps,
                };

                let replace_in_run = match best_in_run {
                    None => true,
                    Some(existing) => is_better_window(
                        candidate.count,
                        candidate.coverage_bps,
                        candidate.window_start_ms,
                        existing.count,
                        existing.coverage_bps,
                        existing.window_start_ms,
                    ),
                };
                if replace_in_run {
                    best_in_run = Some(candidate);
                }
            }

            if let Some(best) = best_in_run {
                let replace = match best_by_pair.get(&pair) {
                    None => true,
                    Some(existing) => is_better_window(
                        best.count,
                        best.coverage_bps,
                        best.window_start_ms,
                        existing.count,
                        existing.coverage_bps,
                        existing.window_start_ms,
                    ),
                };
                if replace {
                    let window_slice = &transitions[best.left..=best.right];
                    let capacity = window_slice.len().saturating_add(1);
                    let mut seen = HashSet::with_capacity(capacity);
                    let mut interval_ids = Vec::with_capacity(capacity);
                    for t in window_slice {
                        if seen.insert(t.from_interval_id) {
                            interval_ids.push(t.from_interval_id);
                        }
                        if seen.insert(t.to_interval_id) {
                            interval_ids.push(t.to_interval_id);
                        }
                    }

                    best_by_pair.insert(
                        pair,
                        R01Match {
                            session_id,
                            pair,
                            count: best.count,
                            window_start_ms: best.window_start_ms,
                            window_end_ms: best.window_end_ms,
                            window_ms: config.window_ms,
                            observed_ms: best.observed_ms,
                            coverage_bps: best.coverage_bps,
                            interval_ids,
                        },
                    );
                }
            }
        }
    }

    let mut matches: Vec<R01Match> = best_by_pair.into_values().collect();
    matches.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| b.coverage_bps.cmp(&a.coverage_bps))
            .then_with(|| a.window_start_ms.cmp(&b.window_start_ms))
            .then_with(|| a.pair.cmp(&b.pair))
    });

    matches
}

#[cfg(test)]
mod tests {
    use second_sight_core::ObservationQuality;

    use super::*;

    fn make_active(
        session_id: Uuid,
        app: OpaqueAppId,
        start_ms: u64,
        end_ms: u64,
    ) -> ActivityInterval {
        ActivityInterval {
            id: Uuid::new_v4(),
            session_id,
            app_id: Some(app),
            start_ms,
            end_ms,
            state: ActivityState::Active,
            quality: ObservationQuality::Observed,
        }
    }

    fn naive_observed_ms(
        run: &[&ActivityInterval],
        window_start_ms: u64,
        window_end_ms: u64,
    ) -> u64 {
        run.iter()
            .filter(|iv| iv.end_ms > window_start_ms && iv.start_ms < window_end_ms)
            .map(|iv| {
                let s = iv.start_ms.max(window_start_ms);
                let e = iv.end_ms.min(window_end_ms);
                e.saturating_sub(s)
            })
            .fold(0u64, u64::saturating_add)
    }

    #[test]
    fn observed_ms_in_window_matches_naive_across_edge_cases() {
        let sid = Uuid::new_v4();
        let a = OpaqueAppId::from_normalized_key("code");
        let b = OpaqueAppId::from_normalized_key("explorer");

        // Empty run
        let empty: Vec<&ActivityInterval> = Vec::new();
        let empty_prefix = build_duration_prefix_sums(&empty);
        assert_eq!(observed_ms_in_window(&empty, &empty_prefix, 0, 100), 0);

        let owned = [
            make_active(sid, a, 100, 250),
            make_active(sid, b, 250, 400),
            make_active(sid, a, 400, 520),
            make_active(sid, b, 520, 700),
        ];
        let run: Vec<&ActivityInterval> = owned.iter().collect();
        let prefix = build_duration_prefix_sums(&run);

        let probe_points = [0, 50, 100, 150, 250, 300, 400, 460, 520, 600, 700, 800];
        for &ws in &probe_points {
            for &we in &probe_points {
                assert_eq!(
                    observed_ms_in_window(&run, &prefix, ws, we),
                    naive_observed_ms(&run, ws, we),
                    "mismatch for window [{ws}, {we}]"
                );
            }
        }
    }
}
