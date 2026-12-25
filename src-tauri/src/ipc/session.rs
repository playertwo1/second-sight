//! Comandos IPC finos para ciclo de vida de sessão, consentimento e tray (`S03.5`).
//!
//! Todos os comandos roteiam obrigatoriamente pelo [`ConsentManager`] em `AppState`,
//! não realizam leitura direta de plataforma, não usam rede e nunca expõem nomes
//! de aplicativos bloqueados.

use second_sight_core::{
    AllowedDurationMinutes, ConsentMode, ConsentPreview, DomainError, RetentionPolicy,
    SessionSnapshot, StopReason, KNOWN_SAFE_APP_KEYS,
};
use tauri::{AppHandle, State};
use uuid::Uuid;

use crate::app_state::{AppState, TrayStatusDto};
use crate::ipc::privacy_health::{parse_retention, SETTING_RETENTION};
use crate::tray;

fn parse_uuid(raw: &str, field: &str) -> Result<Uuid, DomainError> {
    Uuid::parse_str(raw).map_err(|_| DomainError::invalid_input(format!("{field} inválido")))
}

/// Retorna o snapshot atual da sessão de consentimento.
#[tauri::command]
pub fn session_get_state(state: State<'_, AppState>) -> SessionSnapshot {
    let _ = state.consent.tick_expiration();
    state.consent.snapshot()
}

/// Solicita um preview de escopo de consentimento (sem iniciar coleta).
#[tauri::command]
pub fn session_request(
    app: AppHandle,
    state: State<'_, AppState>,
    request_id: String,
    mode: ConsentMode,
    app_keys: Vec<String>,
    duration_minutes: u32,
) -> Result<ConsentPreview, DomainError> {
    let req_id = parse_uuid(&request_id, "request_id")?;
    let duration = AllowedDurationMinutes::from_minutes(u64::from(duration_minutes))
        .ok_or_else(|| DomainError::invalid_input("duration_minutes não permitido"))?;
    let preview = state
        .consent
        .request_session(req_id, mode, app_keys, duration)?;
    let _ = tray::refresh_tray(&app);
    Ok(preview)
}

/// Confirma explicitamente o preview e ativa `ACTIVE_METADATA`.
#[tauri::command]
pub fn session_confirm(
    app: AppHandle,
    state: State<'_, AppState>,
    request_id: String,
    preview_id: String,
) -> Result<SessionSnapshot, DomainError> {
    let req_id = parse_uuid(&request_id, "request_id")?;
    let prev_id = parse_uuid(&preview_id, "preview_id")?;
    if !state.is_listener_healthy() {
        state.ensure_session_listener()?;
    }
    let _ = state.consent.confirm(req_id, prev_id)?;
    if !state.is_listener_healthy() {
        let _ = state.consent.force_safe_off(StopReason::SensorError);
        let _ = tray::refresh_tray(&app);
        return Err(DomainError::policy_unavailable(
            "listener de eventos do sistema indisponível; sessão encerrada em SAFE_OFF",
        ));
    }
    if !tray::refresh_tray(&app) {
        return Err(DomainError::policy_unavailable(
            "falha ao atualizar indicador persistente na bandeja; sessão encerrada em SAFE_OFF",
        ));
    }
    Ok(state.consent.snapshot())
}

/// Pausa uma sessão ativa (`ACTIVE_METADATA` -> `PAUSED`).
#[tauri::command]
pub fn session_pause(
    app: AppHandle,
    state: State<'_, AppState>,
    request_id: String,
    session_id: String,
) -> Result<SessionSnapshot, DomainError> {
    let req_id = parse_uuid(&request_id, "request_id")?;
    let sess_id = parse_uuid(&session_id, "session_id")?;
    let _ = state.consent.pause(req_id, sess_id)?;
    let _ = tray::refresh_tray(&app);
    Ok(state.consent.snapshot())
}

/// Retoma manualmente uma sessão pausada se política, prazo e SO permitirem.
#[tauri::command]
pub fn session_resume(
    app: AppHandle,
    state: State<'_, AppState>,
    request_id: String,
    session_id: String,
) -> Result<SessionSnapshot, DomainError> {
    let req_id = parse_uuid(&request_id, "request_id")?;
    let sess_id = parse_uuid(&session_id, "session_id")?;
    if !state.is_listener_healthy() {
        state.ensure_session_listener()?;
    }
    let _ = state.consent.resume(req_id, sess_id)?;
    if !state.is_listener_healthy() {
        let _ = state.consent.force_safe_off(StopReason::SensorError);
        let _ = tray::refresh_tray(&app);
        return Err(DomainError::policy_unavailable(
            "listener de eventos do sistema indisponível; sessão encerrada em SAFE_OFF",
        ));
    }
    if !tray::refresh_tray(&app) {
        return Err(DomainError::policy_unavailable(
            "falha ao atualizar indicador persistente na bandeja; sessão encerrada em SAFE_OFF",
        ));
    }
    Ok(state.consent.snapshot())
}

/// Encerra explicitamente a sessão (`OFF`).
#[tauri::command]
pub fn session_stop(
    app: AppHandle,
    state: State<'_, AppState>,
    request_id: String,
    session_id: String,
    reason: Option<StopReason>,
) -> Result<SessionSnapshot, DomainError> {
    let req_id = parse_uuid(&request_id, "request_id")?;
    let sess_id = parse_uuid(&session_id, "session_id")?;
    let _ = state
        .consent
        .stop(req_id, sess_id, reason.unwrap_or(StopReason::UserStopped))?;
    if let Ok(raw) = state.storage.get_setting(SETTING_RETENTION) {
        if parse_retention(raw.as_deref()) == RetentionPolicy::EndOfSession {
            let _ = state.apply_configured_retention(Some(sess_id));
        }
    }
    let _ = tray::refresh_tray(&app);
    Ok(state.consent.snapshot())
}

/// Sai de `SAFE_OFF` exclusivamente para `OFF` quando política e indicador estiverem saudáveis.
#[tauri::command]
pub fn session_reset_safe_off(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SessionSnapshot, DomainError> {
    state.ensure_session_listener()?;
    let _ = state.consent.reset_safe_off_to_off()?;
    let _ = tray::refresh_tray(&app);
    Ok(state.consent.snapshot())
}

/// Lista somente os identificadores do catálogo positivo padrão (apps bloqueados são recusados no core).
#[tauri::command]
pub fn session_list_known_safe_apps() -> Vec<String> {
    KNOWN_SAFE_APP_KEYS
        .iter()
        .map(|key| (*key).to_owned())
        .collect()
}

/// Retorna o estado redigido do indicador persistente na bandeja.
#[tauri::command]
pub fn tray_get_status(state: State<'_, AppState>) -> TrayStatusDto {
    state.compute_tray_status()
}
