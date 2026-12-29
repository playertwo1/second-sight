//! Comandos IPC finos de Oportunidades, Revisão, Ensaios, Atalhos, Planos MD
//! e Relatórios/Exportação (`S08` / `PR-07`).
//!
//! Garantias invioláveis:
//! - Separa fato observado de hipótese; inclui *"O que não sabemos"* (`AC11`).
//! - Máximo de 3 oportunidades por sessão (`MAX_SESSION_SUGGESTIONS`).
//! - Feedback nunca altera evidências brutas (`AC12`).
//! - Treino de atalhos 100% manual, zero captura/injeção de teclas (`AC13`).
//! - Mediana exige `n >= 3` pares comparáveis; sem extrapolar ganho potencial
//!   sem frequência semanal declarada (`AC14`).
//! - Planos `.md` somente revisáveis: zero comando/endpoint de execução (`AC15`).
//! - Exportação local sempre em 2 passos (`preview` com `SHA-256` -> `confirm`, `AC16`).
//! - Zero score de produtividade em relatórios semanais.

use std::collections::VecDeque;

use second_sight_analysis::{
    CatalogEntry, DeterministicPatternEngine, InMemoryShortcutCatalog, InMemoryTrialService,
    ReviewManager, MAX_SESSION_SUGGESTIONS,
};
use second_sight_core::{
    AutomationPlan, DomainError, ExportFormat, ExportSelection, ExportService as CoreExportService,
    FeedbackVerdict, OpaqueAppId, Opportunity, OpportunityConfidence, OpportunityStatus,
    PlanService as CorePlanService, SuggestionService, TrialRecord,
    TrialService as CoreTrialService, TrialSummary,
};
use second_sight_export::{
    current_utc_iso, ExportDataStore, ExportablePlan, ExportableSession, LocalExportService,
};
use second_sight_storage::Storage;
use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

use crate::app_state::AppState;

const FIXTURE_SESSION_ID: &str = "00000000-0000-4000-8000-0000000000d0";
const MAX_PENDING_EXPORTS: usize = 16;

/// DTO de preview de exportação contendo o destino local explícito (`AC16`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportPreviewDto {
    pub preview_id: String,
    pub format: ExportFormat,
    pub payload_minimal: String,
    pub payload_hash_sha256: String,
    pub record_count: u64,
    pub destination: String,
}

/// DTO de recibo de exportação contendo o destino local efetivo (`AC16`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportReceiptDto {
    pub export_id: String,
    pub format: ExportFormat,
    pub payload_hash_sha256: String,
    pub exported_at: String,
    pub status: String,
    pub destination: String,
}

/// Entrada na fila FIFO de previews de exportação pendentes (`Obs 3`).
pub(crate) struct PendingExportEntry {
    pub(crate) preview_id: Uuid,
    pub(crate) destination: String,
    pub(crate) service: LocalExportService,
}

/// Fila FIFO de previews pendentes que descarta sempre o item mais antigo.
#[derive(Default)]
pub(crate) struct PendingExportQueue {
    entries: VecDeque<PendingExportEntry>,
}

impl PendingExportQueue {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self {
            entries: VecDeque::new(),
        }
    }

    pub(crate) fn insert(
        &mut self,
        preview_id: Uuid,
        destination: String,
        service: LocalExportService,
    ) {
        self.entries.push_back(PendingExportEntry {
            preview_id,
            destination,
            service,
        });
        while self.entries.len() > MAX_PENDING_EXPORTS {
            let _ = self.entries.pop_front();
        }
    }

    #[must_use]
    pub(crate) fn get(&self, preview_id: &Uuid) -> Option<&PendingExportEntry> {
        self.entries.iter().find(|e| e.preview_id == *preview_id)
    }

    pub(crate) fn remove(&mut self, preview_id: &Uuid) -> Option<PendingExportEntry> {
        let pos = self
            .entries
            .iter()
            .position(|e| e.preview_id == *preview_id)?;
        self.entries.remove(pos)
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

/// DTO redigido de uma oportunidade para as Telas `05` e `06` (`AC11`, `AC12`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpportunityDto {
    pub id: String,
    pub session_id: String,
    pub rule_key: String,
    pub rule_version: u32,
    pub kind: String,
    pub hypothesis: String,
    pub confidence: OpportunityConfidence,
    pub status: OpportunityStatus,
    pub observation_kind: String,
    pub evidence_id: String,
    pub interval_count: u64,
    pub count: u64,
    pub window_ms: u64,
    pub coverage_bps: u16,
    pub coverage_pct: u32,
    pub bounded_range: String,
    pub limitation: String,
    pub next_action: String,
    pub created_at: String,
    pub review_note: Option<String>,
    pub review_verdict: Option<FeedbackVerdict>,
}

/// DTO combinando o ensaio salvo e o resumo estatístico recalculado (`AC14`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrialRecordResponseDto {
    pub record: TrialRecord,
    pub summary: TrialSummary,
}

/// Ponto diário/semanal do gráfico duplo (colunas de tempo + cobertura `%`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeeklyCoveragePointDto {
    pub label: String,
    pub active_ms: u64,
    pub idle_ms: u64,
    pub unobserved_ms: u64,
    pub coverage_pct: u32,
}

/// KPIs semanais sem score de produtividade (`Tela 09`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeeklyReportKpisDto {
    pub sessions_count: u64,
    pub total_active_ms: u64,
    pub total_idle_ms: u64,
    pub total_unobserved_ms: u64,
    pub average_coverage_pct: u32,
    pub transitions_count: u64,
    pub validated_opportunities: u64,
    pub measured_trials_count: u64,
    pub total_measured_gain_ms: i64,
    pub daily_series: Vec<WeeklyCoveragePointDto>,
    pub data_source: String,
}

fn parse_uuid(raw: &str, field: &str) -> Result<Uuid, DomainError> {
    Uuid::parse_str(raw.trim()).map_err(|_| DomainError::invalid_input(format!("{field} inválido")))
}

fn parse_optional_uuid(raw: Option<String>, field: &str) -> Result<Option<Uuid>, DomainError> {
    match raw {
        None => Ok(None),
        Some(val) if val.trim().is_empty() => Ok(None),
        Some(val) => parse_uuid(&val, field).map(Some),
    }
}

fn opportunity_to_dto(opp: Opportunity, review_manager: &ReviewManager) -> OpportunityDto {
    let feedback = review_manager.get_feedback(opp.id).ok().flatten();
    let coverage_pct = (u32::from(opp.evidence.coverage_bps) / 100).min(100);
    OpportunityDto {
        id: opp.id.as_hyphenated().to_string(),
        session_id: opp.session_id.as_hyphenated().to_string(),
        rule_key: opp.rule_key,
        rule_version: opp.rule_version,
        kind: opp.kind,
        hypothesis: opp.hypothesis,
        confidence: opp.confidence,
        status: opp.status,
        observation_kind: opp.evidence.observation_kind,
        evidence_id: opp.evidence.id.as_hyphenated().to_string(),
        interval_count: opp.evidence.interval_ids.len() as u64,
        count: opp.evidence.count,
        window_ms: opp.evidence.window_ms,
        coverage_bps: opp.evidence.coverage_bps,
        coverage_pct,
        bounded_range: opp.evidence.bounded_range,
        limitation: opp.limitation,
        next_action: opp.next_action,
        created_at: opp.created_at,
        review_note: feedback.as_ref().and_then(|f| f.note.clone()),
        review_verdict: feedback.as_ref().map(|f| f.verdict),
    }
}

pub(crate) fn compute_opportunities_list(
    storage: &Storage,
    pattern_engine: &mut DeterministicPatternEngine,
    review_manager: &ReviewManager,
    requested_session_id: Option<Uuid>,
) -> Result<Vec<OpportunityDto>, DomainError> {
    let target_session = match requested_session_id {
        Some(id) => storage.get_session(id)?,
        None => storage.list_sessions()?.into_iter().next(),
    };

    let Some(session) = target_session else {
        return Ok(Vec::new());
    };

    // Lê e analisa exclusivamente os intervalos reais gravados no Storage (B7).
    let intervals = storage.list_intervals(session.id)?;

    review_manager.apply_to_engine(pattern_engine)?;
    let mut results = pattern_engine.evaluate_with_keys(session.id, 1, &intervals)?;
    results.truncate(MAX_SESSION_SUGGESTIONS);

    let mut dtos = Vec::with_capacity(results.len());
    for (dedup_key, opp) in results {
        let existing = review_manager.get(opp.id)?;
        let final_opp = match existing {
            Some(saved) => {
                review_manager.bind_dedup_key(opp.id, dedup_key)?;
                if saved.status == OpportunityStatus::Dismissed {
                    review_manager.apply_to_engine(pattern_engine)?;
                    continue;
                }
                saved
            }
            None => {
                review_manager.register(dedup_key, opp.clone())?;
                opp
            }
        };
        dtos.push(opportunity_to_dto(final_opp, review_manager));
    }

    Ok(dtos)
}

pub(crate) fn apply_opportunity_review(
    pattern_engine: &mut DeterministicPatternEngine,
    review_manager: &ReviewManager,
    opportunity_id: Uuid,
    verdict: FeedbackVerdict,
    safe_note: Option<String>,
) -> Result<OpportunityDto, DomainError> {
    let updated = review_manager.review(opportunity_id, verdict, safe_note)?;
    review_manager.apply_to_engine(pattern_engine)?;
    Ok(opportunity_to_dto(updated, review_manager))
}

pub(crate) fn search_shortcuts(
    catalog: &InMemoryShortcutCatalog,
    query: Option<String>,
    app_filter: Option<String>,
) -> Result<Vec<CatalogEntry>, DomainError> {
    let all = catalog.all_entries()?;
    let q = query.unwrap_or_default().trim().to_ascii_lowercase();
    let app_q = app_filter.unwrap_or_default().trim().to_ascii_lowercase();

    Ok(all
        .into_iter()
        .filter(|entry| {
            let app_matches = if app_q.is_empty() || app_q == "all" {
                true
            } else {
                let target_id = OpaqueAppId::from_normalized_key(&app_q);
                entry.item.app_id == target_id
                    || entry.platform.to_ascii_lowercase().contains(&app_q)
            };
            if !app_matches {
                return false;
            }
            if q.is_empty() {
                return true;
            }
            entry.item.action.to_ascii_lowercase().contains(&q)
                || entry.item.chord.to_ascii_lowercase().contains(&q)
                || entry.item.layout.to_ascii_lowercase().contains(&q)
                || entry.platform.to_ascii_lowercase().contains(&q)
        })
        .collect())
}

pub(crate) fn compute_weekly_report_kpis(
    storage: &Storage,
    trial_service: &InMemoryTrialService,
    review_manager: &ReviewManager,
    known_opportunity_ids: &[String],
) -> Result<WeeklyReportKpisDto, DomainError> {
    let sessions = storage.list_sessions()?;
    if sessions.is_empty() {
        return Ok(WeeklyReportKpisDto {
            sessions_count: 0,
            total_active_ms: 0,
            total_idle_ms: 0,
            total_unobserved_ms: 0,
            average_coverage_pct: 0,
            transitions_count: 0,
            validated_opportunities: 0,
            measured_trials_count: 0,
            total_measured_gain_ms: 0,
            daily_series: Vec::new(),
            data_source: "empty".to_owned(),
        });
    }

    let mut total_active = 0u64;
    let mut total_idle = 0u64;
    let mut total_unobserved = 0u64;
    let mut total_transitions = 0u64;
    let mut daily_series = Vec::new();
    let mut has_fixture = false;
    let fixture_uuid = Uuid::parse_str(FIXTURE_SESSION_ID).expect("UUID fixture válido");

    for (idx, session) in sessions.iter().enumerate() {
        if session.id == fixture_uuid {
            has_fixture = true;
        }
        let mut aggregates = storage.get_session_aggregates(session.id)?;
        if aggregates.is_empty() && !storage.list_intervals(session.id)?.is_empty() {
            aggregates = storage.rebuild_session_aggregates(session.id)?;
        }
        let mut s_active = 0u64;
        let mut s_idle = 0u64;
        let mut s_unobs = 0u64;
        let mut s_trans = 0u64;
        for agg in aggregates {
            s_active = s_active.saturating_add(agg.active_ms);
            s_idle = s_idle.saturating_add(agg.idle_ms);
            s_unobs = s_unobs.saturating_add(agg.unobserved_ms);
            s_trans = s_trans.saturating_add(agg.transitions);
        }
        total_active = total_active.saturating_add(s_active);
        total_idle = total_idle.saturating_add(s_idle);
        total_unobserved = total_unobserved.saturating_add(s_unobs);
        total_transitions = total_transitions.saturating_add(s_trans);

        let s_total = s_active.saturating_add(s_idle).saturating_add(s_unobs);
        let s_cov = s_active
            .saturating_add(s_idle)
            .saturating_mul(100)
            .checked_div(s_total)
            .unwrap_or(0)
            .min(100) as u32;

        daily_series.push(WeeklyCoveragePointDto {
            label: format!("S{}", idx + 1),
            active_ms: s_active,
            idle_ms: s_idle,
            unobserved_ms: s_unobs,
            coverage_pct: s_cov,
        });
    }

    let grand_total = total_active
        .saturating_add(total_idle)
        .saturating_add(total_unobserved);
    let average_coverage_pct = total_active
        .saturating_add(total_idle)
        .saturating_mul(100)
        .checked_div(grand_total)
        .unwrap_or(0)
        .min(100) as u32;

    let mut validated_opportunities = 0u64;
    let mut measured_trials_count = 0u64;
    let mut total_measured_gain_ms = 0i64;

    for raw_id in known_opportunity_ids {
        if let Ok(opp_id) = Uuid::parse_str(raw_id) {
            if let Ok(Some(opp)) = review_manager.get(opp_id) {
                if matches!(
                    opp.status,
                    OpportunityStatus::Actionable
                        | OpportunityStatus::Trial
                        | OpportunityStatus::Measured
                ) {
                    validated_opportunities = validated_opportunities.saturating_add(1);
                }
            }
            if let Ok(summary) = trial_service.summary(opp_id, None) {
                measured_trials_count = measured_trials_count.saturating_add(summary.sample_count);
                total_measured_gain_ms =
                    total_measured_gain_ms.saturating_add(summary.total_measured_gain_ms);
            }
        }
    }

    Ok(WeeklyReportKpisDto {
        sessions_count: sessions.len() as u64,
        total_active_ms: total_active,
        total_idle_ms: total_idle,
        total_unobserved_ms: total_unobserved,
        average_coverage_pct,
        transitions_count: total_transitions,
        validated_opportunities,
        measured_trials_count,
        total_measured_gain_ms,
        daily_series,
        data_source: if has_fixture {
            "fixture_demo".to_owned()
        } else {
            "session".to_owned()
        },
    })
}

fn build_export_store(
    storage: &Storage,
    plans: &[AutomationPlan],
) -> Result<ExportDataStore, DomainError> {
    let mut store = ExportDataStore::new();
    let sessions = storage.list_sessions()?;
    for session in sessions {
        let mut aggregates = storage.get_session_aggregates(session.id)?;
        if aggregates.is_empty() && !storage.list_intervals(session.id)?.is_empty() {
            aggregates = storage.rebuild_session_aggregates(session.id)?;
        }
        let mut active_ms = 0u64;
        let mut idle_ms = 0u64;
        let mut unobserved_ms = 0u64;
        let mut transitions = 0u64;
        let mut app_ids = Vec::new();
        for agg in aggregates {
            active_ms = active_ms.saturating_add(agg.active_ms);
            idle_ms = idle_ms.saturating_add(agg.idle_ms);
            unobserved_ms = unobserved_ms.saturating_add(agg.unobserved_ms);
            transitions = transitions.saturating_add(agg.transitions);
            if let Some(app_id) = agg.app_id {
                app_ids.push(app_id);
            }
        }
        store.add_session(ExportableSession {
            session_id: session.id,
            started_at: session.started_at,
            ended_at: session.ended_at.unwrap_or_else(current_utc_iso),
            active_ms,
            idle_ms,
            unobserved_ms,
            transitions,
            app_ids,
            optional_note: None,
        });
    }

    for plan in plans {
        store.add_plan(ExportablePlan {
            plan_id: plan.id,
            task_id: plan.task_id,
            title: plan.title.clone(),
            plan_markdown: plan.plan_markdown.clone(),
            risk: plan.risk.clone(),
            status: plan.status.clone(),
            created_at: plan.created_at.clone(),
        });
    }

    Ok(store)
}

pub(crate) fn create_export_preview(
    storage: &Storage,
    plans_store: &[AutomationPlan],
    pending_exports: &mut PendingExportQueue,
    format: ExportFormat,
    destination: Option<String>,
    include_plans: Option<bool>,
    session_ids: Option<Vec<String>>,
) -> Result<ExportPreviewDto, DomainError> {
    let dest = destination
        .map(|d| d.trim().to_owned())
        .filter(|d| !d.is_empty())
        .ok_or_else(|| {
            DomainError::invalid_input(
                "Informe um caminho de destino local explícito para a exportação",
            )
        })?;

    let store = build_export_store(storage, plans_store)?;
    let sessions = storage.list_sessions()?;

    let selection = if include_plans.unwrap_or(false) {
        if plans_store.is_empty() {
            return Err(DomainError::invalid_input(
                "Nenhum plano revisável disponível para exportar",
            ));
        }
        ExportSelection::Plans(plans_store.iter().map(|p| p.id).collect())
    } else if let Some(raw_ids) = session_ids {
        if raw_ids.is_empty() {
            return Err(DomainError::invalid_input(
                "seleção de sessões para exportação está vazia",
            ));
        }
        let mut parsed = Vec::with_capacity(raw_ids.len());
        for raw in raw_ids {
            let id = parse_uuid(&raw, "session_id")?;
            if !parsed.contains(&id) {
                parsed.push(id);
            }
        }
        ExportSelection::Sessions(parsed)
    } else if !sessions.is_empty() {
        ExportSelection::Sessions(sessions.iter().map(|s| s.id).collect())
    } else if !plans_store.is_empty() {
        ExportSelection::Plans(plans_store.iter().map(|p| p.id).collect())
    } else {
        return Err(DomainError::invalid_input(
            "não há sessões nem planos disponíveis para exportação",
        ));
    };

    let service = LocalExportService::new(store);
    let preview = service.preview(selection, format, &dest)?;
    let dto = ExportPreviewDto {
        preview_id: preview.preview_id.as_hyphenated().to_string(),
        format: preview.format,
        payload_minimal: preview.payload_minimal,
        payload_hash_sha256: preview.payload_hash_sha256,
        record_count: preview.record_count,
        destination: dest.clone(),
    };

    pending_exports.insert(preview.preview_id, dest, service);
    Ok(dto)
}

pub(crate) fn confirm_export_preview(
    pending_exports: &mut PendingExportQueue,
    preview_id: &str,
    request_id: &str,
) -> Result<ExportReceiptDto, DomainError> {
    let p_id = parse_uuid(preview_id, "preview_id")?;
    let r_id = parse_uuid(request_id, "request_id")?;
    let entry = pending_exports.get(&p_id).ok_or_else(|| {
        DomainError::consent_required("preview de exportação ausente ou já expirado")
    })?;
    let receipt = entry.service.confirm(p_id, r_id)?;
    let destination = entry.destination.clone();
    let _ = pending_exports.remove(&p_id);

    Ok(ExportReceiptDto {
        export_id: receipt.export_id.as_hyphenated().to_string(),
        format: receipt.format,
        payload_hash_sha256: receipt.payload_hash_sha256,
        exported_at: receipt.exported_at,
        status: receipt.status,
        destination,
    })
}

/// Lista até 3 oportunidades geradas pelo `DeterministicPatternEngine` (`AC11`).
#[tauri::command]
pub fn opportunities_list(
    state: State<'_, AppState>,
    session_id: Option<String>,
) -> Result<Vec<OpportunityDto>, DomainError> {
    let requested = parse_optional_uuid(session_id, "session_id")?;
    let mut engine = state
        .pattern_engine
        .lock()
        .map_err(|_| DomainError::policy_unavailable("motor de análise indisponível"))?;
    let review = state
        .review_manager
        .lock()
        .map_err(|_| DomainError::policy_unavailable("gerenciador de revisão indisponível"))?;
    let dtos = compute_opportunities_list(&state.storage, &mut engine, &review, requested)?;
    if let Ok(mut map) = state.opp_sessions.lock() {
        for dto in &dtos {
            if let (Ok(opp_id), Ok(sid)) =
                (Uuid::parse_str(&dto.id), Uuid::parse_str(&dto.session_id))
            {
                map.insert(opp_id, sid);
            }
        }
    }
    Ok(dtos)
}

pub(crate) fn apply_opportunity_review_on_state(
    state: &AppState,
    opportunity_id: &str,
    verdict: FeedbackVerdict,
    safe_note: Option<String>,
) -> Result<OpportunityDto, DomainError> {
    let opp_id = parse_uuid(opportunity_id, "opportunity_id")?;
    let mut engine = state
        .pattern_engine
        .lock()
        .map_err(|_| DomainError::policy_unavailable("motor de análise indisponível"))?;
    let review = state
        .review_manager
        .lock()
        .map_err(|_| DomainError::policy_unavailable("gerenciador de revisão indisponível"))?;
    let dto = apply_opportunity_review(&mut engine, &review, opp_id, verdict, safe_note)?;
    if let Some(updated_opp) = review.get(opp_id)? {
        state.storage.persist_opportunity_review(
            &updated_opp,
            verdict,
            dto.review_note.as_deref(),
        )?;
    }
    Ok(dto)
}

/// Aplica veredito humano sobre uma oportunidade preservando evidência imutável (`AC12`).
#[tauri::command]
pub fn opportunity_review(
    state: State<'_, AppState>,
    opportunity_id: String,
    verdict: FeedbackVerdict,
    safe_note: Option<String>,
) -> Result<OpportunityDto, DomainError> {
    apply_opportunity_review_on_state(&state, &opportunity_id, verdict, safe_note)
}

/// Registra um ensaio pareado antes/depois e devolve o resumo estatístico (`AC14`).
#[tauri::command]
pub fn trials_record(
    state: State<'_, AppState>,
    task_id: String,
    opportunity_id: Option<String>,
    baseline_ms: u64,
    alternative_ms: u64,
    comparable: bool,
    declared_weekly_frequency: Option<u32>,
) -> Result<TrialRecordResponseDto, DomainError> {
    let t_id = parse_uuid(&task_id, "task_id")?;
    let o_id = parse_optional_uuid(opportunity_id, "opportunity_id")?;
    let trials = state
        .trial_service
        .lock()
        .map_err(|_| DomainError::policy_unavailable("serviço de ensaios indisponível"))?;
    let (record, summary) = trials.record(
        t_id,
        o_id,
        baseline_ms,
        alternative_ms,
        comparable,
        declared_weekly_frequency,
    )?;
    Ok(TrialRecordResponseDto { record, summary })
}

/// Retorna os registros e resumo estatístico atual de uma tarefa (`AC14`).
#[tauri::command]
pub fn trials_summary(
    state: State<'_, AppState>,
    task_id: String,
    declared_weekly_frequency: Option<u32>,
) -> Result<(Vec<TrialRecord>, TrialSummary), DomainError> {
    let t_id = parse_uuid(&task_id, "task_id")?;
    let trials = state
        .trial_service
        .lock()
        .map_err(|_| DomainError::policy_unavailable("serviço de ensaios indisponível"))?;
    let records = trials.records_for_task(t_id)?;
    let summary = trials.summary(t_id, declared_weekly_frequency)?;
    Ok((records, summary))
}

/// Busca atalhos no catálogo versionado com documentação verificada (`AC13`).
#[tauri::command]
pub fn shortcuts_search(
    state: State<'_, AppState>,
    query: Option<String>,
    app_filter: Option<String>,
) -> Result<Vec<CatalogEntry>, DomainError> {
    search_shortcuts(&state.shortcut_catalog, query, app_filter)
}

/// Marca manualmente um atalho como aprendido (zero captura de teclas, `AC13`).
#[tauri::command]
pub fn shortcuts_mark_learned(
    state: State<'_, AppState>,
    shortcut_id: String,
    learned: bool,
) -> Result<CatalogEntry, DomainError> {
    let s_id = parse_uuid(&shortcut_id, "shortcut_id")?;
    state.shortcut_catalog.mark_learned(s_id, learned)
}

/// Lista os rascunhos de planos Markdown salvos localmente (`AC15`).
#[tauri::command]
pub fn plans_list(state: State<'_, AppState>) -> Result<Vec<AutomationPlan>, DomainError> {
    let guard = state
        .plans_store
        .lock()
        .map_err(|_| DomainError::policy_unavailable("repositório de planos indisponível"))?;
    Ok(guard.clone())
}

/// Gera um novo rascunho de plano revisável em Markdown (**sem execução**, `AC15`).
#[tauri::command]
pub fn plans_draft(
    state: State<'_, AppState>,
    task_id: String,
    voluntary_description: String,
    safe_template_id: String,
) -> Result<AutomationPlan, DomainError> {
    let t_id = parse_uuid(&task_id, "task_id")?;
    let plan = state
        .plan_service
        .draft(t_id, &voluntary_description, &safe_template_id)?;
    let mut guard = state
        .plans_store
        .lock()
        .map_err(|_| DomainError::policy_unavailable("repositório de planos indisponível"))?;
    guard.insert(0, plan.clone());
    Ok(plan)
}

/// Descarta (remove) um rascunho de plano Markdown (`AC15`).
#[tauri::command]
pub fn plans_discard(state: State<'_, AppState>, plan_id: String) -> Result<bool, DomainError> {
    let p_id = parse_uuid(&plan_id, "plan_id")?;
    let mut guard = state
        .plans_store
        .lock()
        .map_err(|_| DomainError::policy_unavailable("repositório de planos indisponível"))?;
    let before = guard.len();
    guard.retain(|p| p.id != p_id);
    Ok(guard.len() < before)
}

/// Retorna KPIs semanais e série de cobertura `%` sem score de produtividade.
#[tauri::command]
pub fn reports_get_weekly_kpis(
    state: State<'_, AppState>,
    opportunity_ids: Option<Vec<String>>,
) -> Result<WeeklyReportKpisDto, DomainError> {
    let ids = opportunity_ids.unwrap_or_default();
    let trials = state
        .trial_service
        .lock()
        .map_err(|_| DomainError::policy_unavailable("serviço de ensaios indisponível"))?;
    let review = state
        .review_manager
        .lock()
        .map_err(|_| DomainError::policy_unavailable("gerenciador de revisão indisponível"))?;
    compute_weekly_report_kpis(&state.storage, &trials, &review, &ids)
}

/// Gera preview com `SHA-256` antes de gravar arquivo `.md`/`.json`/`.csv` (`AC16`).
#[tauri::command]
pub fn export_preview(
    state: State<'_, AppState>,
    format: ExportFormat,
    destination: Option<String>,
    include_plans: Option<bool>,
    session_ids: Option<Vec<String>>,
) -> Result<ExportPreviewDto, DomainError> {
    let plans = state
        .plans_store
        .lock()
        .map_err(|_| DomainError::policy_unavailable("repositório de planos indisponível"))?
        .clone();
    let mut pending = state
        .pending_exports
        .lock()
        .map_err(|_| DomainError::policy_unavailable("fila de exportação indisponível"))?;
    create_export_preview(
        &state.storage,
        &plans,
        &mut pending,
        format,
        destination,
        include_plans,
        session_ids,
    )
}

/// Confirma e grava o arquivo local correspondente ao `preview_id` (`AC16`).
#[tauri::command]
pub fn export_confirm(
    state: State<'_, AppState>,
    preview_id: String,
    request_id: String,
) -> Result<ExportReceiptDto, DomainError> {
    let mut pending = state
        .pending_exports
        .lock()
        .map_err(|_| DomainError::policy_unavailable("fila de exportação indisponível"))?;
    confirm_export_preview(&mut pending, &preview_id, &request_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::activity::seed_fixture_demo;
    use second_sight_analysis::MarkdownPlanService;

    #[test]
    fn full_s08_insights_flow_enforces_ac11_to_ac16() {
        let storage = Storage::open_in_memory().expect("in-memory storage");
        let _fixture_id = seed_fixture_demo(&storage).expect("seed fixture");

        let mut engine = DeterministicPatternEngine::new();
        let review = ReviewManager::new();
        let opps = compute_opportunities_list(&storage, &mut engine, &review, None)
            .expect("opportunities_list");
        assert!(!opps.is_empty());
        assert!(opps.len() <= MAX_SESSION_SUGGESTIONS);

        for opp in &opps {
            assert!(opp.limitation.to_lowercase().contains("não sabemos"));
        }

        // Evidência bruta permanece imutável após revisão (AC12).
        let first = &opps[0];
        let orig_evidence_id = first.evidence_id.clone();
        let orig_count = first.count;
        let orig_cov = first.coverage_bps;
        let first_uuid = Uuid::parse_str(&first.id).expect("opp uuid");

        let reviewed = apply_opportunity_review(
            &mut engine,
            &review,
            first_uuid,
            FeedbackVerdict::Useful,
            Some("Confirmado no teste sintético".to_owned()),
        )
        .expect("review useful");
        assert_eq!(reviewed.status, OpportunityStatus::Actionable);
        assert_eq!(reviewed.confidence, OpportunityConfidence::Confirmed);
        assert_eq!(reviewed.evidence_id, orig_evidence_id);
        assert_eq!(reviewed.count, orig_count);
        assert_eq!(reviewed.coverage_bps, orig_cov);

        // Ensaios pareados [11,12,13]s vs [4,5,6]s -> mediana 7s, soma 21s, sem ganho potencial sem frequência (AC14).
        let trials = InMemoryTrialService::new();
        for (b, a) in [(11_000u64, 4_000u64), (12_000, 5_000), (13_000, 6_000)] {
            let _ = trials
                .record(first_uuid, Some(first_uuid), b, a, true, None)
                .expect("record trial");
        }
        let summary_no_freq = trials.summary(first_uuid, None).expect("summary");
        assert_eq!(summary_no_freq.sample_count, 3);
        assert_eq!(summary_no_freq.median_diff_ms, Some(7_000));
        assert_eq!(summary_no_freq.total_measured_gain_ms, 21_000);
        assert_eq!(summary_no_freq.potential_gain_ms, None);

        let summary_with_freq = trials.summary(first_uuid, Some(5)).expect("summary freq");
        assert_eq!(summary_with_freq.potential_gain_ms, Some(35_000));

        // Catálogo manual de atalhos (AC13).
        let catalog = InMemoryShortcutCatalog::with_seed();
        let found = search_shortcuts(&catalog, Some("paleta".to_owned()), None).expect("search");
        assert_eq!(found.len(), 1);
        let marked = catalog
            .mark_learned(found[0].item.id, true)
            .expect("mark learned");
        assert!(marked.learned);

        // Plano MD revisável sem execução (AC15).
        let plan_service = MarkdownPlanService::new();
        let plan = plan_service
            .draft(
                first_uuid,
                "Organizar cópias sintéticas do projeto",
                "manual_checklist",
            )
            .expect("draft plan");
        assert!(plan.plan_markdown.contains("não executa"));
        assert_eq!(plan.status, "draft");

        // Export preview + confirm com SHA-256 (AC16).
        let store = build_export_store(&storage, &[plan]).expect("export store");
        let export_service = LocalExportService::new(store);
        let tmp_path = std::env::temp_dir().join(format!("ss-s08-test-{}.md", Uuid::new_v4()));
        let tmp_str = tmp_path.to_string_lossy().into_owned();
        let preview = export_service
            .preview(
                ExportSelection::Sessions(vec![Uuid::parse_str(FIXTURE_SESSION_ID).expect("uuid")]),
                ExportFormat::Markdown,
                &tmp_str,
            )
            .expect("preview");
        assert_eq!(preview.payload_hash_sha256.len(), 64);
        assert!(!preview.payload_minimal.to_lowercase().contains("canary_"));

        let receipt = export_service
            .confirm(preview.preview_id, Uuid::new_v4())
            .expect("confirm");
        assert_eq!(receipt.payload_hash_sha256, preview.payload_hash_sha256);
        assert!(tmp_path.exists());
        let _ = std::fs::remove_file(&tmp_path);

        // KPIs semanais sem score de produtividade.
        let kpis =
            compute_weekly_report_kpis(&storage, &trials, &review, std::slice::from_ref(&first.id))
                .expect("kpis");
        assert_eq!(kpis.sessions_count, 1);
        assert_eq!(kpis.validated_opportunities, 1);
        assert_eq!(kpis.measured_trials_count, 3);
        assert_eq!(kpis.total_measured_gain_ms, 21_000);
    }

    #[test]
    fn insights_rejects_empty_storage_export_and_destructive_plans() {
        let storage = Storage::open_in_memory().expect("empty storage");
        let mut engine = DeterministicPatternEngine::new();
        let review = ReviewManager::new();
        let opps = compute_opportunities_list(&storage, &mut engine, &review, None).expect("empty");
        assert!(opps.is_empty());

        let plan_service = MarkdownPlanService::new();
        let err = plan_service
            .draft(Uuid::new_v4(), "rm -rf /tmp/qualquer", "manual_checklist")
            .expect_err("must reject destructive command");
        assert_eq!(err.code, second_sight_core::ErrorCode::DeniedScope);
    }

    #[test]
    fn b7_fixture_opportunities_reference_only_real_stored_interval_ids() {
        let storage = Storage::open_in_memory().expect("in-memory storage");
        let fixture_id = seed_fixture_demo(&storage).expect("seed fixture");

        let stored_intervals = storage
            .list_intervals(fixture_id)
            .expect("stored intervals");
        let stored_ids: std::collections::BTreeSet<Uuid> =
            stored_intervals.iter().map(|i| i.id).collect();

        let engine = DeterministicPatternEngine::new();
        let raw_opps = engine
            .evaluate_with_keys(fixture_id, 1, &stored_intervals)
            .expect("evaluate real stored intervals");

        assert!(
            !raw_opps.is_empty(),
            "fixture real deve produzir oportunidades R01/R02"
        );
        let rules: std::collections::BTreeSet<&str> =
            raw_opps.iter().map(|(_, o)| o.rule_key.as_str()).collect();
        assert!(rules.contains("R01"), "fixture real deve acionar R01@1");
        assert!(rules.contains("R02"), "fixture real deve acionar R02@1");

        for (_, opp) in &raw_opps {
            assert!(!opp.evidence.interval_ids.is_empty());
            for iv_id in &opp.evidence.interval_ids {
                assert!(
                    stored_ids.contains(iv_id),
                    "interval_id {iv_id} da oportunidade não existe em activity_intervals"
                );
            }
        }
    }

    #[test]
    fn b6_export_requires_explicit_destination_and_plans_when_requested() {
        let storage = Storage::open_in_memory().expect("in-memory storage");
        let fixture_id = seed_fixture_demo(&storage).expect("seed fixture");
        let mut pending = PendingExportQueue::new();

        // Sem destino explícito -> erro (nunca cai em %TEMP%).
        let err_no_dest = create_export_preview(
            &storage,
            &[],
            &mut pending,
            ExportFormat::Markdown,
            None,
            Some(false),
            None,
        )
        .expect_err("export sem destino deve falhar");
        assert_eq!(err_no_dest.code, second_sight_core::ErrorCode::InvalidInput);

        let err_empty_dest = create_export_preview(
            &storage,
            &[],
            &mut pending,
            ExportFormat::Markdown,
            Some("   ".to_owned()),
            Some(false),
            None,
        )
        .expect_err("export com destino vazio deve falhar");
        assert_eq!(
            err_empty_dest.code,
            second_sight_core::ErrorCode::InvalidInput
        );

        // include_plans=true com 0 planos -> erro (nunca exporta sessões silenciosamente).
        let tmp_path = std::env::temp_dir().join(format!("ss-b6-test-{}.md", Uuid::new_v4()));
        let tmp_str = tmp_path.to_string_lossy().into_owned();
        let err_no_plans = create_export_preview(
            &storage,
            &[],
            &mut pending,
            ExportFormat::Markdown,
            Some(tmp_str.clone()),
            Some(true),
            None,
        )
        .expect_err("include_plans com 0 planos deve falhar");
        assert_eq!(
            err_no_plans.code,
            second_sight_core::ErrorCode::InvalidInput
        );

        // Com destino explícito e session_ids filtrado -> destination no preview e no recibo.
        let preview = create_export_preview(
            &storage,
            &[],
            &mut pending,
            ExportFormat::Markdown,
            Some(tmp_str.clone()),
            Some(false),
            Some(vec![fixture_id.as_hyphenated().to_string()]),
        )
        .expect("preview válido com destino explícito");
        assert_eq!(preview.destination, tmp_str);
        assert_eq!(preview.record_count, 1);

        let receipt = confirm_export_preview(
            &mut pending,
            &preview.preview_id,
            &Uuid::new_v4().as_hyphenated().to_string(),
        )
        .expect("confirm válido");
        assert_eq!(receipt.destination, tmp_str);
        assert_eq!(receipt.payload_hash_sha256, preview.payload_hash_sha256);
        assert!(tmp_path.exists());
        let _ = std::fs::remove_file(&tmp_path);
    }

    #[test]
    fn obs3_pending_export_queue_evicts_oldest_not_smallest_uuid() {
        let mut queue = PendingExportQueue::new();
        let oldest_id = Uuid::from_u128(0xffff_ffff_ffff_4fff_8fff_ffff_ffff_ffff);
        queue.insert(
            oldest_id,
            "C:\\Temp\\oldest.md".to_owned(),
            LocalExportService::new(ExportDataStore::new()),
        );
        let mut ids = Vec::new();
        for i in 1..=MAX_PENDING_EXPORTS {
            let id = Uuid::from_u128(i as u128);
            ids.push(id);
            queue.insert(
                id,
                format!("C:\\Temp\\exp-{i}.md"),
                LocalExportService::new(ExportDataStore::new()),
            );
        }
        assert_eq!(queue.len(), MAX_PENDING_EXPORTS);
        assert!(
            queue.get(&oldest_id).is_none(),
            "o preview mais antigo (maior UUID) deve ser despejado primeiro"
        );
        for id in ids {
            assert!(queue.get(&id).is_some());
        }
    }
}
