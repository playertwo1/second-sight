//! Regra determinística `R02@1`: retornos curtos `< 30 s` ao mesmo app (`SPEC.md` §6, `AC10`).
//!
//! Detecta pelo menos 3 retornos curtos (`< 30_000 ms`) ao mesmo aplicativo
//! permitido `A` (padrão `A -> B -> A` estritamente adjacente, com `B != A` e
//! duração intermediária `< 30_000 ms`), exigindo mínimo de 5 minutos
//! (`300_000 ms`) observados na sessão.
//!
//! Invariante (`AC10`, §6):
//! - Nunca cruza sessão, `Idle`, `Unobserved`, bloqueio ou lacuna temporal.
//! - Nunca afirma que se trata da mesma operação interna.
//! - Nunca rotula troca de aplicativo como desperdício ou perda automática.

use std::collections::{BTreeMap, HashSet};

use second_sight_core::{ActivityInterval, ActivityState, OpaqueAppId};
use uuid::Uuid;

use crate::r01::{
    build_duration_prefix_sums, is_better_window, observed_ms_in_window, total_observed_active_ms,
    R01_MIN_OBSERVED_MS,
};

/// Chave canônica da regra `R02`.
pub const RULE_KEY: &str = "R02";

/// Versão congelada da regra `R02@1`.
pub const RULE_VERSION: u32 = 1;

/// Número mínimo de retornos curtos ao mesmo aplicativo permitido.
pub const R02_MIN_RETURNS: usize = 3;

/// Duração máxima (estritamente menor que) do afastamento intermediário para contar como retorno curto.
pub const R02_SHORT_RETURN_MAX_MS: u64 = 30_000;

/// Tempo mínimo observado (`Active`) na sessão em milissegundos (5 min).
pub const R02_MIN_OBSERVED_MS: u64 = R01_MIN_OBSERVED_MS;

/// Parâmetros configuráveis da regra `R02@1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct R02Config {
    pub min_returns: usize,
    pub short_return_max_ms: u64,
    pub min_observed_ms: u64,
    pub window_ms: u64,
}

impl Default for R02Config {
    fn default() -> Self {
        Self {
            min_returns: R02_MIN_RETURNS,
            short_return_max_ms: R02_SHORT_RETURN_MAX_MS,
            min_observed_ms: R02_MIN_OBSERVED_MS,
            window_ms: 600_000,
        }
    }
}

/// Evidência de um único retorno curto `A -> B -> A`.
#[derive(Debug, Clone, Copy)]
struct ShortReturnEvent {
    at_ms: u64,
    end_ms: u64,
    away_duration_ms: u64,
    interval_ids: [Uuid; 3],
}

/// Candidato escalar de janela vencedora para diferir a coleta de `interval_ids`.
#[derive(Debug, Clone, Copy)]
struct R02WindowCandidate {
    left: usize,
    right: usize,
    count: u64,
    window_start_ms: u64,
    window_end_ms: u64,
    observed_ms: u64,
    coverage_bps: u16,
}

/// Detecção bruta da regra `R02@1` antes da montagem da `Opportunity`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct R02Match {
    pub session_id: Uuid,
    pub app_id: OpaqueAppId,
    pub count: u64,
    pub window_start_ms: u64,
    pub window_end_ms: u64,
    pub window_ms: u64,
    pub observed_ms: u64,
    pub coverage_bps: u16,
    pub interval_ids: Vec<Uuid>,
}

/// Avalia a regra `R02@1` sobre os intervalos de uma sessão.
#[must_use]
pub fn evaluate_r02(
    session_id: Uuid,
    intervals: &[ActivityInterval],
    config: R02Config,
) -> Vec<R02Match> {
    let mut session_intervals: Vec<&ActivityInterval> = intervals
        .iter()
        .filter(|iv| iv.session_id == session_id && iv.end_ms > iv.start_ms)
        .collect();
    session_intervals.sort_by_key(|iv| (iv.start_ms, iv.end_ms));

    let session_observed_ms = total_observed_active_ms(session_id, intervals);
    if session_observed_ms < config.min_observed_ms {
        return Vec::new();
    }

    // Divide em corridas contíguas estritas de `Active(app)`.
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

    let mut best_by_app: BTreeMap<OpaqueAppId, R02Match> = BTreeMap::new();

    for run in runs {
        if run.len() < 3 {
            continue;
        }

        let mut returns_by_app: BTreeMap<OpaqueAppId, Vec<ShortReturnEvent>> = BTreeMap::new();

        for triple in run.windows(3) {
            let first = triple[0];
            let mid = triple[1];
            let back = triple[2];

            // Adjacência estrita obrigatória (AC10).
            if first.end_ms != mid.start_ms || mid.end_ms != back.start_ms {
                continue;
            }

            if let (Some(a1), Some(b), Some(a2)) = (first.app_id, mid.app_id, back.app_id) {
                let away_duration_ms = mid.end_ms.saturating_sub(mid.start_ms);
                if a1 == a2 && a1 != b && away_duration_ms < config.short_return_max_ms {
                    returns_by_app
                        .entry(a1)
                        .or_default()
                        .push(ShortReturnEvent {
                            at_ms: mid.start_ms,
                            end_ms: back.end_ms,
                            away_duration_ms,
                            interval_ids: [first.id, mid.id, back.id],
                        });
                }
            }
        }

        if returns_by_app.is_empty() {
            continue;
        }

        let prefix = build_duration_prefix_sums(&run);
        let span_denom = config.window_ms.max(1);

        for (app_id, events) in returns_by_app {
            if events.len() < config.min_returns {
                continue;
            }

            // Encontra a melhor janela deslizante por `app_id` em toda a sessão
            // (sem depender de buckets de 10 min).
            let mut left = 0usize;
            let mut running_away_ms = 0u64;
            let mut best_in_run: Option<R02WindowCandidate> = None;

            for right in 0..events.len() {
                running_away_ms = running_away_ms.saturating_add(events[right].away_duration_ms);
                while left < right
                    && events[right].at_ms.saturating_sub(events[left].at_ms) > config.window_ms
                {
                    running_away_ms = running_away_ms.saturating_sub(events[left].away_duration_ms);
                    left += 1;
                }

                let count = right - left + 1;
                if count < config.min_returns {
                    continue;
                }

                let window_start_ms = events[left].at_ms;
                let window_end_ms = events[right].end_ms;

                let observed_ms =
                    observed_ms_in_window(&run, &prefix, window_start_ms, window_end_ms)
                        .max(running_away_ms);

                let coverage_bps =
                    ((observed_ms.saturating_mul(10_000)) / span_denom).min(10_000) as u16;

                let candidate = R02WindowCandidate {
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
                let replace = match best_by_app.get(&app_id) {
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
                    let window_slice = &events[best.left..=best.right];
                    let capacity = window_slice.len().saturating_mul(2).saturating_add(1);
                    let mut seen = HashSet::with_capacity(capacity);
                    let mut interval_ids = Vec::with_capacity(capacity);
                    for ev in window_slice {
                        for id in ev.interval_ids {
                            if seen.insert(id) {
                                interval_ids.push(id);
                            }
                        }
                    }

                    best_by_app.insert(
                        app_id,
                        R02Match {
                            session_id,
                            app_id,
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

    let mut matches: Vec<R02Match> = best_by_app.into_values().collect();
    matches.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| b.coverage_bps.cmp(&a.coverage_bps))
            .then_with(|| a.window_start_ms.cmp(&b.window_start_ms))
            .then_with(|| a.app_id.cmp(&b.app_id))
    });

    matches
}
