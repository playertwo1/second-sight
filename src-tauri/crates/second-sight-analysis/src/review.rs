//! Revisão humana e feedback (`SuggestionService::review`, `AC12`).
//!
//! Invariantes obrigatórios (`AC12`):
//! - `Dismiss` / `NotApplicable` marca a oportunidade como `dismissed`, registra
//!   supressão na mesma sessão (não repete na sessão) e aplica fator de cooldown
//!   para reduzir recorrência futura.
//! - `Useful` promove para `actionable` / `confirmed`.
//! - `EditHypothesis` atualiza o texto da hipótese revisada pelo usuário.
//! - **Nunca** altera ou apaga `activity_intervals` ou `opportunity_evidence`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use second_sight_core::{
    DomainError, FeedbackVerdict, Opportunity, OpportunityConfidence, OpportunityStatus,
    SuggestionService,
};
use second_sight_storage::current_utc_iso;
use uuid::Uuid;

use crate::engine::{is_valid_status_transition, DeduplicationKey};

/// Limite máximo de caracteres para nota voluntária ou hipótese editada.
pub const MAX_NOTE_LEN: usize = 512;

/// Registro imutável de feedback associado a uma oportunidade.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedbackEntry {
    pub opportunity_id: Uuid,
    pub verdict: FeedbackVerdict,
    pub note: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Default)]
struct ReviewState {
    opportunities: BTreeMap<Uuid, Opportunity>,
    keys_by_id: BTreeMap<Uuid, DeduplicationKey>,
    feedback: BTreeMap<Uuid, FeedbackEntry>,
    suppressed_in_session: BTreeSet<(Uuid, String)>,
    cooldown_penalties: BTreeMap<String, u32>,
}

/// Implementação local em memória (thread-safe) de [`SuggestionService`].
#[derive(Debug, Default)]
pub struct ReviewManager {
    state: Mutex<ReviewState>,
}

impl ReviewManager {
    /// Cria um novo gerenciador de revisão e feedback.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registra uma oportunidade produzida pelo motor para revisão posterior.
    pub fn register(
        &self,
        dedup_key: DeduplicationKey,
        opportunity: Opportunity,
    ) -> Result<(), DomainError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| DomainError::storage_full("mutex de revisão corrompido"))?;
        let id = opportunity.id;
        guard.keys_by_id.insert(id, dedup_key);
        guard.opportunities.insert(id, opportunity);
        Ok(())
    }

    /// Reidrata uma oportunidade e seu feedback persistidos no SQLite (`AC12`).
    ///
    /// Se `dedup_key` for fornecido e o veredito/status indicar descarte,
    /// restaura também a supressão na sessão e a penalidade de cooldown.
    pub fn restore_entry(
        &self,
        dedup_key: Option<DeduplicationKey>,
        opportunity: Opportunity,
        feedback: FeedbackEntry,
    ) -> Result<(), DomainError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| DomainError::storage_full("mutex de revisão corrompido"))?;
        let id = opportunity.id;
        let session_id = opportunity.session_id;
        let is_dismissed = matches!(
            feedback.verdict,
            FeedbackVerdict::Dismiss | FeedbackVerdict::NotApplicable
        ) || opportunity.status == OpportunityStatus::Dismissed;

        guard.opportunities.insert(id, opportunity);
        guard.feedback.insert(id, feedback);

        if let Some(key) = dedup_key {
            let cooldown_key = key.cooldown_key();
            guard.keys_by_id.insert(id, key);
            if is_dismissed {
                let newly_suppressed = guard
                    .suppressed_in_session
                    .insert((session_id, cooldown_key.clone()));
                if newly_suppressed {
                    let penalty = guard.cooldown_penalties.entry(cooldown_key).or_insert(0);
                    *penalty = penalty.saturating_add(1);
                }
            }
        }
        Ok(())
    }

    /// Atualiza apenas a `DeduplicationKey` conhecida de uma oportunidade já registrada,
    /// aplicando supressão caso o registro restaurado esteja descartado.
    pub fn bind_dedup_key(
        &self,
        opportunity_id: Uuid,
        dedup_key: DeduplicationKey,
    ) -> Result<(), DomainError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| DomainError::storage_full("mutex de revisão corrompido"))?;
        let Some(opp) = guard.opportunities.get(&opportunity_id) else {
            return Ok(());
        };
        let session_id = opp.session_id;
        let is_dismissed = opp.status == OpportunityStatus::Dismissed
            || guard.feedback.get(&opportunity_id).is_some_and(|f| {
                matches!(
                    f.verdict,
                    FeedbackVerdict::Dismiss | FeedbackVerdict::NotApplicable
                )
            });
        let cooldown_key = dedup_key.cooldown_key();
        guard.keys_by_id.insert(opportunity_id, dedup_key);
        if is_dismissed {
            let newly_suppressed = guard
                .suppressed_in_session
                .insert((session_id, cooldown_key.clone()));
            if newly_suppressed {
                let penalty = guard.cooldown_penalties.entry(cooldown_key).or_insert(0);
                *penalty = penalty.saturating_add(1);
            }
        }
        Ok(())
    }

    /// Retorna uma cópia da oportunidade registrada, se existir.
    pub fn get(&self, opportunity_id: Uuid) -> Result<Option<Opportunity>, DomainError> {
        let guard = self
            .state
            .lock()
            .map_err(|_| DomainError::storage_full("mutex de revisão corrompido"))?;
        Ok(guard.opportunities.get(&opportunity_id).cloned())
    }

    /// Retorna o registro de feedback de uma oportunidade, se já revisada.
    pub fn get_feedback(&self, opportunity_id: Uuid) -> Result<Option<FeedbackEntry>, DomainError> {
        let guard = self
            .state
            .lock()
            .map_err(|_| DomainError::storage_full("mutex de revisão corrompido"))?;
        Ok(guard.feedback.get(&opportunity_id).cloned())
    }

    /// Indica se uma chave de cooldown está suprimida na sessão informada.
    pub fn is_suppressed_in_session(
        &self,
        session_id: Uuid,
        cooldown_key: &str,
    ) -> Result<bool, DomainError> {
        let guard = self
            .state
            .lock()
            .map_err(|_| DomainError::storage_full("mutex de revisão corrompido"))?;
        Ok(guard
            .suppressed_in_session
            .contains(&(session_id, cooldown_key.to_owned())))
    }

    /// Retorna o fator acumulado de cooldown de uma chave de padrão.
    pub fn cooldown_penalty(&self, cooldown_key: &str) -> Result<u32, DomainError> {
        let guard = self
            .state
            .lock()
            .map_err(|_| DomainError::storage_full("mutex de revisão corrompido"))?;
        Ok(guard
            .cooldown_penalties
            .get(cooldown_key)
            .copied()
            .unwrap_or(0))
    }

    /// Sincroniza supressões e penalidades acumuladas para um motor de avaliação.
    pub fn apply_to_engine(
        &self,
        engine: &mut crate::engine::DeterministicPatternEngine,
    ) -> Result<(), DomainError> {
        let guard = self
            .state
            .lock()
            .map_err(|_| DomainError::storage_full("mutex de revisão corrompido"))?;
        for (session_id, key) in &guard.suppressed_in_session {
            engine.suppress_for_session(*session_id, key.clone());
        }
        for (key, dismiss_count) in &guard.cooldown_penalties {
            engine.sync_cooldown_count(key.clone(), *dismiss_count);
        }
        Ok(())
    }

    /// Avança explicitamente o ciclo de vida de uma oportunidade validando transições.
    pub fn transition_status(
        &self,
        opportunity_id: Uuid,
        next_status: OpportunityStatus,
    ) -> Result<Opportunity, DomainError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| DomainError::storage_full("mutex de revisão corrompido"))?;
        let opp = guard
            .opportunities
            .get_mut(&opportunity_id)
            .ok_or_else(|| DomainError::invalid_input("oportunidade não encontrada"))?;
        if !is_valid_status_transition(opp.status, next_status) {
            return Err(DomainError::invalid_input(
                "transição de estado da oportunidade inválida",
            ));
        }
        opp.status = next_status;
        Ok(opp.clone())
    }
}

impl SuggestionService for ReviewManager {
    fn review(
        &self,
        opportunity_id: Uuid,
        verdict: FeedbackVerdict,
        safe_note: Option<String>,
    ) -> Result<Opportunity, DomainError> {
        let sanitized_note = sanitize_safe_note(safe_note)?;

        let mut guard = self
            .state
            .lock()
            .map_err(|_| DomainError::storage_full("mutex de revisão corrompido"))?;

        let (session_id, updated_opp) = {
            let opp = guard
                .opportunities
                .get_mut(&opportunity_id)
                .ok_or_else(|| DomainError::invalid_input("oportunidade não encontrada"))?;

            match verdict {
                FeedbackVerdict::Dismiss | FeedbackVerdict::NotApplicable => {
                    if opp.status != OpportunityStatus::Dismissed
                        && !is_valid_status_transition(opp.status, OpportunityStatus::Dismissed)
                    {
                        return Err(DomainError::invalid_input(
                            "não é possível descartar oportunidade neste estado",
                        ));
                    }
                    opp.status = OpportunityStatus::Dismissed;
                }
                FeedbackVerdict::Useful => {
                    if opp.status != OpportunityStatus::Actionable
                        && !is_valid_status_transition(opp.status, OpportunityStatus::Actionable)
                    {
                        return Err(DomainError::invalid_input(
                            "não é possível promover oportunidade neste estado",
                        ));
                    }
                    opp.status = OpportunityStatus::Actionable;
                    opp.confidence = OpportunityConfidence::Confirmed;
                }
                FeedbackVerdict::EditHypothesis => {
                    let text = sanitized_note.clone().ok_or_else(|| {
                        DomainError::invalid_input(
                            "edit_hypothesis exige texto revisado em safe_note",
                        )
                    })?;
                    opp.hypothesis = text;
                }
            }

            // `opp.evidence` permanece estritamente intocado (AC12).
            (opp.session_id, opp.clone())
        };

        if matches!(
            verdict,
            FeedbackVerdict::Dismiss | FeedbackVerdict::NotApplicable
        ) {
            if let Some(key) = guard.keys_by_id.get(&opportunity_id).cloned() {
                let cooldown_key = key.cooldown_key();
                let newly_suppressed = guard
                    .suppressed_in_session
                    .insert((session_id, cooldown_key.clone()));
                if newly_suppressed {
                    let penalty = guard.cooldown_penalties.entry(cooldown_key).or_insert(0);
                    *penalty = penalty.saturating_add(1);
                }
            }
        }

        guard.feedback.insert(
            opportunity_id,
            FeedbackEntry {
                opportunity_id,
                verdict,
                note: sanitized_note,
                updated_at: current_utc_iso(),
            },
        );

        Ok(updated_opp)
    }
}

fn sanitize_safe_note(raw: Option<String>) -> Result<Option<String>, DomainError> {
    let Some(text) = raw else {
        return Ok(None);
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > MAX_NOTE_LEN || trimmed.chars().any(char::is_control) {
        return Err(DomainError::invalid_input(
            "nota de feedback inválida ou excede o limite permitido",
        ));
    }
    reject_sensitive_note_content(trimmed)?;
    Ok(Some(trimmed.to_owned()))
}

/// Bloqueia URLs, caminhos locais/UNC, canários de privacidade, credenciais e nomes
/// de aplicativos bloqueados em notas voluntárias antes da persistência (`AC07`, `B2`).
fn reject_sensitive_note_content(text: &str) -> Result<(), DomainError> {
    let lower = text.to_ascii_lowercase();

    // 1. URLs ou esquemas de rede/arquivo.
    for marker in [
        "http://", "https://", "ftp://", "file://", "ws://", "wss://", "www.",
    ] {
        if lower.contains(marker) {
            return Err(DomainError::denied_scope(
                "nota de feedback não pode conter URLs ou endereços de rede",
            ));
        }
    }

    // 2. Caminhos locais Windows (C:\, C:/), caminhos UNC (\\server, //server) ou POSIX sensíveis.
    let bytes = text.as_bytes();
    for idx in 0..bytes.len() {
        if idx + 2 < bytes.len()
            && bytes[idx].is_ascii_alphabetic()
            && bytes[idx + 1] == b':'
            && (bytes[idx + 2] == b'\\' || bytes[idx + 2] == b'/')
        {
            return Err(DomainError::denied_scope(
                "nota de feedback não pode conter caminhos de arquivo",
            ));
        }
    }
    if text.contains("\\\\")
        || text.contains("//")
        || lower.contains("/users/")
        || lower.contains("/home/")
        || lower.contains("\\users\\")
        || lower.contains("\\appdata\\")
        || lower.contains("%userprofile%")
        || lower.contains("%appdata%")
        || lower.contains("%localappdata%")
    {
        return Err(DomainError::denied_scope(
            "nota de feedback não pode conter caminhos de arquivo",
        ));
    }

    // 3. Canários de teste, marcadores de segredo/credencial e apps bloqueados conhecidos.
    for forbidden in [
        "canary_",
        "begin private key",
        "begin rsa private key",
        "ghp_",
        "github_pat_",
        "bearer ",
        "password=",
        "senha=",
        "secret=",
        "api_key=",
        "token=",
        "1password",
        "bitwarden",
        "keepass",
        "chrome.exe",
        "msedge.exe",
        "firefox.exe",
        "outlook.exe",
        "slack.exe",
        "teams.exe",
        "bank_app.exe",
    ] {
        if lower.contains(forbidden) {
            return Err(DomainError::denied_scope(
                "nota de feedback contém conteúdo proibido ou sensível",
            ));
        }
    }

    Ok(())
}
