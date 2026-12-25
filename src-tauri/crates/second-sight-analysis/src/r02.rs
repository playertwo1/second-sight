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

use std::collections::BTreeMap;

use second_sight_core::{ActivityInterval, ActivityState, OpaqueAppId};
use uuid::Uuid;

use crate::r01::{total_observed_active_ms, R01_MIN_OBSERVED_MS};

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

        for (app_id, events) in returns_by_app {
            if events.len() < config.min_returns {
                continue;
            }

            // Encontra a melhor janela deslizante por `app_id` em toda a sessão
            // (sem depender de buckets de 10 min).
            let mut left = 0usize;

            for right in 0..events.len() {
                while left < right
                    && events[right].at_ms.saturating_sub(events[left].at_ms) > config.window_ms
                {
                    left += 1;
                }

                let count = right - left + 1;
                if count < config.min_returns {
                    continue;
                }

                let window_start_ms = events[left].at_ms;
                let window_end_ms = events[right].end_ms;

                let mut interval_ids = Vec::new();
                let mut total_away_ms = 0u64;
                for ev in &events[left..=right] {
                    total_away_ms = total_away_ms.saturating_add(ev.away_duration_ms);
                    for id in ev.interval_ids {
                        if !interval_ids.contains(&id) {
                            interval_ids.push(id);
                        }
                    }
                }

                let observed_ms = run
                    .iter()
                    .filter(|iv| iv.end_ms > window_start_ms && iv.start_ms < window_end_ms)
                    .map(|iv| {
                        let s = iv.start_ms.max(window_start_ms);
                        let e = iv.end_ms.min(window_end_ms);
                        e.saturating_sub(s)
                    })
                    .fold(0u64, u64::saturating_add)
                    .max(total_away_ms);

                let coverage_bps = ((observed_ms.saturating_mul(10_000)) / config.window_ms.max(1))
                    .min(10_000) as u16;

                let candidate = R02Match {
                    session_id,
                    app_id,
                    count: count as u64,
                    window_start_ms,
                    window_end_ms,
                    window_ms: config.window_ms,
                    observed_ms,
                    coverage_bps,
                    interval_ids,
                };

                let replace = match best_by_app.get(&app_id) {
                    None => true,
                    Some(existing) => {
                        candidate.count > existing.count
                            || (candidate.count == existing.count
                                && candidate.coverage_bps > existing.coverage_bps)
                            || (candidate.count == existing.count
                                && candidate.coverage_bps == existing.coverage_bps
                                && candidate.window_start_ms < existing.window_start_ms)
                    }
                };
                if replace {
                    best_by_app.insert(app_id, candidate);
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
