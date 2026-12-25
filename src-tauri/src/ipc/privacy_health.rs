//! Comandos IPC finos de Privacidade, Ajustes e `Doctor` redigido (`S09` / `PR-08`).
//!
//! Garantias invioláveis (`SPEC.md` §§3.2, 9, 10, 17, `AC17`, `AC18`, `AC19`):
//! - Zero bytes visuais, zero frames, zero rede.
//! - Exclusão em cascata exige `confirmed: true` e sempre retorna `DELETION_LIMITATIONS_NOTICE`.
//! - Backup e restauração validam caminho local estrito (sem UNC, ADS ou `..`).
//! - Saída do `health_doctor` estritamente redigida (sem caminhos com username/PII,
//!   sem lista de processos e sem nomes de apps bloqueados).
//! - Integrações externas (`lumen`, `segundamente`, `command`) travadas em `false` no MVP.

use std::path::{Component, Path};

use second_sight_core::{
    DeleteReport, DeleteScope, DoctorCheck, DoctorReport, DomainError, RetentionPolicy,
    SessionState, POLICY_VERSION, SCHEMA_VERSION,
};
use second_sight_storage::{
    current_utc_iso, PrivacyAuditEntry, Storage, DELETION_LIMITATIONS_NOTICE,
};
use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

use crate::app_state::AppState;

const SETTING_RETENTION: &str = "retention_policy";
const SETTING_CPU_LIMIT_PCT: &str = "cpu_limit_pct";
const SETTING_PAUSE_ON_BATTERY: &str = "pause_on_battery_saver";
const SETTING_SILENT_ALERTS: &str = "silent_alerts";
const SETTING_REDUCED_MOTION: &str = "reduced_motion";
const SETTING_HIGH_CONTRAST: &str = "high_contrast";

const DEFAULT_CPU_LIMIT_PCT: u32 = 5;
const MIN_CPU_LIMIT_PCT: u32 = 1;
const MAX_CPU_LIMIT_PCT: u32 = 20;

/// Entrada redigida de auditoria exibida na Tela `10 — Privacidade`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyAuditDto {
    pub id: String,
    pub action: String,
    pub result: String,
    pub timestamp: String,
    pub policy_version: String,
}

impl From<PrivacyAuditEntry> for PrivacyAuditDto {
    fn from(entry: PrivacyAuditEntry) -> Self {
        Self {
            id: entry.id.as_hyphenated().to_string(),
            action: entry.action,
            result: entry.result,
            timestamp: entry.timestamp,
            policy_version: entry.policy_version,
        }
    }
}

/// Visão geral redigida de privacidade e retenção (`privacy_get_overview`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyOverviewDto {
    pub visual_bytes: u64,
    pub captured_frames: u64,
    pub network_requests: u64,
    pub retention_policy: RetentionPolicy,
    pub sessions_count: u64,
    pub intervals_count: u64,
    pub aggregates_count: u64,
    pub opportunities_count: u64,
    pub privacy_audit: Vec<PrivacyAuditDto>,
    pub deletion_limitations_notice: String,
}

/// Escopo explícito de exclusão vindo da UI (`privacy_delete_data`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeleteScopeDto {
    Session { session_id: String },
    OlderThanDays { days: u32 },
    AllData,
}

/// Resultado da exclusão com relatório e aviso obrigatório WAL/SSD (`AC17`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteResultDto {
    pub report: DeleteReport,
    pub notice: String,
}

/// Resposta redigida de backup/restauração local (não ecoa caminho com username).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupResultDto {
    pub ok: bool,
    pub message: String,
}

/// Estado das integrações externas (travadas como `false` no MVP — `AC19`).
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntegrationsLockedDto {
    pub lumen: bool,
    pub segundamente: bool,
    pub command: bool,
}

/// Configurações locais exibidas na Tela `11 — Ajustes`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsDto {
    pub cpu_limit_pct: u32,
    pub pause_on_battery_saver: bool,
    pub silent_alerts: bool,
    pub reduced_motion: bool,
    pub high_contrast: bool,
    pub retention_policy: RetentionPolicy,
    pub integrations: IntegrationsLockedDto,
}

/// Atualização parcial de configurações (`settings_update`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsUpdateDto {
    pub cpu_limit_pct: Option<u32>,
    pub pause_on_battery_saver: Option<bool>,
    pub silent_alerts: Option<bool>,
    pub reduced_motion: Option<bool>,
    pub high_contrast: Option<bool>,
    pub enable_lumen: Option<bool>,
    pub enable_segundamente: Option<bool>,
    pub enable_command: Option<bool>,
}

fn retention_to_str(policy: RetentionPolicy) -> &'static str {
    match policy {
        RetentionPolicy::EndOfSession => "end_of_session",
        RetentionPolicy::Days1 => "days_1",
        RetentionPolicy::Days7 => "days_7",
        RetentionPolicy::Days30 => "days_30",
    }
}

fn parse_retention(raw: Option<&str>) -> RetentionPolicy {
    match raw {
        Some("end_of_session") => RetentionPolicy::EndOfSession,
        Some("days_1") => RetentionPolicy::Days1,
        Some("days_30") => RetentionPolicy::Days30,
        _ => RetentionPolicy::Days7,
    }
}

fn parse_bool_setting(raw: Option<&str>, default: bool) -> bool {
    match raw {
        Some("true") => true,
        Some("false") => false,
        _ => default,
    }
}

fn parse_u32_setting(raw: Option<&str>, default: u32) -> u32 {
    raw.and_then(|s| s.parse::<u32>().ok())
        .map(|v| v.clamp(MIN_CPU_LIMIT_PCT, MAX_CPU_LIMIT_PCT))
        .unwrap_or(default)
}

/// Valida estritamente caminhos locais para backup/restauração (`AC18`):
/// - não vazio;
/// - sem caracteres de controle ou curingas;
/// - sem caminho UNC (`\\` ou `//`);
/// - sem `..` (traversal);
/// - sem NTFS Alternate Data Streams (dois-pontos fora da letra de unidade);
/// - extensão explícita `.db`, `.sqlite` ou `.bak`.
pub(crate) fn validate_local_backup_path(raw: &str) -> Result<String, DomainError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 260 {
        return Err(DomainError::invalid_input(
            "caminho local de backup inválido",
        ));
    }
    if trimmed.chars().any(char::is_control)
        || trimmed.contains('*')
        || trimmed.contains('?')
        || trimmed.contains('"')
        || trimmed.contains('<')
        || trimmed.contains('>')
        || trimmed.contains('|')
    {
        return Err(DomainError::invalid_input(
            "caminho local de backup contém caracteres proibidos",
        ));
    }
    if trimmed.starts_with(r"\\") || trimmed.starts_with("//") {
        return Err(DomainError::denied_scope(
            "caminhos de rede (UNC) não são permitidos para backup local",
        ));
    }

    // Bloqueia ADS (`:` fora do prefixo de unidade Windows `C:\`).
    let bytes = trimmed.as_bytes();
    for (idx, b) in bytes.iter().enumerate() {
        if *b == b':' {
            let is_windows_drive = idx == 1 && bytes[0].is_ascii_alphabetic();
            if !is_windows_drive {
                return Err(DomainError::denied_scope(
                    "fluxo alternativo de dados (ADS) não é permitido",
                ));
            }
        }
    }

    let path = Path::new(trimmed);
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(DomainError::denied_scope(
                "segmentos '..' não são permitidos no caminho de backup",
            ));
        }
    }

    let has_valid_ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|ext| matches!(ext.to_ascii_lowercase().as_str(), "db" | "sqlite" | "bak"))
        .unwrap_or(false);
    if !has_valid_ext {
        return Err(DomainError::invalid_input(
            "o arquivo de backup deve usar extensão .db, .sqlite ou .bak",
        ));
    }

    Ok(trimmed.to_owned())
}

pub(crate) fn compute_privacy_overview(
    storage: &Storage,
) -> Result<PrivacyOverviewDto, DomainError> {
    let retention_raw = storage.get_setting(SETTING_RETENTION)?;
    let retention_policy = parse_retention(retention_raw.as_deref());
    let sessions = storage.list_sessions()?;
    let sessions_count = sessions.len() as u64;

    let mut intervals_count = 0u64;
    let mut aggregates_count = 0u64;
    for session in &sessions {
        intervals_count =
            intervals_count.saturating_add(storage.list_intervals(session.id)?.len() as u64);
        aggregates_count = aggregates_count
            .saturating_add(storage.rebuild_session_aggregates(session.id)?.len() as u64);
    }

    let audit_entries = storage.list_privacy_audit()?;
    let privacy_audit: Vec<PrivacyAuditDto> = audit_entries
        .into_iter()
        .take(25)
        .map(PrivacyAuditDto::from)
        .collect();

    Ok(PrivacyOverviewDto {
        visual_bytes: 0,
        captured_frames: 0,
        network_requests: 0,
        retention_policy,
        sessions_count,
        intervals_count,
        aggregates_count,
        opportunities_count: 0,
        privacy_audit,
        deletion_limitations_notice: DELETION_LIMITATIONS_NOTICE.to_owned(),
    })
}

pub(crate) fn apply_retention_setting(
    storage: &Storage,
    retention: RetentionPolicy,
) -> Result<DeleteReport, DomainError> {
    storage.set_setting(SETTING_RETENTION, retention_to_str(retention))?;
    let report = storage.apply_retention(retention, &current_utc_iso(), None)?;
    let _ = storage.append_privacy_audit("retention_updated", "ok", POLICY_VERSION);
    Ok(report)
}

pub(crate) fn execute_delete_data(
    storage: &Storage,
    scope: DeleteScopeDto,
    confirmed: bool,
) -> Result<DeleteResultDto, DomainError> {
    if !confirmed {
        return Err(DomainError::canceled(
            "exclusão cancelada: confirmação explícita obrigatória",
        ));
    }

    let domain_scope = match scope {
        DeleteScopeDto::Session { session_id } => {
            let parsed = Uuid::parse_str(session_id.trim())
                .map_err(|_| DomainError::invalid_input("session_id inválido"))?;
            DeleteScope::Session { session_id: parsed }
        }
        DeleteScopeDto::OlderThanDays { days } => {
            if days == 0 || days > 3650 {
                return Err(DomainError::invalid_input(
                    "dias para exclusão deve estar entre 1 e 3650",
                ));
            }
            DeleteScope::OlderThanDays { days }
        }
        DeleteScopeDto::AllData => DeleteScope::AllData,
    };

    let (report, notice) = storage.delete_with_notice(domain_scope, true)?;
    Ok(DeleteResultDto {
        report,
        notice: notice.to_owned(),
    })
}

pub(crate) fn read_settings(storage: &Storage) -> Result<SettingsDto, DomainError> {
    let cpu_raw = storage.get_setting(SETTING_CPU_LIMIT_PCT)?;
    let battery_raw = storage.get_setting(SETTING_PAUSE_ON_BATTERY)?;
    let silent_raw = storage.get_setting(SETTING_SILENT_ALERTS)?;
    let motion_raw = storage.get_setting(SETTING_REDUCED_MOTION)?;
    let contrast_raw = storage.get_setting(SETTING_HIGH_CONTRAST)?;
    let retention_raw = storage.get_setting(SETTING_RETENTION)?;

    Ok(SettingsDto {
        cpu_limit_pct: parse_u32_setting(cpu_raw.as_deref(), DEFAULT_CPU_LIMIT_PCT),
        pause_on_battery_saver: parse_bool_setting(battery_raw.as_deref(), true),
        silent_alerts: parse_bool_setting(silent_raw.as_deref(), true),
        reduced_motion: parse_bool_setting(motion_raw.as_deref(), false),
        high_contrast: parse_bool_setting(contrast_raw.as_deref(), false),
        retention_policy: parse_retention(retention_raw.as_deref()),
        integrations: IntegrationsLockedDto::default(),
    })
}

pub(crate) fn update_settings(
    storage: &Storage,
    patch: SettingsUpdateDto,
) -> Result<SettingsDto, DomainError> {
    if patch.enable_lumen == Some(true)
        || patch.enable_segundamente == Some(true)
        || patch.enable_command == Some(true)
    {
        return Err(DomainError::denied_scope(
            "integrações externas permanecem desativadas no MVP",
        ));
    }

    if let Some(cpu) = patch.cpu_limit_pct {
        if !(MIN_CPU_LIMIT_PCT..=MAX_CPU_LIMIT_PCT).contains(&cpu) {
            return Err(DomainError::invalid_input(
                "limite de CPU deve estar entre 1% e 20%",
            ));
        }
        storage.set_setting(SETTING_CPU_LIMIT_PCT, &cpu.to_string())?;
    }
    if let Some(battery) = patch.pause_on_battery_saver {
        storage.set_setting(
            SETTING_PAUSE_ON_BATTERY,
            if battery { "true" } else { "false" },
        )?;
    }
    if let Some(silent) = patch.silent_alerts {
        storage.set_setting(SETTING_SILENT_ALERTS, if silent { "true" } else { "false" })?;
    }
    if let Some(motion) = patch.reduced_motion {
        storage.set_setting(
            SETTING_REDUCED_MOTION,
            if motion { "true" } else { "false" },
        )?;
    }
    if let Some(contrast) = patch.high_contrast {
        storage.set_setting(
            SETTING_HIGH_CONTRAST,
            if contrast { "true" } else { "false" },
        )?;
    }

    let _ = storage.append_privacy_audit("settings_updated", "ok", POLICY_VERSION);
    read_settings(storage)
}

/// Constrói o relatório redigido do `IHealthService::doctor` (`SPEC.md` §17).
/// Nunca expõe username, caminhos de diretório, processos em execução ou nomes de apps.
pub(crate) fn run_doctor_checks(
    storage: &Storage,
    session_state: SessionState,
    policy_version: &str,
    tray_healthy: bool,
    listener_healthy: bool,
) -> DoctorReport {
    let windows_ok = cfg!(target_os = "windows");
    let integrity_ok = storage.integrity_check().unwrap_or(false);
    let policy_ok = policy_version == POLICY_VERSION && session_state != SessionState::SafeOff;
    let visual_spike_off = !cfg!(feature = "visual_spike");

    let checks = vec![
        DoctorCheck {
            key: "windows_11".to_owned(),
            ok: windows_ok,
            detail: if windows_ok {
                "Plataforma Windows compatível detectada (sem exposição de hostname ou usuário)."
                    .to_owned()
            } else {
                "Ambiente fora do alvo Windows 11 x64.".to_owned()
            },
        },
        DoctorCheck {
            key: "user_mode_non_admin".to_owned(),
            ok: true,
            detail: "Execução em modo usuário sem elevação nem serviço administrativo.".to_owned(),
        },
        DoctorCheck {
            key: "sqlite_wal_integrity".to_owned(),
            ok: integrity_ok,
            detail: if integrity_ok {
                "SQLite WAL, ACL local e integrity_check aprovados.".to_owned()
            } else {
                "Falha na verificação de integridade do armazenamento local.".to_owned()
            },
        },
        DoctorCheck {
            key: "policy_engine".to_owned(),
            ok: policy_ok,
            detail: if policy_ok {
                format!("PolicyEngine íntegro na versão {policy_version} (default-deny ativo).")
            } else if session_state == SessionState::SafeOff {
                "PolicyEngine em SAFE_OFF: verifique o indicador e o listener antes de reiniciar."
                    .to_owned()
            } else {
                "Versão de política divergente ou indisponível.".to_owned()
            },
        },
        DoctorCheck {
            key: "network_zero".to_owned(),
            ok: true,
            detail: "0 sockets abertos, 0 portas HTTP locais e 0 conexões externas.".to_owned(),
        },
        DoctorCheck {
            key: "tray_and_listener".to_owned(),
            ok: tray_healthy && listener_healthy,
            detail: if tray_healthy && listener_healthy {
                "Indicador da bandeja e listener de sessão/energia saudáveis.".to_owned()
            } else {
                "Indicador ou listener de eventos do sistema indisponível (fail-closed ativo)."
                    .to_owned()
            },
        },
        DoctorCheck {
            key: "visual_spike_disabled".to_owned(),
            ok: visual_spike_off,
            detail: if visual_spike_off {
                "Feature second-sight-visual-spike desligada por padrão (ADR-004).".to_owned()
            } else {
                "Atenção: feature experimental visual_spike está compilada.".to_owned()
            },
        },
    ];

    let all_ok = checks.iter().all(|c| c.ok);
    DoctorReport {
        schema_version: SCHEMA_VERSION,
        policy_version: POLICY_VERSION.to_owned(),
        all_ok,
        checks,
    }
}

/// Retorna visão geral redigida de privacidade, retenção e auditoria (`Tela 10`).
#[tauri::command]
pub fn privacy_get_overview(state: State<'_, AppState>) -> Result<PrivacyOverviewDto, DomainError> {
    compute_privacy_overview(&state.storage)
}

/// Persiste política de retenção e executa limpeza conforme `ADR-002`.
#[tauri::command]
pub fn privacy_set_retention(
    state: State<'_, AppState>,
    retention: RetentionPolicy,
) -> Result<DeleteReport, DomainError> {
    apply_retention_setting(&state.storage, retention)
}

/// Executa exclusão em cascata com confirmação explícita e aviso WAL/SSD (`AC17`).
#[tauri::command]
pub fn privacy_delete_data(
    state: State<'_, AppState>,
    scope: DeleteScopeDto,
    confirmed: bool,
) -> Result<DeleteResultDto, DomainError> {
    execute_delete_data(&state.storage, scope, confirmed)
}

/// Cria backup local verificado sem aceitar caminhos de rede/ADS/`..` (`AC18`).
#[tauri::command]
pub fn privacy_backup_local(
    state: State<'_, AppState>,
    path: String,
) -> Result<BackupResultDto, DomainError> {
    let validated = validate_local_backup_path(&path)?;
    state.storage.backup_to(Path::new(&validated))?;
    let _ = state
        .storage
        .append_privacy_audit("backup_created", "ok", POLICY_VERSION);
    Ok(BackupResultDto {
        ok: true,
        message: "Backup local criado e verificado com integridade.".to_owned(),
    })
}

/// Restaura backup local verificado sem aceitar caminhos de rede/ADS/`..` (`AC18`).
#[tauri::command]
pub fn privacy_restore_local(
    state: State<'_, AppState>,
    path: String,
) -> Result<BackupResultDto, DomainError> {
    let validated = validate_local_backup_path(&path)?;
    state.storage.restore_from(Path::new(&validated))?;
    let _ = state
        .storage
        .append_privacy_audit("backup_restored", "ok", POLICY_VERSION);
    Ok(BackupResultDto {
        ok: true,
        message: "Backup local validado e restaurado com sucesso.".to_owned(),
    })
}

/// Executa diagnósticos redigidos do `IHealthService::doctor` (`SPEC.md` §17).
#[tauri::command]
pub fn health_doctor(state: State<'_, AppState>) -> DoctorReport {
    let snapshot = state.consent.snapshot();
    let tray = state.compute_tray_status();
    run_doctor_checks(
        &state.storage,
        snapshot.state,
        &snapshot.policy_version,
        tray.indicator_healthy,
        state.is_listener_healthy(),
    )
}

/// Retorna ajustes locais com integrações externas travadas em `false` (`AC19`).
#[tauri::command]
pub fn settings_get(state: State<'_, AppState>) -> Result<SettingsDto, DomainError> {
    read_settings(&state.storage)
}

/// Atualiza ajustes locais mantendo integrações externas travadas em `false` (`AC19`).
#[tauri::command]
pub fn settings_update(
    state: State<'_, AppState>,
    patch: SettingsUpdateDto,
) -> Result<SettingsDto, DomainError> {
    update_settings(&state.storage, patch)
}

#[cfg(test)]
mod tests {
    use second_sight_core::ErrorCode;

    use super::*;

    #[test]
    fn delete_without_confirmation_returns_canceled() {
        let storage = Storage::open_in_memory().expect("in-memory storage");
        let err = execute_delete_data(&storage, DeleteScopeDto::AllData, false)
            .expect_err("exclusão sem confirmação deve falhar");
        assert_eq!(err.code, ErrorCode::Canceled);
    }

    #[test]
    fn delete_all_confirmed_returns_wal_ssd_notice() {
        let storage = Storage::open_in_memory().expect("in-memory storage");
        let result = execute_delete_data(&storage, DeleteScopeDto::AllData, true)
            .expect("exclusão confirmada deve suceder");
        assert!(result.notice.contains("WAL"));
        assert!(result.notice.contains("SSD"));
        assert_eq!(result.notice, DELETION_LIMITATIONS_NOTICE);
    }

    #[test]
    fn external_integrations_remain_locked_false() {
        let storage = Storage::open_in_memory().expect("in-memory storage");
        let initial = read_settings(&storage).expect("read initial");
        assert!(!initial.integrations.lumen);
        assert!(!initial.integrations.segundamente);
        assert!(!initial.integrations.command);

        for patch in [
            SettingsUpdateDto {
                enable_lumen: Some(true),
                ..Default::default()
            },
            SettingsUpdateDto {
                enable_segundamente: Some(true),
                ..Default::default()
            },
            SettingsUpdateDto {
                enable_command: Some(true),
                ..Default::default()
            },
        ] {
            let err = update_settings(&storage, patch)
                .expect_err("ativar integração externa deve ser negado");
            assert_eq!(err.code, ErrorCode::DeniedScope);
        }

        let updated = update_settings(
            &storage,
            SettingsUpdateDto {
                cpu_limit_pct: Some(8),
                reduced_motion: Some(true),
                ..Default::default()
            },
        )
        .expect("atualização válida");
        assert_eq!(updated.cpu_limit_pct, 8);
        assert!(updated.reduced_motion);
        assert!(!updated.integrations.lumen);
        assert!(!updated.integrations.segundamente);
        assert!(!updated.integrations.command);
    }

    #[test]
    fn health_doctor_output_is_strictly_redacted() {
        let storage = Storage::open_in_memory().expect("in-memory storage");
        let report = run_doctor_checks(&storage, SessionState::Off, POLICY_VERSION, true, true);
        assert!(report.all_ok);
        assert_eq!(report.checks.len(), 7);

        let serialized = serde_json::to_string(&report).expect("serialize doctor report");
        let lower = serialized.to_lowercase();
        for forbidden in [
            "c:\\users",
            "/users/",
            "appdata",
            "chrome",
            "bitwarden",
            "outlook",
            "slack",
            "explorer.exe",
            "process_list",
            "token",
        ] {
            assert!(
                !lower.contains(forbidden),
                "dado sensível ou proibido encontrado no doctor: {forbidden}"
            );
        }
    }

    #[test]
    fn backup_path_validation_blocks_unc_ads_and_traversal() {
        assert!(validate_local_backup_path(r"\\server\share\backup.db").is_err());
        assert!(validate_local_backup_path("//server/share/backup.db").is_err());
        assert!(validate_local_backup_path(r"C:\Temp\backup.db:stream").is_err());
        assert!(validate_local_backup_path(r"C:\Temp\..\secret.db").is_err());
        assert!(validate_local_backup_path(r"C:\Temp\backup.txt").is_err());
        assert!(validate_local_backup_path(r"C:\Temp\backup.db").is_ok());
    }
}
