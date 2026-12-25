//! Motor determinístico de regras `R01@1`/`R02@1`, deduplicação e limite de sessão.
//!
//! Implementa [`second_sight_core::PatternEngine`] sem dependência de LLM, GPU ou rede.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

use second_sight_core::{
    ActivityInterval, DomainError, Opportunity, OpportunityConfidence, OpportunityEvidence,
    OpportunityStatus, PatternEngine, SCHEMA_VERSION,
};
use second_sight_storage::current_utc_iso;
use uuid::Uuid;

use crate::r01::{evaluate_r01, R01Config, RULE_KEY as R01_KEY, RULE_VERSION as R01_VERSION};
use crate::r02::{evaluate_r02, R02Config, RULE_KEY as R02_KEY, RULE_VERSION as R02_VERSION};

/// Limite máximo de sugestões no resumo da sessão (`SPEC.md` §6).
pub const MAX_SESSION_SUGGESTIONS: usize = 3;

/// Namespace fixo para geração determinística de IDs de oportunidade e evidência.
const OPP_ID_NAMESPACE: &[u8] = b"second-sight-opportunity-v1:";
const EVID_ID_NAMESPACE: &[u8] = b"second-sight-evidence-v1:";

/// Chave canônica de deduplicação por sessão `(rule_key, rule_version, target)`.
///
/// O campo `window_bucket` é mantido fixo em `0` para compatibilidade de contrato:
/// na `SPEC.md` §6 (S05.4), cada `(session_id, rule_key, rule_version, target)` gera
/// no máximo 1 sugestão por sessão.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeduplicationKey {
    pub rule_key: String,
    pub rule_version: u32,
    pub target: String,
    pub window_bucket: u64,
}

impl DeduplicationKey {
    #[must_use]
    pub fn new(
        rule_key: impl Into<String>,
        rule_version: u32,
        target: impl Into<String>,
        _window_start_ms: u64,
        _window_ms: u64,
    ) -> Self {
        Self {
            rule_key: rule_key.into(),
            rule_version,
            target: target.into(),
            window_bucket: 0,
        }
    }

    /// Representação estável para persistência/cooldown.
    #[must_use]
    pub fn cooldown_key(&self) -> String {
        format!("{}@{}::{}", self.rule_key, self.rule_version, self.target)
    }
}

/// Calcula quantas sessões futuras distintas devem ser puladas após `dismiss_count` descartes.
///
/// Backoff exponencial limitado (`AC12`, S05.5):
/// - 1º descarte: `2` sessões;
/// - 2º descarte: `4` sessões;
/// - 3º+ descarte: `8` sessões (cap exponencial).
#[must_use]
pub const fn cooldown_skip_sessions(dismiss_count: u32) -> u32 {
    match dismiss_count {
        0 => 0,
        1 => 2,
        2 => 4,
        _ => 8,
    }
}

/// Estado de cooldown entre sessões para uma chave `(rule_key@version::target)`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct CooldownState {
    dismiss_count: u32,
    remaining_skip_sessions: u32,
    skipped_sessions: BTreeSet<Uuid>,
}

type SessionDedupKey = (Uuid, String, u32, String);
type DedupCandidate = (DeduplicationKey, u64, Opportunity);

/// Valida transições permitidas no ciclo de vida de uma oportunidade (`SPEC.md` §6).
///
/// Fluxo: `candidate → needs_confirmation → actionable | dismissed → trial → measured → archived`.
#[must_use]
pub const fn is_valid_status_transition(from: OpportunityStatus, to: OpportunityStatus) -> bool {
    use OpportunityStatus::*;
    matches!(
        (from, to),
        (Candidate, NeedsConfirmation)
            | (NeedsConfirmation, Actionable)
            | (NeedsConfirmation, Dismissed)
            | (Actionable, Trial)
            | (Actionable, Dismissed)
            | (Actionable, Archived)
            | (Trial, Measured)
            | (Trial, Dismissed)
            | (Measured, Archived)
            | (Dismissed, Archived)
    )
}

/// Motor determinístico configurável para `R01@1` e `R02@1`.
#[derive(Debug)]
pub struct DeterministicPatternEngine {
    pub r01: R01Config,
    pub r02: R02Config,
    pub max_suggestions: usize,
    suppressed_in_session: BTreeSet<(Uuid, String)>,
    cooldowns: Mutex<BTreeMap<String, CooldownState>>,
}

impl Clone for DeterministicPatternEngine {
    fn clone(&self) -> Self {
        let cooldowns = self.lock_cooldowns().clone();
        Self {
            r01: self.r01,
            r02: self.r02,
            max_suggestions: self.max_suggestions,
            suppressed_in_session: self.suppressed_in_session.clone(),
            cooldowns: Mutex::new(cooldowns),
        }
    }
}

impl Default for DeterministicPatternEngine {
    fn default() -> Self {
        Self {
            r01: R01Config::default(),
            r02: R02Config::default(),
            max_suggestions: MAX_SESSION_SUGGESTIONS,
            suppressed_in_session: BTreeSet::new(),
            cooldowns: Mutex::new(BTreeMap::new()),
        }
    }
}

impl DeterministicPatternEngine {
    /// Cria um motor com parâmetros padrão da `SPEC.md` §6.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Cria um motor com limite máximo customizado de sugestões por sessão.
    #[must_use]
    pub fn with_max_suggestions(mut self, max_suggestions: usize) -> Self {
        self.max_suggestions = max_suggestions;
        self
    }

    fn lock_cooldowns(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, CooldownState>> {
        self.cooldowns
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Suprime uma chave de padrão (`rule_key@version::target`) na sessão informada.
    pub fn suppress_for_session(&mut self, session_id: Uuid, cooldown_key: impl Into<String>) {
        self.suppressed_in_session
            .insert((session_id, cooldown_key.into()));
    }

    /// Aplica penalidade incremental de cooldown para reduzir recorrência futura após descarte.
    pub fn record_cooldown(&mut self, cooldown_key: impl Into<String>, penalty: u32) {
        if penalty == 0 {
            return;
        }
        let mut cooldowns = self.lock_cooldowns();
        let entry = cooldowns.entry(cooldown_key.into()).or_default();
        entry.dismiss_count = entry.dismiss_count.saturating_add(penalty);
        entry.remaining_skip_sessions = cooldown_skip_sessions(entry.dismiss_count);
    }

    /// Sincroniza de forma idempotente o total acumulado de descartes de uma chave.
    ///
    /// Só atualiza `remaining_skip_sessions` quando `total_dismisses` aumenta, garantindo
    /// que reaplicar `apply_to_engine` não reinicie um cooldown já em andamento.
    pub fn sync_cooldown_count(&mut self, cooldown_key: impl Into<String>, total_dismisses: u32) {
        if total_dismisses == 0 {
            return;
        }
        let mut cooldowns = self.lock_cooldowns();
        let entry = cooldowns.entry(cooldown_key.into()).or_default();
        if total_dismisses > entry.dismiss_count {
            entry.dismiss_count = total_dismisses;
            entry.remaining_skip_sessions = cooldown_skip_sessions(entry.dismiss_count);
        }
    }

    /// Retorna quantas sessões futuras distintas ainda serão puladas para `cooldown_key`.
    #[must_use]
    pub fn cooldown_remaining(&self, cooldown_key: &str) -> u32 {
        self.lock_cooldowns()
            .get(cooldown_key)
            .map_or(0, |s| s.remaining_skip_sessions)
    }

    /// Avalia `R01@1` e `R02@1`, deduplica por `(session_id, rule_key, rule_version, target)`,
    /// aplica supressão/cooldown entre sessões e retorna até `max_suggestions`.
    pub fn evaluate_with_keys(
        &self,
        session_id: Uuid,
        rule_version: u32,
        intervals: &[ActivityInterval],
    ) -> Result<Vec<(DeduplicationKey, Opportunity)>, DomainError> {
        if rule_version != 1 {
            return Err(DomainError::unsupported(
                "apenas a versão 1 das regras R01/R02 é suportada",
            ));
        }

        let created_at = current_utc_iso();
        let mut deduped: BTreeMap<SessionDedupKey, DedupCandidate> = BTreeMap::new();

        // Regra R01@1
        for m in evaluate_r01(session_id, intervals, self.r01) {
            let target = m.pair.dedup_token();
            let dedup_key =
                DeduplicationKey::new(R01_KEY, R01_VERSION, target, m.window_start_ms, m.window_ms);
            let session_key = (
                session_id,
                dedup_key.rule_key.clone(),
                dedup_key.rule_version,
                dedup_key.target.clone(),
            );

            let opp_id = deterministic_uuid(
                OPP_ID_NAMESPACE,
                &format!(
                    "{session_id}:{}:{}:{}",
                    dedup_key.rule_key, dedup_key.rule_version, dedup_key.target
                ),
            );
            let evid_id =
                deterministic_uuid(EVID_ID_NAMESPACE, &opp_id.as_hyphenated().to_string());

            let opp = Opportunity {
                schema_version: SCHEMA_VERSION,
                id: opp_id,
                session_id,
                rule_key: R01_KEY.to_owned(),
                rule_version: R01_VERSION,
                kind: "r01_pair_alternation".to_owned(),
                hypothesis: "Talvez exista um fluxo de ida e volta entre dois aplicativos permitidos."
                    .to_owned(),
                confidence: OpportunityConfidence::Low,
                status: OpportunityStatus::NeedsConfirmation,
                evidence: OpportunityEvidence {
                    id: evid_id,
                    observation_kind: "authorized_app_transitions".to_owned(),
                    interval_ids: m.interval_ids,
                    count: m.count,
                    window_ms: m.window_ms,
                    coverage_bps: m.coverage_bps,
                    bounded_range: format!("{}..{}ms", m.window_start_ms, m.window_end_ms),
                },
                limitation: "O que não sabemos: observamos apenas metadados de tempo entre aplicativos permitidos; não lemos conteúdo, títulos de janela, URLs nem intenção. Trocas de aplicativo podem ser parte necessária do trabalho.".to_owned(),
                next_action: "Confirmar se ambos os aplicativos são necessários para essa etapa e se a alternância faz sentido no seu fluxo.".to_owned(),
                created_at: created_at.clone(),
            };

            let replace = match deduped.get(&session_key) {
                None => true,
                Some((_, existing_start, existing)) => should_replace_candidate(
                    opp.evidence.count,
                    opp.evidence.coverage_bps,
                    m.window_start_ms,
                    existing.evidence.count,
                    existing.evidence.coverage_bps,
                    *existing_start,
                ),
            };
            if replace {
                deduped.insert(session_key, (dedup_key, m.window_start_ms, opp));
            }
        }

        // Regra R02@1
        for m in evaluate_r02(session_id, intervals, self.r02) {
            let target = m.app_id.as_hyphenated();
            let dedup_key =
                DeduplicationKey::new(R02_KEY, R02_VERSION, target, m.window_start_ms, m.window_ms);
            let session_key = (
                session_id,
                dedup_key.rule_key.clone(),
                dedup_key.rule_version,
                dedup_key.target.clone(),
            );

            let opp_id = deterministic_uuid(
                OPP_ID_NAMESPACE,
                &format!(
                    "{session_id}:{}:{}:{}",
                    dedup_key.rule_key, dedup_key.rule_version, dedup_key.target
                ),
            );
            let evid_id =
                deterministic_uuid(EVID_ID_NAMESPACE, &opp_id.as_hyphenated().to_string());

            let opp = Opportunity {
                schema_version: SCHEMA_VERSION,
                id: opp_id,
                session_id,
                rule_key: R02_KEY.to_owned(),
                rule_version: R02_VERSION,
                kind: "r02_short_returns".to_owned(),
                hypothesis: "Foram observados retornos curtos ao mesmo aplicativo permitido; talvez valha revisar a navegação.".to_owned(),
                confidence: OpportunityConfidence::Low,
                status: OpportunityStatus::NeedsConfirmation,
                evidence: OpportunityEvidence {
                    id: evid_id,
                    observation_kind: "authorized_short_returns".to_owned(),
                    interval_ids: m.interval_ids,
                    count: m.count,
                    window_ms: m.window_ms,
                    coverage_bps: m.coverage_bps,
                    bounded_range: format!("{}..{}ms", m.window_start_ms, m.window_end_ms),
                },
                limitation: "O que não sabemos: observamos apenas metadados temporais; não lemos conteúdo nem sabemos se esses retornos curtos envolvem o mesmo passo interno ou atividades distintas. Trocas rápidas podem ser necessárias.".to_owned(),
                next_action: "Confirmar se esses retornos curtos fazem parte do seu fluxo normal ou se um ajuste de organização ajudaria.".to_owned(),
                created_at: created_at.clone(),
            };

            let replace = match deduped.get(&session_key) {
                None => true,
                Some((_, existing_start, existing)) => should_replace_candidate(
                    opp.evidence.count,
                    opp.evidence.coverage_bps,
                    m.window_start_ms,
                    existing.evidence.count,
                    existing.evidence.coverage_bps,
                    *existing_start,
                ),
            };
            if replace {
                deduped.insert(session_key, (dedup_key, m.window_start_ms, opp));
            }
        }

        // Aplica supressão na mesma sessão e cooldown entre sessões distintas
        // (1 vez por `(session_id, rule_key, rule_version, target)` deduplicado).
        let mut ranked: Vec<(DeduplicationKey, u32, Opportunity)> = Vec::new();
        {
            let mut cooldowns = self.lock_cooldowns();
            for (_, (dedup_key, _, opp)) in deduped {
                let cooldown_key = dedup_key.cooldown_key();

                if self
                    .suppressed_in_session
                    .contains(&(session_id, cooldown_key.clone()))
                {
                    continue;
                }

                let penalty = if let Some(state) = cooldowns.get_mut(&cooldown_key) {
                    if state.skipped_sessions.contains(&session_id) {
                        continue;
                    }
                    if state.remaining_skip_sessions > 0 {
                        state.remaining_skip_sessions -= 1;
                        state.skipped_sessions.insert(session_id);
                        continue;
                    }
                    state.dismiss_count
                } else {
                    0
                };

                ranked.push((dedup_key, penalty, opp));
            }
        }

        // Priorização determinística: menor penalidade de cooldown, maior contagem,
        // maior cobertura, depois regra e id para desempate estável.
        ranked.sort_by(|a, b| {
            a.1.cmp(&b.1)
                .then_with(|| b.2.evidence.count.cmp(&a.2.evidence.count))
                .then_with(|| b.2.evidence.coverage_bps.cmp(&a.2.evidence.coverage_bps))
                .then_with(|| a.2.rule_key.cmp(&b.2.rule_key))
                .then_with(|| a.2.id.cmp(&b.2.id))
        });

        ranked.truncate(self.max_suggestions);
        Ok(ranked.into_iter().map(|(key, _, opp)| (key, opp)).collect())
    }
}

const fn should_replace_candidate(
    cand_count: u64,
    cand_cov: u16,
    cand_start: u64,
    exist_count: u64,
    exist_cov: u16,
    exist_start: u64,
) -> bool {
    cand_count > exist_count
        || (cand_count == exist_count && cand_cov > exist_cov)
        || (cand_count == exist_count && cand_cov == exist_cov && cand_start < exist_start)
}

impl PatternEngine for DeterministicPatternEngine {
    fn evaluate(
        &self,
        session_id: Uuid,
        rule_version: u32,
        intervals: &[ActivityInterval],
    ) -> Result<Vec<Opportunity>, DomainError> {
        Ok(self
            .evaluate_with_keys(session_id, rule_version, intervals)?
            .into_iter()
            .map(|(_, opp)| opp)
            .collect())
    }
}

fn deterministic_uuid(namespace: &[u8], seed: &str) -> Uuid {
    let mut input = Vec::with_capacity(namespace.len() + seed.len());
    input.extend_from_slice(namespace);
    input.extend_from_slice(seed.as_bytes());
    let digest = second_sight_core::sha256(&input);
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}
