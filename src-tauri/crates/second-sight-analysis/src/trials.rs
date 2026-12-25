//! Serviço de ensaios pareados antes/depois (`SPEC.md` §7, `AC14`).
//!
//! Regras:
//! - `delta_ms = baseline_ms - alternative_ms` (com sinal: negativo = piora explícita).
//! - Tarefas não comparáveis (`comparable == false`) não entram no cálculo estatístico.
//! - Mediana exige `n >= 3` pares comparáveis.
//! - Soma dos ganhos (`total_measured_gain_ms`) agrega apenas pares comparáveis únicos.
//! - Ganho potencial projetado (`potential_gain_ms`) só é calculado quando `n >= 3`,
//!   a mediana é positiva e o usuário declarou frequência semanal explicitamente.

use std::collections::BTreeSet;
use std::sync::Mutex;

use second_sight_core::{DomainError, TrialRecord, TrialService as CoreTrialService, TrialSummary};
use uuid::Uuid;

/// Número mínimo de pares comparáveis para concluir medição pareada (`SPEC.md` §7).
pub const MIN_COMPARABLE_TRIALS: usize = 3;

/// Calcula `delta_ms = baseline_ms - alternative_ms` com sinal seguro.
pub fn compute_delta_ms(baseline_ms: u64, alternative_ms: u64) -> Result<i64, DomainError> {
    let diff = i128::from(baseline_ms) - i128::from(alternative_ms);
    i64::try_from(diff)
        .map_err(|_| DomainError::invalid_input("diferença de duração fora do intervalo suportado"))
}

/// Classificação textual explícita do resultado de um ensaio pareado.
#[must_use]
pub fn classify_trial_result(comparable: bool, delta_ms: i64) -> &'static str {
    if !comparable {
        "not_comparable"
    } else if delta_ms > 0 {
        "improvement"
    } else if delta_ms < 0 {
        "regression"
    } else {
        "neutral"
    }
}

/// Calcula o resumo estatístico pareado de forma pura, sem duplicar `record.id`.
pub fn summarize_trials(
    task_id: Uuid,
    records: &[TrialRecord],
    declared_weekly_frequency: Option<u32>,
) -> Result<TrialSummary, DomainError> {
    let mut seen_ids = BTreeSet::new();
    let mut deltas: Vec<i64> = Vec::new();
    let mut total_gain: i128 = 0;

    for rec in records {
        if rec.task_id != task_id || !rec.comparable {
            continue;
        }
        if !seen_ids.insert(rec.id) {
            continue;
        }
        let delta = compute_delta_ms(rec.baseline_ms, rec.alternative_ms)?;
        deltas.push(delta);
        total_gain += i128::from(delta);
    }

    let sample_count = deltas.len() as u64;
    let total_measured_gain_ms = i64::try_from(total_gain)
        .map_err(|_| DomainError::invalid_input("soma de ganhos fora do intervalo suportado"))?;

    let median_diff_ms =
        if deltas.len() >= MIN_COMPARABLE_TRIALS {
            deltas.sort_unstable();
            let mid = deltas.len() / 2;
            if deltas.len() % 2 == 1 {
                Some(deltas[mid])
            } else {
                let pair_sum = i128::from(deltas[mid - 1]) + i128::from(deltas[mid]);
                Some(i64::try_from(pair_sum / 2).map_err(|_| {
                    DomainError::invalid_input("mediana fora do intervalo suportado")
                })?)
            }
        } else {
            None
        };

    let potential_gain_ms = match (median_diff_ms, declared_weekly_frequency) {
        (Some(median), Some(freq)) if median > 0 && freq > 0 => {
            i64::try_from(i128::from(median) * i128::from(freq)).ok()
        }
        _ => None,
    };

    Ok(TrialSummary {
        task_id,
        sample_count,
        median_diff_ms,
        total_measured_gain_ms,
        potential_gain_ms,
        comparable_only: true,
    })
}

/// Implementação em memória de [`CoreTrialService`].
#[derive(Debug, Default)]
pub struct InMemoryTrialService {
    records: Mutex<Vec<TrialRecord>>,
}

impl InMemoryTrialService {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Lista todos os ensaios registrados para uma tarefa.
    pub fn records_for_task(&self, task_id: Uuid) -> Result<Vec<TrialRecord>, DomainError> {
        let guard = self
            .records
            .lock()
            .map_err(|_| DomainError::policy_unavailable("serviço de ensaios indisponível"))?;
        Ok(guard
            .iter()
            .filter(|r| r.task_id == task_id)
            .cloned()
            .collect())
    }

    /// Recalcula o resumo estatístico atual para uma tarefa.
    pub fn summary(
        &self,
        task_id: Uuid,
        declared_weekly_frequency: Option<u32>,
    ) -> Result<TrialSummary, DomainError> {
        let guard = self
            .records
            .lock()
            .map_err(|_| DomainError::policy_unavailable("serviço de ensaios indisponível"))?;
        summarize_trials(task_id, &guard, declared_weekly_frequency)
    }

    /// Conta quantos ensaios comparáveis foram registrados para uma tarefa.
    pub fn comparable_count(&self, task_id: Uuid) -> Result<u64, DomainError> {
        let guard = self
            .records
            .lock()
            .map_err(|_| DomainError::policy_unavailable("serviço de ensaios indisponível"))?;
        Ok(guard
            .iter()
            .filter(|r| r.task_id == task_id && r.comparable)
            .count() as u64)
    }
}

impl CoreTrialService for InMemoryTrialService {
    fn record(
        &self,
        task_id: Uuid,
        opportunity_id: Option<Uuid>,
        baseline_ms: u64,
        alternative_ms: u64,
        comparable: bool,
        declared_weekly_frequency: Option<u32>,
    ) -> Result<(TrialRecord, TrialSummary), DomainError> {
        let delta_ms = compute_delta_ms(baseline_ms, alternative_ms)?;
        let result = classify_trial_result(comparable, delta_ms).to_owned();

        let record = TrialRecord {
            id: Uuid::new_v4(),
            task_id,
            opportunity_id,
            baseline_ms,
            alternative_ms,
            comparable,
            result,
            created_at: second_sight_storage::current_utc_iso(),
        };

        let mut guard = self
            .records
            .lock()
            .map_err(|_| DomainError::policy_unavailable("serviço de ensaios indisponível"))?;
        guard.push(record.clone());
        let summary = summarize_trials(task_id, &guard, declared_weekly_frequency)?;
        Ok((record, summary))
    }
}
