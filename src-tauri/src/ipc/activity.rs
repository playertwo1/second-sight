//! Comandos IPC finos de atividade, agregados e demonstração controlada (`S07`).
//!
//! Garantias invioláveis:
//! - Nenhum score de produtividade ou julgamento de trocas de aplicativo.
//! - Nenhum título de janela, URL, caminho de arquivo ou miniatura.
//! - Aplicativos fora do catálogo `KNOWN_SAFE_APP_KEYS` nunca são nomeados.
//! - Lacunas bloqueadas/não observadas retornam `app_id = None`.

use std::collections::{BTreeMap, BTreeSet};

use second_sight_core::{
    ActivityInterval, ActivityState, AppProfile, ConsentMode, ConsentRecord, DomainError,
    ObservationQuality, OpaqueAppId, SessionState, StopReason, KNOWN_SAFE_APP_KEYS, POLICY_VERSION,
};
use second_sight_storage::{current_utc_iso, Storage, StoredSession};
use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

use crate::app_state::AppState;

const FIXTURE_SESSION_ID: &str = "00000000-0000-4000-8000-0000000000d0";
const FIXTURE_CONSENT_ID: &str = "00000000-0000-4000-8000-0000000000c0";

/// Distribuição de tempo por aplicativo permitido (sem score de produtividade).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppBreakdownDto {
    pub app_id: String,
    pub app_key: String,
    pub label: String,
    pub active_ms: u64,
    pub idle_ms: u64,
    pub share_pct: u32,
    pub transitions: u64,
}

/// Bloco temporal agregado para o gráfico de área/ritmo da Tela `02`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RhythmBucketDto {
    pub bucket_index: u32,
    pub label: String,
    pub active_ms: u64,
    pub idle_ms: u64,
    pub unobserved_ms: u64,
}

/// Resumo agregado do painel (`activity_get_dashboard_summary`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DashboardSummaryDto {
    pub session_state: SessionState,
    pub session_id: Option<String>,
    pub active_ms: u64,
    pub idle_ms: u64,
    pub unobserved_ms: u64,
    pub total_ms: u64,
    pub coverage_pct: u32,
    pub transitions: u64,
    pub app_breakdown: Vec<AppBreakdownDto>,
    pub rhythm_buckets: Vec<RhythmBucketDto>,
    pub data_source: String,
}

/// Intervalo redigido para swimlanes e tabela limpa da Tela `04`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntervalDto {
    pub id: String,
    pub session_id: String,
    pub app_id: Option<String>,
    pub app_key: Option<String>,
    pub app_label: Option<String>,
    pub start_ms: u64,
    pub end_ms: u64,
    pub duration_ms: u64,
    pub state: ActivityState,
    pub quality: ObservationQuality,
}

fn friendly_label_for_known_safe(key: &str) -> &'static str {
    match key {
        "code" | "editor" | "fixture_editor" => "VS Code",
        "obsidian" | "fixture_notes" => "Obsidian",
        "figma" => "Figma",
        "explorer" | "fixture_explorer" => "Explorador",
        "notepad" => "Bloco de Notas",
        "notepad++" => "Notepad++",
        "devenv" => "Visual Studio",
        "idea64" => "IntelliJ IDEA",
        "clion64" => "CLion",
        "rustrover64" => "RustRover",
        "rider64" => "Rider",
        "pycharm64" => "PyCharm",
        "webstorm64" => "WebStorm",
        "goland64" => "GoLand",
        "zed" => "Zed",
        "sublime_text" => "Sublime Text",
        "blender" => "Blender",
        "winword" => "Word",
        "excel" => "Excel",
        "powerpnt" => "PowerPoint",
        "calc" | "calculatorapp" => "Calculadora",
        "mspaint" => "Paint",
        "terminal_fixture" => "Terminal (Fixture)",
        _ => "App permitido",
    }
}

fn known_safe_lookup() -> BTreeMap<OpaqueAppId, (&'static str, &'static str)> {
    KNOWN_SAFE_APP_KEYS
        .iter()
        .map(|key| {
            (
                OpaqueAppId::from_normalized_key(key),
                (*key, friendly_label_for_known_safe(key)),
            )
        })
        .collect()
}

fn parse_optional_uuid(raw: Option<String>, field: &str) -> Result<Option<Uuid>, DomainError> {
    match raw {
        None => Ok(None),
        Some(val) if val.trim().is_empty() => Ok(None),
        Some(val) => Uuid::parse_str(val.trim())
            .map(Some)
            .map_err(|_| DomainError::invalid_input(format!("{field} inválido"))),
    }
}

fn resolve_target_session(
    storage: &Storage,
    requested: Option<Uuid>,
) -> Result<Option<StoredSession>, DomainError> {
    if let Some(session_id) = requested {
        return storage.get_session(session_id);
    }
    let sessions = storage.list_sessions()?;
    Ok(sessions.into_iter().next())
}

fn build_rhythm_buckets(intervals: &[ActivityInterval]) -> Vec<RhythmBucketDto> {
    const BUCKETS: usize = 12;
    let Some(min_start) = intervals.iter().map(|i| i.start_ms).min() else {
        return Vec::new();
    };
    let Some(max_end) = intervals.iter().map(|i| i.end_ms).max() else {
        return Vec::new();
    };
    let total_span = max_end.saturating_sub(min_start);
    if total_span == 0 {
        return Vec::new();
    }

    let bucket_span = (total_span / BUCKETS as u64).max(1);
    let mut active = [0u64; BUCKETS];
    let mut idle = [0u64; BUCKETS];
    let mut unobserved = [0u64; BUCKETS];

    for interval in intervals {
        let mut cursor = interval.start_ms;
        while cursor < interval.end_ms {
            let rel = cursor.saturating_sub(min_start);
            let idx = ((rel / bucket_span) as usize).min(BUCKETS - 1);
            let bucket_end = if idx == BUCKETS - 1 {
                max_end
            } else {
                min_start.saturating_add((idx as u64 + 1) * bucket_span)
            };
            let slice_end = interval.end_ms.min(bucket_end.max(cursor + 1));
            let delta = slice_end.saturating_sub(cursor);
            match interval.state {
                ActivityState::Active => active[idx] = active[idx].saturating_add(delta),
                ActivityState::Idle => idle[idx] = idle[idx].saturating_add(delta),
                ActivityState::Unobserved => {
                    unobserved[idx] = unobserved[idx].saturating_add(delta);
                }
            }
            cursor = slice_end;
        }
    }

    (0..BUCKETS)
        .map(|i| {
            let start_min = (i as u64 * bucket_span) / 60_000;
            RhythmBucketDto {
                bucket_index: i as u32,
                label: format!("+{start_min}m"),
                active_ms: active[i],
                idle_ms: idle[i],
                unobserved_ms: unobserved[i],
            }
        })
        .collect()
}

pub(crate) fn compute_dashboard_summary(
    storage: &Storage,
    session_state: SessionState,
    requested_session_id: Option<Uuid>,
) -> Result<DashboardSummaryDto, DomainError> {
    let target = resolve_target_session(storage, requested_session_id)?;
    let Some(session) = target else {
        return Ok(DashboardSummaryDto {
            session_state,
            session_id: None,
            active_ms: 0,
            idle_ms: 0,
            unobserved_ms: 0,
            total_ms: 0,
            coverage_pct: 0,
            transitions: 0,
            app_breakdown: Vec::new(),
            rhythm_buckets: Vec::new(),
            data_source: "empty".to_owned(),
        });
    };

    let lookup = known_safe_lookup();
    let intervals = storage.list_intervals(session.id)?;
    let mut aggregates = storage.get_session_aggregates(session.id)?;
    if aggregates.is_empty() && !intervals.is_empty() {
        aggregates = storage.rebuild_session_aggregates(session.id)?;
    }

    let mut active_ms = 0u64;
    let mut idle_ms = 0u64;
    let mut unobserved_ms = 0u64;
    let mut transitions = 0u64;

    for agg in &aggregates {
        active_ms = active_ms.saturating_add(agg.active_ms);
        idle_ms = idle_ms.saturating_add(agg.idle_ms);
        unobserved_ms = unobserved_ms.saturating_add(agg.unobserved_ms);
        transitions = transitions.saturating_add(agg.transitions);
    }

    let total_ms = active_ms
        .saturating_add(idle_ms)
        .saturating_add(unobserved_ms);
    let observed_ms = active_ms.saturating_add(idle_ms);
    let coverage_pct = observed_ms
        .saturating_mul(100)
        .checked_div(total_ms)
        .unwrap_or(0)
        .min(100) as u32;

    let mut app_breakdown: Vec<AppBreakdownDto> = aggregates
        .into_iter()
        .filter_map(|agg| {
            let app_id = agg.app_id?;
            let (app_key, label) = lookup.get(&app_id)?;
            let share_pct = agg
                .active_ms
                .saturating_mul(100)
                .checked_div(active_ms)
                .unwrap_or(0)
                .min(100) as u32;
            Some(AppBreakdownDto {
                app_id: app_id.as_hyphenated(),
                app_key: (*app_key).to_owned(),
                label: (*label).to_owned(),
                active_ms: agg.active_ms,
                idle_ms: agg.idle_ms,
                share_pct,
                transitions: agg.transitions,
            })
        })
        .collect();

    app_breakdown.sort_by(|a, b| {
        b.active_ms
            .cmp(&a.active_ms)
            .then_with(|| a.label.cmp(&b.label))
    });

    let fixture_uuid = Uuid::parse_str(FIXTURE_SESSION_ID).expect("UUID fixture válido");
    let data_source = if session.id == fixture_uuid {
        "fixture_demo".to_owned()
    } else {
        "session".to_owned()
    };

    Ok(DashboardSummaryDto {
        session_state,
        session_id: Some(session.id.as_hyphenated().to_string()),
        active_ms,
        idle_ms,
        unobserved_ms,
        total_ms,
        coverage_pct,
        transitions,
        app_breakdown,
        rhythm_buckets: build_rhythm_buckets(&intervals),
        data_source,
    })
}

pub(crate) fn compute_interval_list(
    storage: &Storage,
    requested_session_id: Option<Uuid>,
) -> Result<Vec<IntervalDto>, DomainError> {
    let Some(session) = resolve_target_session(storage, requested_session_id)? else {
        return Ok(Vec::new());
    };
    let lookup = known_safe_lookup();
    let intervals = storage.list_intervals(session.id)?;

    Ok(intervals
        .into_iter()
        .map(|interval| {
            let (app_id, app_key, app_label) = match interval.app_id {
                Some(opaque) => match lookup.get(&opaque) {
                    Some((k, label)) => (
                        Some(opaque.as_hyphenated()),
                        Some((*k).to_owned()),
                        Some((*label).to_owned()),
                    ),
                    None => (Some(opaque.as_hyphenated()), None, None),
                },
                None => (None, None, None),
            };
            IntervalDto {
                id: interval.id.as_hyphenated().to_string(),
                session_id: interval.session_id.as_hyphenated().to_string(),
                app_id,
                app_key,
                app_label,
                start_ms: interval.start_ms,
                end_ms: interval.end_ms,
                duration_ms: interval.end_ms.saturating_sub(interval.start_ms),
                state: interval.state,
                quality: interval.quality,
            }
        })
        .collect())
}

pub(crate) fn seed_fixture_demo(storage: &Storage) -> Result<Uuid, DomainError> {
    let session_id = Uuid::parse_str(FIXTURE_SESSION_ID).expect("UUID fixture válido");
    let existing_session = storage.get_session(session_id)?;
    if existing_session.is_some() && !storage.list_intervals(session_id)?.is_empty() {
        return Ok(session_id);
    }

    let consent_id = existing_session
        .as_ref()
        .map(|s| s.consent_id)
        .unwrap_or_else(|| {
            Uuid::parse_str(FIXTURE_CONSENT_ID).expect("UUID consentimento fixture")
        });
    let now_iso = current_utc_iso();
    let allowed_keys = ["editor", "explorer", "terminal_fixture"];
    let mut allowed_ids = BTreeSet::new();

    for key in allowed_keys {
        let app_id = OpaqueAppId::from_normalized_key(key);
        allowed_ids.insert(app_id);
        storage.upsert_app_profile(&AppProfile {
            id: app_id,
            app_key: key.to_owned(),
            label: friendly_label_for_known_safe(key).to_owned(),
            consent_scope: ConsentMode::Metadata,
            enabled: true,
            created_at: now_iso.clone(),
        })?;
    }

    // Idempotente: reutiliza consent_records caso tenha sobrevivido a exclusão por sessão/idade.
    storage.ensure_consent_record(&ConsentRecord {
        id: consent_id,
        scope_version: 1,
        mode: ConsentMode::Metadata,
        approved_at: now_iso.clone(),
        expires_at: now_iso.clone(),
        revoked_at: None,
        policy_version: POLICY_VERSION.to_owned(),
        allowed_app_ids: allowed_ids,
    })?;

    // Sessão determinística de 15 minutos (900_000 ms) com intervalos reais que satisfazem:
    // - R01@1: >= 4 alternâncias adjacentes `editor <-> explorer` em janela de 10 min (>= 5 min ativos);
    // - R02@1: >= 3 retornos curtos (< 30 s) a `editor` via `terminal_fixture`;
    // - Idle (`EstimatedIdle`) e lacuna anônima `Unobserved` (`app_id: None`).
    let planned_ms = 15 * 60_000u64;
    if existing_session.is_some() {
        // Preserva a linha em `sessions` (e portanto `opportunities`/`feedback` salvos pelo usuário),
        // atualizando apenas `started_at`/`ended_at` para que a retenção não expire os novos intervalos.
        storage.touch_session_timestamps(session_id, &now_iso, Some(&now_iso))?;
    } else {
        storage.create_session(&StoredSession {
            id: session_id,
            consent_id,
            state: SessionState::Off,
            started_at: now_iso.clone(),
            ended_at: Some(now_iso),
            planned_ms,
            last_heartbeat_ms: planned_ms,
            stop_reason: Some(StopReason::UserStopped),
        })?;
    }

    let editor = OpaqueAppId::from_normalized_key("editor");
    let explorer = OpaqueAppId::from_normalized_key("explorer");
    let terminal = OpaqueAppId::from_normalized_key("terminal_fixture");

    let spec: &[(
        Option<OpaqueAppId>,
        u64,
        u64,
        ActivityState,
        ObservationQuality,
    )] = &[
        // R01@1: 6 alternâncias adjacentes `editor <-> explorer` em [60s, 360s].
        (
            Some(editor),
            0,
            60_000,
            ActivityState::Active,
            ObservationQuality::Observed,
        ),
        (
            Some(explorer),
            60_000,
            120_000,
            ActivityState::Active,
            ObservationQuality::Observed,
        ),
        (
            Some(editor),
            120_000,
            180_000,
            ActivityState::Active,
            ObservationQuality::Observed,
        ),
        (
            Some(explorer),
            180_000,
            240_000,
            ActivityState::Active,
            ObservationQuality::Observed,
        ),
        (
            Some(editor),
            240_000,
            300_000,
            ActivityState::Active,
            ObservationQuality::Observed,
        ),
        (
            Some(explorer),
            300_000,
            360_000,
            ActivityState::Active,
            ObservationQuality::Observed,
        ),
        (
            Some(editor),
            360_000,
            405_000,
            ActivityState::Active,
            ObservationQuality::Observed,
        ),
        // R02@1: 3 retornos curtos (< 30 s) a `editor` via `terminal_fixture`.
        (
            Some(terminal),
            405_000,
            420_000,
            ActivityState::Active,
            ObservationQuality::Observed,
        ),
        (
            Some(editor),
            420_000,
            465_000,
            ActivityState::Active,
            ObservationQuality::Observed,
        ),
        (
            Some(terminal),
            465_000,
            483_000,
            ActivityState::Active,
            ObservationQuality::Observed,
        ),
        (
            Some(editor),
            483_000,
            528_000,
            ActivityState::Active,
            ObservationQuality::Observed,
        ),
        (
            Some(terminal),
            528_000,
            540_000,
            ActivityState::Active,
            ObservationQuality::Observed,
        ),
        (
            Some(editor),
            540_000,
            600_000,
            ActivityState::Active,
            ObservationQuality::Observed,
        ),
        // Idle + lacuna anônima (`app_id: None`) + retorno final ao editor.
        (
            None,
            600_000,
            720_000,
            ActivityState::Idle,
            ObservationQuality::EstimatedIdle,
        ),
        (
            None,
            720_000,
            810_000,
            ActivityState::Unobserved,
            ObservationQuality::Gap,
        ),
        (
            Some(editor),
            810_000,
            900_000,
            ActivityState::Active,
            ObservationQuality::Observed,
        ),
    ];

    let intervals: Vec<ActivityInterval> = spec
        .iter()
        .enumerate()
        .map(|(idx, (app_id, start_ms, end_ms, state, quality))| {
            let id = Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_1000u128 + idx as u128);
            ActivityInterval {
                id,
                session_id,
                app_id: *app_id,
                start_ms: *start_ms,
                end_ms: *end_ms,
                state: *state,
                quality: *quality,
            }
        })
        .collect();

    storage.insert_intervals(&intervals)?;
    let _ = storage.rebuild_session_aggregates(session_id)?;
    let _ = storage.append_privacy_audit("fixture_demo_loaded", "ok", POLICY_VERSION);
    Ok(session_id)
}

/// Retorna o resumo agregado para a Tela `02` (zero score de produtividade, zero apps bloqueados).
#[tauri::command]
pub fn activity_get_dashboard_summary(
    state: State<'_, AppState>,
    session_id: Option<String>,
) -> Result<DashboardSummaryDto, DomainError> {
    let requested = parse_optional_uuid(session_id, "session_id")?;
    let snapshot = state.consent.snapshot();
    compute_dashboard_summary(&state.storage, snapshot.state, requested)
}

/// Retorna os intervalos ordenados da sessão para a Tela `04` (lacunas anônimas com `app_id = None`).
#[tauri::command]
pub fn activity_list_intervals(
    state: State<'_, AppState>,
    session_id: Option<String>,
) -> Result<Vec<IntervalDto>, DomainError> {
    let requested = parse_optional_uuid(session_id, "session_id")?;
    compute_interval_list(&state.storage, requested)
}

/// Carrega um cenário sintético determinístico sobre apps permitidos (`KNOWN_SAFE_APP_KEYS`)
/// sob solicitação explícita do usuário para demonstração/inspeção local.
#[tauri::command]
pub fn activity_load_fixture_demo(
    state: State<'_, AppState>,
) -> Result<DashboardSummaryDto, DomainError> {
    let fixture_id = seed_fixture_demo(&state.storage)?;
    let snapshot = state.consent.snapshot();
    compute_dashboard_summary(&state.storage, snapshot.state, Some(fixture_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_storage_returns_zeroed_summary_and_no_intervals() {
        let storage = Storage::open_in_memory().expect("in-memory storage");
        let summary =
            compute_dashboard_summary(&storage, SessionState::Off, None).expect("empty summary");
        assert_eq!(summary.session_state, SessionState::Off);
        assert_eq!(summary.total_ms, 0);
        assert_eq!(summary.coverage_pct, 0);
        assert_eq!(summary.data_source, "empty");
        assert!(summary.app_breakdown.is_empty());

        let intervals = compute_interval_list(&storage, None).expect("empty intervals");
        assert!(intervals.is_empty());
    }

    #[test]
    fn fixture_demo_is_idempotent_and_strictly_redacted() {
        let storage = Storage::open_in_memory().expect("in-memory storage");
        let first_id = seed_fixture_demo(&storage).expect("seed first");
        let second_id = seed_fixture_demo(&storage).expect("seed idempotent");
        assert_eq!(first_id, second_id);

        let summary = compute_dashboard_summary(&storage, SessionState::Off, Some(first_id))
            .expect("summary");
        assert_eq!(summary.data_source, "fixture_demo");
        assert_eq!(summary.total_ms, 900_000);
        assert_eq!(summary.unobserved_ms, 90_000);
        assert_eq!(summary.idle_ms, 120_000);
        assert_eq!(summary.active_ms, 690_000);
        assert_eq!(summary.coverage_pct, 90);
        assert!(!summary.app_breakdown.is_empty());
        assert_eq!(summary.rhythm_buckets.len(), 12);

        let json = serde_json::to_string(&summary).expect("serialize summary");
        for forbidden in [
            "chrome",
            "bitwarden",
            "outlook",
            "slack",
            "productivity",
            "score",
        ] {
            assert!(
                !json.to_lowercase().contains(forbidden),
                "campo ou nome proibido encontrado: {forbidden}"
            );
        }

        let intervals = compute_interval_list(&storage, Some(first_id)).expect("intervals");
        assert_eq!(intervals.len(), 16);
        for pair in intervals.windows(2) {
            assert_eq!(pair[0].end_ms, pair[1].start_ms);
        }
        let gaps: Vec<_> = intervals
            .iter()
            .filter(|i| i.state == ActivityState::Unobserved)
            .collect();
        assert_eq!(gaps.len(), 1);
        for gap in gaps {
            assert!(gap.app_id.is_none());
            assert!(gap.app_key.is_none());
            assert!(gap.app_label.is_none());
        }
    }
}
