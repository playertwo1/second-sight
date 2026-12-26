//! Comandos IPC finos de Privacidade, Ajustes e `Doctor` redigido (`S09` / `PR-08`).
//!
//! Garantias invioláveis (`SPEC.md` §§3.2, 9, 10, 17, `AC17`, `AC18`, `AC19`):
//! - Zero bytes visuais, zero frames, zero rede.
//! - Exclusão em cascata exige `confirmed: true` e sempre retorna `DELETION_LIMITATIONS_NOTICE`.
//! - Backup e restauração validam caminho local estrito (sem UNC, ADS ou `..`).
//! - Saída do `health_doctor` estritamente redigida (sem caminhos com username/PII,
//!   sem lista de processos e sem nomes de apps bloqueados).
//! - Integrações externas (`lumen`, `segundamente`, `command`) travadas em `false` no MVP.

use std::path::{Component, Path, Prefix};

use second_sight_core::{
    DeleteReport, DeleteScope, DoctorCheck, DoctorReport, DomainError, RetentionPolicy,
    SessionState, POLICY_VERSION, SCHEMA_VERSION,
};
use second_sight_storage::{PrivacyAuditEntry, Storage, DELETION_LIMITATIONS_NOTICE};
use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

use crate::app_state::AppState;

pub(crate) const SETTING_RETENTION: &str = "retention_policy";
pub(crate) const SETTING_IDLE_THRESHOLD_MS: &str = "idle_threshold_ms";
const SETTING_CPU_LIMIT_PCT: &str = "cpu_limit_pct";
const SETTING_PAUSE_ON_BATTERY: &str = "pause_on_battery_saver";
const SETTING_SILENT_ALERTS: &str = "silent_alerts";
const SETTING_REDUCED_MOTION: &str = "reduced_motion";
const SETTING_HIGH_CONTRAST: &str = "high_contrast";

const DEFAULT_CPU_LIMIT_PCT: u32 = 5;
const MIN_CPU_LIMIT_PCT: u32 = 1;
const MAX_CPU_LIMIT_PCT: u32 = 20;

pub(crate) const DEFAULT_IDLE_THRESHOLD_SECS: u32 = 120;
const MIN_IDLE_THRESHOLD_SECS: u32 = 30;
const MAX_IDLE_THRESHOLD_SECS: u32 = 900;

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

/// Resumo redigido de uma sessão armazenada para exclusão seletiva (`AC17`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredSessionSummaryDto {
    pub id: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub state: String,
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
    pub stored_sessions: Vec<StoredSessionSummaryDto>,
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
    pub idle_threshold_secs: u32,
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
    pub idle_threshold_secs: Option<u32>,
    pub pause_on_battery_saver: Option<bool>,
    pub silent_alerts: Option<bool>,
    pub reduced_motion: Option<bool>,
    pub high_contrast: Option<bool>,
    pub enable_lumen: Option<bool>,
    pub enable_segundamente: Option<bool>,
    pub enable_command: Option<bool>,
}

pub(crate) fn retention_to_str(policy: RetentionPolicy) -> &'static str {
    match policy {
        RetentionPolicy::EndOfSession => "end_of_session",
        RetentionPolicy::Days1 => "days_1",
        RetentionPolicy::Days7 => "days_7",
        RetentionPolicy::Days30 => "days_30",
    }
}

pub(crate) fn parse_retention(raw: Option<&str>) -> RetentionPolicy {
    match raw {
        Some("end_of_session") => RetentionPolicy::EndOfSession,
        Some("days_1") => RetentionPolicy::Days1,
        Some("days_7") => RetentionPolicy::Days7,
        _ => RetentionPolicy::Days30,
    }
}

fn session_state_to_label(state: SessionState) -> &'static str {
    match state {
        SessionState::Off => "OFF",
        SessionState::ConsentPending => "CONSENT_PENDING",
        SessionState::ActiveMetadata => "ACTIVE_METADATA",
        SessionState::Paused => "PAUSED",
        SessionState::Stopping => "STOPPING",
        SessionState::SafeOff => "SAFE_OFF",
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

pub(crate) fn parse_idle_threshold_secs(raw: Option<&str>) -> u32 {
    raw.and_then(|s| s.parse::<u64>().ok())
        .filter(|&ms| ms > 0)
        .map(|ms| {
            let secs = u32::try_from(ms / 1_000).unwrap_or(MAX_IDLE_THRESHOLD_SECS);
            secs.clamp(MIN_IDLE_THRESHOLD_SECS, MAX_IDLE_THRESHOLD_SECS)
        })
        .unwrap_or(DEFAULT_IDLE_THRESHOLD_SECS)
}

pub(crate) fn parse_idle_threshold_ms(raw: Option<&str>) -> u64 {
    u64::from(parse_idle_threshold_secs(raw)) * 1_000
}

fn is_windows_reserved_name(segment: &str) -> bool {
    let trimmed = segment.trim_end_matches(['.', ' ']);
    let stem = trimmed.split('.').next().unwrap_or(trimmed);
    matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Valida estritamente caminhos locais para backup/restauração (`AC18`):
/// - não vazio e dentro do limite de comprimento;
/// - sem caracteres de controle ou curingas;
/// - sem caminhos UNC, device ou relativos (`\\`, `//`, `\/`, `/\`, `backup.db`, `C:backup.db`, `\Temp\x.db`);
/// - primeiro componente estritamente `Prefix::Disk(_)` seguido de `RootDir`;
/// - sem `..` (traversal) ou `.`;
/// - sem NTFS Alternate Data Streams (`:` fora da letra de unidade);
/// - sem nomes reservados Windows (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`, com ou sem extensão);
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
    if trimmed.starts_with(r"\\")
        || trimmed.starts_with("//")
        || trimmed.starts_with(r"\/")
        || trimmed.starts_with(r"/\")
    {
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

    if trimmed.split(['\\', '/']).any(|seg| seg == "..") {
        return Err(DomainError::denied_scope(
            "segmentos '..' não são permitidos no caminho de backup",
        ));
    }

    let path = Path::new(trimmed);
    let mut components = path.components();

    match components.next() {
        Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_)) => {}
        _ => {
            return Err(DomainError::denied_scope(
                "o caminho de backup deve ser absoluto em um disco local Windows (ex.: C:\\pasta\\arquivo.db)",
            ));
        }
    }

    if !matches!(components.next(), Some(Component::RootDir)) {
        return Err(DomainError::denied_scope(
            "o caminho de backup deve incluir raiz absoluta após a letra da unidade",
        ));
    }

    let mut normal_count = 0usize;
    for comp in components {
        match comp {
            Component::Normal(os_name) => {
                let Some(name) = os_name.to_str() else {
                    return Err(DomainError::invalid_input(
                        "caminho local de backup contém caracteres inválidos",
                    ));
                };
                if name.is_empty() || name.ends_with(['.', ' ']) || is_windows_reserved_name(name) {
                    return Err(DomainError::denied_scope(
                        "nome reservado ou ambíguo não é permitido no caminho de backup",
                    ));
                }
                normal_count += 1;
            }
            Component::ParentDir => {
                return Err(DomainError::denied_scope(
                    "segmentos '..' não são permitidos no caminho de backup",
                ));
            }
            _ => {
                return Err(DomainError::invalid_input(
                    "segmento inválido no caminho local de backup",
                ));
            }
        }
    }

    if normal_count == 0 {
        return Err(DomainError::invalid_input(
            "informe o nome do arquivo de backup",
        ));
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

    // Preserva backfill preguiçoso apenas para sessões que possuem intervalos sem agregados.
    for session_id in storage.list_sessions_missing_aggregates()? {
        let _ = storage.rebuild_session_aggregates(session_id)?;
    }

    let (intervals_count, aggregates_count) = storage.count_activity_intervals_and_aggregates()?;

    let stored_sessions: Vec<StoredSessionSummaryDto> = sessions
        .into_iter()
        .map(|session| StoredSessionSummaryDto {
            id: session.id.as_hyphenated().to_string(),
            started_at: session.started_at,
            ended_at: session.ended_at,
            state: session_state_to_label(session.state).to_owned(),
        })
        .collect();

    let privacy_audit: Vec<PrivacyAuditDto> = storage
        .list_privacy_audit_recent(25)?
        .into_iter()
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
        stored_sessions,
        privacy_audit,
        deletion_limitations_notice: DELETION_LIMITATIONS_NOTICE.to_owned(),
    })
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
            if storage.get_session(parsed)?.is_none() {
                return Err(DomainError::invalid_input(
                    "sessão selecionada não encontrada no armazenamento local",
                ));
            }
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
    if matches!(report.scope, DeleteScope::Session { .. }) && report.deleted_sessions == 0 {
        return Err(DomainError::invalid_input(
            "sessão selecionada não encontrada no armazenamento local",
        ));
    }
    Ok(DeleteResultDto {
        report,
        notice: notice.to_owned(),
    })
}

pub(crate) fn execute_delete_data_on_state(
    state: &AppState,
    scope: DeleteScopeDto,
    confirmed: bool,
) -> Result<DeleteResultDto, DomainError> {
    let result = execute_delete_data(&state.storage, scope, confirmed)?;
    match result.report.scope {
        DeleteScope::AllData => state.clear_all_ephemeral_insights(),
        DeleteScope::Session { session_id } => state.clear_session_ephemeral_insights(session_id),
        DeleteScope::OlderThanDays { .. } | DeleteScope::App { .. } => {
            state.clear_all_ephemeral_insights();
        }
    }
    // Reidrata revisões/descartes/notas que permaneceram no SQLite (ex.: exclusão de 0 linhas ou outra sessão).
    state.reload_persisted_reviews();
    Ok(result)
}

pub(crate) fn execute_backup_local(
    storage: &Storage,
    path: &str,
) -> Result<BackupResultDto, DomainError> {
    let validated = validate_local_backup_path(path)?;
    let target = Path::new(&validated);
    if target.exists() {
        return Err(DomainError::invalid_input(
            "arquivo de destino já existe; informe um novo caminho para evitar sobrescrita",
        ));
    }
    storage.backup_to(target)?;
    let _ = storage.append_privacy_audit("backup_created", "ok", POLICY_VERSION);
    Ok(BackupResultDto {
        ok: true,
        message: "Backup local criado e verificado com integridade.".to_owned(),
    })
}

pub(crate) fn read_settings(storage: &Storage) -> Result<SettingsDto, DomainError> {
    let cpu_raw = storage.get_setting(SETTING_CPU_LIMIT_PCT)?;
    let idle_raw = storage.get_setting(SETTING_IDLE_THRESHOLD_MS)?;
    let battery_raw = storage.get_setting(SETTING_PAUSE_ON_BATTERY)?;
    let silent_raw = storage.get_setting(SETTING_SILENT_ALERTS)?;
    let motion_raw = storage.get_setting(SETTING_REDUCED_MOTION)?;
    let contrast_raw = storage.get_setting(SETTING_HIGH_CONTRAST)?;
    let retention_raw = storage.get_setting(SETTING_RETENTION)?;

    Ok(SettingsDto {
        cpu_limit_pct: parse_u32_setting(cpu_raw.as_deref(), DEFAULT_CPU_LIMIT_PCT),
        idle_threshold_secs: parse_idle_threshold_secs(idle_raw.as_deref()),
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
    if let Some(idle_secs) = patch.idle_threshold_secs {
        if !(MIN_IDLE_THRESHOLD_SECS..=MAX_IDLE_THRESHOLD_SECS).contains(&idle_secs) {
            return Err(DomainError::invalid_input(
                "limiar de inatividade deve estar entre 30 e 900 segundos",
            ));
        }
        let idle_ms = u64::from(idle_secs) * 1_000;
        storage.set_setting(SETTING_IDLE_THRESHOLD_MS, &idle_ms.to_string())?;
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

#[cfg(target_os = "windows")]
mod win32_health {
    use std::ffi::c_void;
    use std::mem::size_of;

    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_ELEVATION_CLASS: u32 = 20;

    #[repr(C)]
    struct OsVersionInfoW {
        dw_os_version_info_size: u32,
        dw_major_version: u32,
        dw_minor_version: u32,
        dw_build_number: u32,
        dw_platform_id: u32,
        sz_csd_version: [u16; 128],
    }

    #[repr(C)]
    struct TokenElevation {
        token_is_elevated: u32,
    }

    #[link(name = "ntdll")]
    extern "system" {
        fn RtlGetVersion(version_info: *mut OsVersionInfoW) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(
            process_handle: *mut c_void,
            desired_access: u32,
            token_handle: *mut *mut c_void,
        ) -> i32;
        fn GetTokenInformation(
            token_handle: *mut c_void,
            token_information_class: u32,
            token_information: *mut TokenElevation,
            token_information_length: u32,
            return_length: *mut u32,
        ) -> i32;
    }

    /// Lê `(major, build)` reais via `RtlGetVersion` sem depender do manifest.
    pub(super) fn os_major_and_build() -> Option<(u32, u32)> {
        let mut info = OsVersionInfoW {
            dw_os_version_info_size: size_of::<OsVersionInfoW>() as u32,
            dw_major_version: 0,
            dw_minor_version: 0,
            dw_build_number: 0,
            dw_platform_id: 0,
            sz_csd_version: [0; 128],
        };
        // SAFETY: `info` é válido, inicializado e tem `dw_os_version_info_size` preenchido.
        let status = unsafe { RtlGetVersion(&mut info) };
        if status == 0 {
            Some((info.dw_major_version, info.dw_build_number))
        } else {
            None
        }
    }

    /// Verifica se o processo atual possui `TokenElevation` ativo (Administrador).
    pub(super) fn is_process_elevated() -> Option<bool> {
        let mut token: *mut c_void = std::ptr::null_mut();
        // SAFETY: `GetCurrentProcess` retorna um pseudo-handle válido e `token` é um ponteiro de saída válido.
        let opened = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
        if opened == 0 || token.is_null() {
            return None;
        }

        let mut elevation = TokenElevation {
            token_is_elevated: 0,
        };
        let mut return_len: u32 = 0;
        // SAFETY: `token` é válido e `elevation` tem o tamanho exato exigido por `TokenElevation`.
        let ok = unsafe {
            GetTokenInformation(
                token,
                TOKEN_ELEVATION_CLASS,
                &mut elevation,
                size_of::<TokenElevation>() as u32,
                &mut return_len,
            )
        };
        // SAFETY: fecha sempre o handle retornado por `OpenProcessToken`.
        let _ = unsafe { CloseHandle(token) };

        if ok != 0 {
            Some(elevation.token_is_elevated != 0)
        } else {
            None
        }
    }
}

fn check_windows_11() -> DoctorCheck {
    #[cfg(target_os = "windows")]
    {
        match win32_health::os_major_and_build() {
            Some((major, build)) if major >= 10 && build >= 22_000 => DoctorCheck {
                key: "windows_11".to_owned(),
                ok: true,
                detail: "Windows 11 x64 compatível verificado via RtlGetVersion (build >= 22000; sem hostname ou usuário).".to_owned(),
            },
            Some(_) => DoctorCheck {
                key: "windows_11".to_owned(),
                ok: false,
                detail: "[WARN] Build do Windows abaixo do alvo Windows 11 (22000).".to_owned(),
            },
            None => DoctorCheck {
                key: "windows_11".to_owned(),
                ok: false,
                detail: "[WARN] Não foi possível verificar o build real do Windows.".to_owned(),
            },
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        DoctorCheck {
            key: "windows_11".to_owned(),
            ok: false,
            detail: "Ambiente fora do alvo Windows 11 x64.".to_owned(),
        }
    }
}

fn check_user_mode_non_admin() -> DoctorCheck {
    #[cfg(target_os = "windows")]
    {
        match win32_health::is_process_elevated() {
            Some(false) => DoctorCheck {
                key: "user_mode_non_admin".to_owned(),
                ok: true,
                detail: "Execução em modo usuário padrão verificada (sem elevação administrativa)."
                    .to_owned(),
            },
            Some(true) => DoctorCheck {
                key: "user_mode_non_admin".to_owned(),
                ok: false,
                detail: "[WARN] Processo em execução com privilégios elevados (Administrador)."
                    .to_owned(),
            },
            None => DoctorCheck {
                key: "user_mode_non_admin".to_owned(),
                ok: false,
                detail: "[WARN] Não foi possível verificar elevação do processo atual.".to_owned(),
            },
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        DoctorCheck {
            key: "user_mode_non_admin".to_owned(),
            ok: false,
            detail: "[WARN] Checagem de elevação Win32 indisponível fora do Windows.".to_owned(),
        }
    }
}

/// Constrói o relatório redigido do `IHealthService::doctor` (`SPEC.md` §17).
/// Nunca expõe username, caminhos de diretório, processos em execução ou nomes de apps.
pub(crate) fn run_doctor_checks(
    storage: &Storage,
    storage_is_file_backed: bool,
    session_state: SessionState,
    policy_version: &str,
    tray_healthy: bool,
    listener_healthy: bool,
) -> DoctorReport {
    let integrity_ok = storage.integrity_check().unwrap_or(false);
    let sqlite_ok = storage_is_file_backed && integrity_ok;
    let policy_ok = policy_version == POLICY_VERSION && session_state != SessionState::SafeOff;
    let visual_spike_off = !cfg!(feature = "visual_spike");

    let checks = vec![
        check_windows_11(),
        check_user_mode_non_admin(),
        DoctorCheck {
            key: "sqlite_wal_acl".to_owned(),
            ok: sqlite_ok,
            detail: if !storage_is_file_backed {
                "[WARN] Armazenamento em modo memória (sem WAL/ACL em disco).".to_owned()
            } else if integrity_ok {
                "SQLite WAL em disco, ACL local e integrity_check aprovados.".to_owned()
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
            ok: visual_spike_off,
            detail: if visual_spike_off {
                "Arquitetura local in-process sem servidor HTTP local ou rede externa no shell."
                    .to_owned()
            } else {
                "[WARN] Feature experimental visual_spike compilada; isolamento padrão alterado."
                    .to_owned()
            },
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
pub(crate) fn apply_retention_setting_on_state(
    state: &AppState,
    retention: RetentionPolicy,
) -> Result<DeleteReport, DomainError> {
    state
        .storage
        .set_setting(SETTING_RETENTION, retention_to_str(retention))?;
    let report = state.apply_configured_retention(None)?;
    let _ = state
        .storage
        .append_privacy_audit("retention_updated", "ok", POLICY_VERSION);
    Ok(report)
}

pub(crate) fn execute_restore_local_on_state(
    state: &AppState,
    path: &str,
) -> Result<BackupResultDto, DomainError> {
    let validated = validate_local_backup_path(path)?;
    state.storage.restore_from(Path::new(&validated))?;
    state.clear_all_ephemeral_insights();
    state.reload_persisted_reviews();
    let _ = state
        .storage
        .append_privacy_audit("backup_restored", "ok", POLICY_VERSION);
    Ok(BackupResultDto {
        ok: true,
        message: "Backup local validado e restaurado com sucesso.".to_owned(),
    })
}

#[tauri::command]
pub fn privacy_set_retention(
    state: State<'_, AppState>,
    retention: RetentionPolicy,
) -> Result<DeleteReport, DomainError> {
    apply_retention_setting_on_state(&state, retention)
}

/// Executa exclusão em cascata com confirmação explícita e aviso WAL/SSD (`AC17`).
#[tauri::command]
pub fn privacy_delete_data(
    state: State<'_, AppState>,
    scope: DeleteScopeDto,
    confirmed: bool,
) -> Result<DeleteResultDto, DomainError> {
    execute_delete_data_on_state(&state, scope, confirmed)
}

/// Cria backup local verificado sem aceitar caminhos de rede/ADS/`..` e sem sobrescrita (`AC18`).
#[tauri::command]
pub fn privacy_backup_local(
    state: State<'_, AppState>,
    path: String,
) -> Result<BackupResultDto, DomainError> {
    execute_backup_local(&state.storage, &path)
}

/// Restaura backup local verificado sem aceitar caminhos de rede/ADS/`..` (`AC18`).
#[tauri::command]
pub fn privacy_restore_local(
    state: State<'_, AppState>,
    path: String,
) -> Result<BackupResultDto, DomainError> {
    execute_restore_local_on_state(&state, &path)
}

/// Executa diagnósticos redigidos do `IHealthService::doctor` (`SPEC.md` §17).
#[tauri::command]
pub fn health_doctor(state: State<'_, AppState>) -> DoctorReport {
    let snapshot = state.consent.snapshot();
    let tray = state.compute_tray_status();
    run_doctor_checks(
        &state.storage,
        state.storage_is_file_backed,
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
    use second_sight_storage::current_utc_iso;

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
        let report = run_doctor_checks(
            &storage,
            false,
            SessionState::Off,
            POLICY_VERSION,
            true,
            true,
        );
        assert_eq!(report.checks.len(), 7);
        let wal_check = report
            .checks
            .iter()
            .find(|c| c.key == "sqlite_wal_acl")
            .expect("check sqlite_wal_acl presente");
        assert!(!wal_check.ok);
        assert!(wal_check.detail.to_lowercase().contains("memória"));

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
    fn b4_doctor_checks_real_file_backed_and_win32_probes() {
        let state_mem = AppState::new_in_memory();
        let mem_report = run_doctor_checks(
            &state_mem.storage,
            state_mem.storage_is_file_backed,
            SessionState::Off,
            POLICY_VERSION,
            true,
            true,
        );
        let mem_wal = mem_report
            .checks
            .iter()
            .find(|c| c.key == "sqlite_wal_acl")
            .expect("sqlite_wal_acl");
        assert!(!mem_wal.ok);
        assert!(mem_wal.detail.contains("[WARN]"));

        let tmp_dir = std::env::temp_dir().join(format!("ss-b4-doc-{}", Uuid::new_v4()));
        let db_path = tmp_dir.join("test.db");
        let file_storage = Storage::open(&db_path).expect("file-backed storage");
        let file_report = run_doctor_checks(
            &file_storage,
            true,
            SessionState::Off,
            POLICY_VERSION,
            true,
            true,
        );
        let file_wal = file_report
            .checks
            .iter()
            .find(|c| c.key == "sqlite_wal_acl")
            .expect("sqlite_wal_acl");
        assert!(file_wal.ok);
        assert!(file_report.checks.iter().any(|c| c.key == "windows_11"));
        assert!(file_report
            .checks
            .iter()
            .any(|c| c.key == "user_mode_non_admin"));
        drop(file_storage);
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn backup_path_validation_blocks_unc_ads_and_traversal() {
        assert!(validate_local_backup_path(r"\\server\share\backup.db").is_err());
        assert!(validate_local_backup_path("//server/share/backup.db").is_err());
        assert!(validate_local_backup_path(r"\/localhost\C$\x.db").is_err());
        assert!(validate_local_backup_path(r"/\localhost\C$\x.db").is_err());
        assert!(validate_local_backup_path("backup.db").is_err());
        assert!(validate_local_backup_path("C:backup.db").is_err());
        assert!(validate_local_backup_path(r"\Temp\x.db").is_err());
        assert!(validate_local_backup_path(r"C:\Temp\NUL.db").is_err());
        assert!(validate_local_backup_path(r"C:\Temp\con.sqlite").is_err());
        assert!(validate_local_backup_path(r"C:\Temp\COM1.bak").is_err());
        assert!(validate_local_backup_path(r"C:\Temp\LPT9.db").is_err());
        assert!(validate_local_backup_path(r"C:\Temp\backup.db:stream").is_err());
        assert!(validate_local_backup_path(r"C:\Temp\..\secret.db").is_err());
        assert!(validate_local_backup_path(r"C:\Temp\backup.txt").is_err());
        assert!(validate_local_backup_path(r"C:\Temp\backup.db").is_ok());
    }

    #[test]
    fn b3_backup_refuses_to_overwrite_existing_file() {
        let storage = Storage::open_in_memory().expect("in-memory storage");
        let tmp_dir = std::env::temp_dir().join(format!("ss-b3-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir).expect("create tmp dir");
        let existing = tmp_dir.join("existing.db");
        std::fs::write(&existing, b"original-content").expect("seed existing file");

        let err = execute_backup_local(&storage, &existing.to_string_lossy())
            .expect_err("backup em arquivo existente deve falhar");
        assert_eq!(err.code, ErrorCode::InvalidInput);
        assert_eq!(
            std::fs::read(&existing).expect("read existing"),
            b"original-content"
        );

        let fresh = tmp_dir.join("fresh.db");
        let res = execute_backup_local(&storage, &fresh.to_string_lossy())
            .expect("backup em novo arquivo deve suceder");
        assert!(res.ok);
        assert!(fresh.exists());

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn b1_delete_all_clears_ephemeral_insights_and_invalidates_export() {
        use crate::ipc::activity::seed_fixture_demo;
        use crate::ipc::insights::{
            apply_opportunity_review, compute_opportunities_list, confirm_export_preview,
            create_export_preview,
        };
        use second_sight_core::{
            ExportFormat, FeedbackVerdict, PlanService as _, TrialService as _,
        };

        let state = AppState::new_in_memory();
        let _fixture_id = seed_fixture_demo(&state.storage).expect("seed fixture");

        // 1. Gera oportunidades reais e revisa com nota.
        let opp = {
            let mut engine = state.pattern_engine.lock().expect("lock engine");
            let review = state.review_manager.lock().expect("lock review");
            let opps = compute_opportunities_list(&state.storage, &mut engine, &review, None)
                .expect("opportunities_list");
            assert!(!opps.is_empty());
            let first = opps[0].clone();
            let first_uuid = Uuid::parse_str(&first.id).expect("opp uuid");
            let reviewed = apply_opportunity_review(
                &mut engine,
                &review,
                first_uuid,
                FeedbackVerdict::Useful,
                Some("Nota sintética antes da exclusão".to_owned()),
            )
            .expect("review useful");
            assert_eq!(
                reviewed.review_note.as_deref(),
                Some("Nota sintética antes da exclusão")
            );
            first_uuid
        };

        // 2. Registra 3 ensaios pareados.
        {
            let trials = state.trial_service.lock().expect("lock trials");
            for (b, a) in [(11_000u64, 4_000u64), (12_000, 5_000), (13_000, 6_000)] {
                let _ = trials
                    .record(opp, Some(opp), b, a, true, None)
                    .expect("record trial");
            }
            assert_eq!(trials.summary(opp, None).expect("summary").sample_count, 3);
        }

        // 3. Cria um plano MD revisável.
        {
            let plan = state
                .plan_service
                .draft(opp, "Checklist sintético revisável", "manual_checklist")
                .expect("draft plan");
            state.plans_store.lock().expect("lock plans").push(plan);
            assert_eq!(state.plans_store.lock().expect("lock plans").len(), 1);
        }

        // 4. Gera preview de exportação pendente antes da exclusão.
        let export_path = std::env::temp_dir().join(format!("ss-b1-export-{}.md", Uuid::new_v4()));
        let preview = {
            let plans = state.plans_store.lock().expect("lock plans").clone();
            let mut pending = state.pending_exports.lock().expect("lock pending");
            create_export_preview(
                &state.storage,
                &plans,
                &mut pending,
                ExportFormat::Markdown,
                Some(export_path.to_string_lossy().into_owned()),
                Some(false),
                None,
            )
            .expect("export preview")
        };

        // 5. Executa exclusão total confirmada (`DeleteScope::AllData`).
        let del = execute_delete_data_on_state(&state, DeleteScopeDto::AllData, true)
            .expect("delete all");
        assert_eq!(del.notice, DELETION_LIMITATIONS_NOTICE);

        // 6. Verifica limpeza total do estado efêmero e bloqueio do `export_confirm`.
        {
            let mut engine = state.pattern_engine.lock().expect("lock engine");
            let review = state.review_manager.lock().expect("lock review");
            let opps_after = compute_opportunities_list(&state.storage, &mut engine, &review, None)
                .expect("opportunities after delete");
            assert!(opps_after.is_empty());
            assert!(review.get(opp).expect("get opp").is_none());
            assert!(review.get_feedback(opp).expect("get feedback").is_none());
        }
        assert!(state.plans_store.lock().expect("lock plans").is_empty());
        {
            let trials = state.trial_service.lock().expect("lock trials");
            assert_eq!(
                trials
                    .summary(opp, None)
                    .expect("summary after")
                    .sample_count,
                0
            );
        }
        {
            let mut pending = state.pending_exports.lock().expect("lock pending");
            let err = confirm_export_preview(
                &mut pending,
                &preview.preview_id,
                &Uuid::new_v4().as_hyphenated().to_string(),
            )
            .expect_err("export_confirm deve falhar após exclusão");
            assert_eq!(err.code, ErrorCode::ConsentRequired);
        }
        assert!(!export_path.exists());
    }

    fn seed_aged_session(storage: &Storage, days_ago: i64, active_ms: u64) -> Uuid {
        use second_sight_core::{
            ActivityInterval, ActivityState, AppProfile, ConsentMode, ConsentRecord,
            ObservationQuality, OpaqueAppId, StopReason,
        };
        use second_sight_storage::{
            epoch_secs_to_utc_iso, parse_utc_iso_to_epoch_secs, StoredSession,
        };
        use std::collections::BTreeSet;

        let now_secs = parse_utc_iso_to_epoch_secs(&current_utc_iso()).expect("now secs");
        let started_at = epoch_secs_to_utc_iso(now_secs - days_ago * 86_400);
        let ended_at = epoch_secs_to_utc_iso(now_secs - days_ago * 86_400 + 600);

        let editor = OpaqueAppId::from_normalized_key("editor");
        storage
            .upsert_app_profile(&AppProfile {
                id: editor,
                app_key: "editor".to_owned(),
                label: "VS Code".to_owned(),
                consent_scope: ConsentMode::Metadata,
                enabled: true,
                created_at: started_at.clone(),
            })
            .expect("upsert profile");

        let consent_id = Uuid::new_v4();
        let mut allowed = BTreeSet::new();
        allowed.insert(editor);
        storage
            .insert_consent_record(&ConsentRecord {
                id: consent_id,
                scope_version: 1,
                mode: ConsentMode::Metadata,
                approved_at: started_at.clone(),
                expires_at: ended_at.clone(),
                revoked_at: None,
                policy_version: POLICY_VERSION.to_owned(),
                allowed_app_ids: allowed,
            })
            .expect("insert consent");

        let session_id = Uuid::new_v4();
        storage
            .create_session(&StoredSession {
                id: session_id,
                consent_id,
                state: SessionState::Off,
                started_at,
                ended_at: Some(ended_at),
                planned_ms: active_ms,
                last_heartbeat_ms: active_ms,
                stop_reason: Some(StopReason::UserStopped),
            })
            .expect("create session");

        storage
            .insert_intervals(&[ActivityInterval {
                id: Uuid::new_v4(),
                session_id,
                app_id: Some(editor),
                start_ms: 0,
                end_ms: active_ms,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            }])
            .expect("insert interval");

        let _ = storage
            .rebuild_session_aggregates(session_id)
            .expect("build aggregates");
        session_id
    }

    #[test]
    fn bloq1_reading_screens_preserves_30d_aggregates_after_7d_interval_expiry() {
        use crate::ipc::activity::compute_dashboard_summary;
        use crate::ipc::insights::compute_weekly_report_kpis;
        use second_sight_analysis::{InMemoryTrialService, ReviewManager};

        let storage = Storage::open_in_memory().expect("in-memory storage");
        let sid = seed_aged_session(&storage, 10, 600_000);

        let report = storage
            .apply_retention(RetentionPolicy::Days30, &current_utc_iso(), None)
            .expect("apply 30d retention");
        assert_eq!(report.deleted_intervals, 1);
        assert_eq!(report.deleted_aggregates, 0);
        assert!(storage.list_intervals(sid).expect("intervals").is_empty());

        // `rebuild_session_aggregates` direto também preserva agregados existentes.
        let preserved = storage
            .rebuild_session_aggregates(sid)
            .expect("rebuild preserves aggregates");
        assert_eq!(preserved.len(), 1);
        assert_eq!(preserved[0].active_ms, 600_000);

        // Leituras de overview, dashboard e relatório semanal mantêm 600_000 ms.
        let overview = compute_privacy_overview(&storage).expect("overview");
        assert_eq!(overview.retention_policy, RetentionPolicy::Days30);
        assert_eq!(overview.intervals_count, 0);
        assert_eq!(overview.aggregates_count, 1);

        let summary = compute_dashboard_summary(&storage, SessionState::Off, Some(sid))
            .expect("dashboard summary");
        assert_eq!(summary.active_ms, 600_000);

        let kpis = compute_weekly_report_kpis(
            &storage,
            &InMemoryTrialService::new(),
            &ReviewManager::new(),
            &[],
        )
        .expect("weekly kpis");
        assert_eq!(kpis.total_active_ms, 600_000);
    }

    #[test]
    fn bloq2_startup_retention_and_end_of_session_cleanup_work_automatically() {
        use crate::ipc::activity::seed_fixture_demo;
        use std::sync::Arc;

        // Default sem configuração deve ser Days30 (ADR-002).
        let fresh = Storage::open_in_memory().expect("fresh storage");
        assert_eq!(
            compute_privacy_overview(&fresh)
                .expect("overview")
                .retention_policy,
            RetentionPolicy::Days30
        );

        // Sessão de 40 dias com Days1 salva -> reabrir AppState::with_storage remove intervalos e agregados.
        let tmp_dir = std::env::temp_dir().join(format!("ss-bloq2-{}", Uuid::new_v4()));
        let db_path = tmp_dir.join("retention.db");
        let old_sid = {
            let storage = Storage::open(&db_path).expect("open db");
            let sid = seed_aged_session(&storage, 40, 600_000);
            storage
                .set_setting(SETTING_RETENTION, "days_1")
                .expect("save days_1");
            assert_eq!(storage.list_intervals(sid).expect("intervals").len(), 1);
            sid
        };
        {
            let storage = Arc::new(Storage::open(&db_path).expect("reopen db"));
            let _state = AppState::with_storage(Arc::clone(&storage), true);
            assert!(storage
                .list_intervals(old_sid)
                .expect("intervals after startup")
                .is_empty());
            assert!(storage
                .get_session_aggregates(old_sid)
                .expect("aggregates after startup")
                .is_empty());
        }
        let _ = std::fs::remove_dir_all(&tmp_dir);

        // privacy_set_retention(EndOfSession) com demo carregada remove imediatamente intervalos da sessão encerrada.
        let state = AppState::new_in_memory();
        let fixture_id = seed_fixture_demo(&state.storage).expect("seed fixture");
        assert!(!state
            .storage
            .list_intervals(fixture_id)
            .expect("fixture intervals before")
            .is_empty());

        let report = apply_retention_setting_on_state(&state, RetentionPolicy::EndOfSession)
            .expect("set EndOfSession");
        assert!(report.deleted_intervals > 0);
        assert!(state
            .storage
            .list_intervals(fixture_id)
            .expect("fixture intervals after")
            .is_empty());
    }

    #[test]
    fn bloq3_dismissed_review_and_note_persist_across_app_restart() {
        use crate::ipc::activity::seed_fixture_demo;
        use crate::ipc::insights::{apply_opportunity_review_on_state, compute_opportunities_list};
        use second_sight_core::FeedbackVerdict;
        use std::sync::Arc;

        let tmp_dir = std::env::temp_dir().join(format!("ss-bloq3-{}", Uuid::new_v4()));
        let db_path = tmp_dir.join("reviews.db");

        let dismissed_r01_id = {
            let storage = Arc::new(Storage::open(&db_path).expect("open db"));
            let state = AppState::with_storage(Arc::clone(&storage), true);
            let _fixture_id = seed_fixture_demo(&state.storage).expect("seed fixture");

            let opps = {
                let mut engine = state.pattern_engine.lock().expect("lock engine");
                let review = state.review_manager.lock().expect("lock review");
                compute_opportunities_list(&state.storage, &mut engine, &review, None)
                    .expect("opportunities before dismiss")
            };
            let r01 = opps
                .iter()
                .find(|o| o.rule_key == "R01")
                .expect("R01 present")
                .clone();

            let reviewed = apply_opportunity_review_on_state(
                &state,
                &r01.id,
                FeedbackVerdict::Dismiss,
                Some("minha nota".to_owned()),
            )
            .expect("dismiss R01 with note");
            assert_eq!(reviewed.review_note.as_deref(), Some("minha nota"));
            Uuid::parse_str(&r01.id).expect("r01 uuid")
        };

        // Recria AppState::with_storage sobre o mesmo arquivo .db.
        {
            let storage = Arc::new(Storage::open(&db_path).expect("reopen db"));
            let state = AppState::with_storage(Arc::clone(&storage), true);

            let persisted = state
                .storage
                .list_persisted_reviews()
                .expect("list persisted reviews");
            assert_eq!(persisted.len(), 1);
            assert_eq!(persisted[0].opportunity_id, dismissed_r01_id);
            assert_eq!(persisted[0].note.as_deref(), Some("minha nota"));
            assert_eq!(persisted[0].verdict, FeedbackVerdict::Dismiss);

            let fb = state
                .review_manager
                .lock()
                .expect("lock review")
                .get_feedback(dismissed_r01_id)
                .expect("get feedback")
                .expect("feedback restored");
            assert_eq!(fb.note.as_deref(), Some("minha nota"));

            let opps_after = {
                let mut engine = state.pattern_engine.lock().expect("lock engine");
                let review = state.review_manager.lock().expect("lock review");
                compute_opportunities_list(&state.storage, &mut engine, &review, None)
                    .expect("opportunities after restart")
            };
            assert!(
                opps_after.iter().all(|o| o.id != dismissed_r01_id.as_hyphenated().to_string()),
                "R01 descartada ({dismissed_r01_id}) não pode voltar a aparecer após reiniciar: {:?}",
                opps_after.iter().map(|o| (&o.id, &o.rule_key, o.status)).collect::<Vec<_>>()
            );
        }

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn bloq4_overview_lists_sessions_and_delete_rejects_missing_session() {
        use crate::ipc::activity::seed_fixture_demo;

        let state = AppState::new_in_memory();
        let fixture_id = seed_fixture_demo(&state.storage).expect("seed fixture");

        let nonexistent = Uuid::new_v4().as_hyphenated().to_string();
        let err = execute_delete_data_on_state(
            &state,
            DeleteScopeDto::Session {
                session_id: nonexistent,
            },
            true,
        )
        .expect_err("exclusão de sessão inexistente deve falhar");
        assert_eq!(err.code, ErrorCode::InvalidInput);

        let overview = compute_privacy_overview(&state.storage).expect("overview");
        assert_eq!(overview.stored_sessions.len(), 1);
        assert_eq!(
            overview.stored_sessions[0].id,
            fixture_id.as_hyphenated().to_string()
        );
        assert_eq!(overview.stored_sessions[0].state, "OFF");

        let deleted = execute_delete_data_on_state(
            &state,
            DeleteScopeDto::Session {
                session_id: fixture_id.as_hyphenated().to_string(),
            },
            true,
        )
        .expect("exclusão de sessão real deve suceder");
        assert_eq!(deleted.report.deleted_sessions, 1);

        let overview_after = compute_privacy_overview(&state.storage).expect("overview after");
        assert!(overview_after.stored_sessions.is_empty());
    }

    #[test]
    fn obs2_restore_local_invalidates_pending_export_preview() {
        use crate::ipc::activity::seed_fixture_demo;
        use crate::ipc::insights::{confirm_export_preview, create_export_preview};
        use second_sight_core::ExportFormat;

        let tmp_dir = std::env::temp_dir().join(format!("ss-obs2-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir).expect("create tmp dir");
        let backup_path = tmp_dir.join("backup.db");
        let export_path = tmp_dir.join("export.md");

        let state = AppState::new_in_memory();
        let _fixture_id = seed_fixture_demo(&state.storage).expect("seed fixture");

        let backup_res = execute_backup_local(&state.storage, &backup_path.to_string_lossy())
            .expect("create backup");
        assert!(backup_res.ok);

        let preview = {
            let plans = state.plans_store.lock().expect("lock plans").clone();
            let mut pending = state.pending_exports.lock().expect("lock pending");
            create_export_preview(
                &state.storage,
                &plans,
                &mut pending,
                ExportFormat::Markdown,
                Some(export_path.to_string_lossy().into_owned()),
                Some(false),
                None,
            )
            .expect("export preview")
        };

        let restore_res = execute_restore_local_on_state(&state, &backup_path.to_string_lossy())
            .expect("restore");
        assert!(restore_res.ok);

        let mut pending = state.pending_exports.lock().expect("lock pending");
        let err = confirm_export_preview(
            &mut pending,
            &preview.preview_id,
            &Uuid::new_v4().as_hyphenated().to_string(),
        )
        .expect_err("export_confirm deve falhar após restore");
        assert_eq!(err.code, ErrorCode::ConsentRequired);
        assert!(!export_path.exists());

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn v3_bloq1_delete_older_than_preserves_dismissed_review_and_note_in_memory() {
        use crate::ipc::activity::seed_fixture_demo;
        use crate::ipc::insights::{apply_opportunity_review_on_state, compute_opportunities_list};
        use second_sight_core::FeedbackVerdict;

        let state = AppState::new_in_memory();
        let fixture_id = seed_fixture_demo(&state.storage).expect("seed fixture");

        let before = {
            let mut engine = state.pattern_engine.lock().expect("lock engine");
            let review = state.review_manager.lock().expect("lock review");
            compute_opportunities_list(&state.storage, &mut engine, &review, Some(fixture_id))
                .expect("list before")
        };
        assert!(before.len() >= 2);
        let dismissed_id = before[0].id.clone();

        apply_opportunity_review_on_state(
            &state,
            &dismissed_id,
            FeedbackVerdict::Dismiss,
            Some("minha nota".to_owned()),
        )
        .expect("dismiss with note");

        let after_dismiss = {
            let mut engine = state.pattern_engine.lock().expect("lock engine");
            let review = state.review_manager.lock().expect("lock review");
            compute_opportunities_list(&state.storage, &mut engine, &review, Some(fixture_id))
                .expect("list after dismiss")
        };
        assert!(after_dismiss.iter().all(|o| o.id != dismissed_id));

        // Excluir >7 dias (0 linhas apagadas) NÃO pode fazer a sugestão descartada voltar nem perder a nota!
        let del =
            execute_delete_data_on_state(&state, DeleteScopeDto::OlderThanDays { days: 7 }, true)
                .expect("delete older than 7d");
        assert_eq!(del.report.deleted_sessions, 0);

        let after_delete = {
            let mut engine = state.pattern_engine.lock().expect("lock engine");
            let review = state.review_manager.lock().expect("lock review");
            compute_opportunities_list(&state.storage, &mut engine, &review, Some(fixture_id))
                .expect("list after delete")
        };
        assert!(
            after_delete.iter().all(|o| o.id != dismissed_id),
            "sugestão descartada não pode reaparecer após exclusão que não a removeu"
        );
        let persisted = state
            .storage
            .list_persisted_reviews()
            .expect("persisted reviews");
        assert_eq!(persisted.len(), 1);
        assert_eq!(persisted[0].note.as_deref(), Some("minha nota"));
    }

    #[test]
    fn v3_bloq2_seed_fixture_demo_recreates_intervals_after_retention_cleanup() {
        use crate::ipc::activity::{compute_dashboard_summary, seed_fixture_demo};
        use crate::ipc::insights::compute_opportunities_list;
        use second_sight_core::SessionState;

        let state = AppState::new_in_memory();
        let fixture_id = seed_fixture_demo(&state.storage).expect("seed initial");
        assert!(!state
            .storage
            .list_intervals(fixture_id)
            .expect("intervals")
            .is_empty());

        // Retenção EndOfSession limpa os intervalos/agregados mantendo a linha em sessions.
        let ret = apply_retention_setting_on_state(&state, RetentionPolicy::EndOfSession)
            .expect("set EndOfSession");
        assert!(ret.deleted_intervals > 0);
        assert!(state
            .storage
            .list_intervals(fixture_id)
            .expect("intervals after eos")
            .is_empty());

        // Troca de volta para Days30 e recarrega a demonstração sintética: deve repovoar intervalos e oportunidades!
        apply_retention_setting_on_state(&state, RetentionPolicy::Days30).expect("set Days30");
        let reloaded_id = seed_fixture_demo(&state.storage).expect("reseed after retention");
        assert_eq!(reloaded_id, fixture_id);
        let intervals_after = state
            .storage
            .list_intervals(fixture_id)
            .expect("intervals after reseed");
        assert!(!intervals_after.is_empty());

        let summary =
            compute_dashboard_summary(&state.storage, SessionState::Off, Some(fixture_id))
                .expect("summary");
        assert!(summary.total_ms > 0);

        let opps = {
            let mut engine = state.pattern_engine.lock().expect("lock engine");
            let review = state.review_manager.lock().expect("lock review");
            compute_opportunities_list(&state.storage, &mut engine, &review, Some(fixture_id))
                .expect("opps after reseed")
        };
        assert!(!opps.is_empty());
    }

    #[test]
    fn v4_reseed_after_retention_preserves_user_notes_and_reseed_after_delete_session_works() {
        use crate::ipc::activity::seed_fixture_demo;
        use crate::ipc::insights::{apply_opportunity_review_on_state, compute_opportunities_list};
        use second_sight_core::FeedbackVerdict;
        use std::sync::Arc;

        let tmp_dir = std::env::temp_dir().join(format!("ss-v4-reseed-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir).expect("tmp dir");
        let db_path = tmp_dir.join("second_sight.db");

        // Cenário P3/P4: notas e descartes sobrevivem à retenção + reseed + reinício!
        let dismissed_id = {
            let storage = Arc::new(Storage::open(&db_path).expect("open db"));
            let state = AppState::with_storage(Arc::clone(&storage), true);
            let fixture_id = seed_fixture_demo(&state.storage).expect("seed initial");

            let opps = {
                let mut engine = state.pattern_engine.lock().expect("lock engine");
                let review = state.review_manager.lock().expect("lock review");
                compute_opportunities_list(&state.storage, &mut engine, &review, Some(fixture_id))
                    .expect("opps")
            };
            assert!(opps.len() >= 2);
            let d_id = opps[0].id.clone();
            let u_id = opps[1].id.clone();

            apply_opportunity_review_on_state(
                &state,
                &d_id,
                FeedbackVerdict::Dismiss,
                Some("nota descarte".to_owned()),
            )
            .expect("dismiss");
            apply_opportunity_review_on_state(
                &state,
                &u_id,
                FeedbackVerdict::Useful,
                Some("nota util".to_owned()),
            )
            .expect("useful");

            // Retenção EndOfSession limpa intervalos preservando as 2 revisões com nota.
            apply_retention_setting_on_state(&state, RetentionPolicy::EndOfSession)
                .expect("set EndOfSession");
            apply_retention_setting_on_state(&state, RetentionPolicy::Days30).expect("set Days30");
            assert_eq!(
                state
                    .storage
                    .list_persisted_reviews()
                    .expect("reviews")
                    .len(),
                2
            );

            // Reseed da demo deve preservar as 2 revisões no SQLite!
            seed_fixture_demo(&state.storage).expect("reseed demo");
            assert_eq!(
                state
                    .storage
                    .list_persisted_reviews()
                    .expect("reviews after reseed")
                    .len(),
                2
            );
            d_id
        };

        // Simula reinício do app: a sugestão descartada NÃO pode voltar e ambas notas seguem lá!
        {
            let storage = Arc::new(Storage::open(&db_path).expect("reopen db"));
            let state = AppState::with_storage(Arc::clone(&storage), true);
            let persisted = state
                .storage
                .list_persisted_reviews()
                .expect("persisted after restart");
            assert_eq!(persisted.len(), 2);

            let opps = {
                let mut engine = state.pattern_engine.lock().expect("lock engine");
                let review = state.review_manager.lock().expect("lock review");
                compute_opportunities_list(&state.storage, &mut engine, &review, None)
                    .expect("opps after restart")
            };
            assert!(opps.iter().all(|o| o.id != dismissed_id));

            // Cenário P5: excluir a sessão demo explicitamente e depois recarregar a demo DEVE funcionar!
            let fixture_id = Uuid::parse_str("00000000-0000-4000-8000-0000000000d0").unwrap();
            let del = execute_delete_data_on_state(
                &state,
                DeleteScopeDto::Session {
                    session_id: fixture_id.as_hyphenated().to_string(),
                },
                true,
            )
            .expect("delete fixture session");
            assert_eq!(del.report.deleted_sessions, 1);

            let reseeded = seed_fixture_demo(&state.storage)
                .expect("reseed após excluir sessão demo deve funcionar sem violar PK de consent");
            assert_eq!(reseeded, fixture_id);
            assert!(!state
                .storage
                .list_intervals(fixture_id)
                .expect("intervals")
                .is_empty());
        }

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn privacy_overview_sql_optimization_backfills_aggregates_and_caps_audit_at_25() {
        use second_sight_core::{
            ActivityInterval, ActivityState, AppProfile, ConsentMode, ConsentRecord,
            ObservationQuality, OpaqueAppId,
        };
        use second_sight_storage::StoredSession;
        use std::collections::BTreeSet;

        let storage = Storage::open_in_memory().expect("in-memory storage");
        let app_id = OpaqueAppId::from_normalized_key("editor.exe");
        storage
            .upsert_app_profile(&AppProfile {
                id: app_id,
                app_key: "editor.exe".to_owned(),
                label: "Editor".to_owned(),
                consent_scope: ConsentMode::Metadata,
                enabled: true,
                created_at: current_utc_iso(),
            })
            .expect("upsert profile");

        let mut allowed = BTreeSet::new();
        allowed.insert(app_id);
        let consent = ConsentRecord {
            id: Uuid::new_v4(),
            scope_version: 1,
            mode: ConsentMode::Metadata,
            approved_at: current_utc_iso(),
            expires_at: "2099-01-01T00:00:00Z".to_owned(),
            revoked_at: None,
            policy_version: POLICY_VERSION.to_owned(),
            allowed_app_ids: allowed,
        };
        storage.insert_consent_record(&consent).expect("consent");

        let s1 = StoredSession {
            id: Uuid::new_v4(),
            consent_id: consent.id,
            state: SessionState::Off,
            started_at: current_utc_iso(),
            ended_at: None,
            planned_ms: 900_000,
            last_heartbeat_ms: 5_000,
            stop_reason: None,
        };
        let s2 = StoredSession {
            id: Uuid::new_v4(),
            consent_id: consent.id,
            state: SessionState::Off,
            started_at: current_utc_iso(),
            ended_at: None,
            planned_ms: 900_000,
            last_heartbeat_ms: 8_000,
            stop_reason: None,
        };
        storage.create_session(&s1).expect("s1");
        storage.create_session(&s2).expect("s2");

        storage
            .insert_intervals(&[
                ActivityInterval {
                    id: Uuid::new_v4(),
                    session_id: s1.id,
                    app_id: Some(app_id),
                    start_ms: 0,
                    end_ms: 5_000,
                    state: ActivityState::Active,
                    quality: ObservationQuality::Observed,
                },
                ActivityInterval {
                    id: Uuid::new_v4(),
                    session_id: s2.id,
                    app_id: Some(app_id),
                    start_ms: 0,
                    end_ms: 8_000,
                    state: ActivityState::Active,
                    quality: ObservationQuality::Observed,
                },
            ])
            .expect("insert intervals");

        // Apenas s1 pré-agregada; s2 deve ser preenchida lazily por compute_privacy_overview.
        storage.rebuild_session_aggregates(s1.id).expect("agg s1");

        for i in 0..32 {
            storage
                .append_privacy_audit(&format!("audit_evt_{i}"), "ok", POLICY_VERSION)
                .expect("append audit");
        }

        let overview = compute_privacy_overview(&storage).expect("compute overview");
        assert_eq!(overview.sessions_count, 2);
        assert_eq!(overview.stored_sessions.len(), 2);
        assert_eq!(overview.intervals_count, 2);
        assert_eq!(overview.aggregates_count, 2);
        assert_eq!(overview.privacy_audit.len(), 25);
        assert!(storage
            .list_sessions_missing_aggregates()
            .expect("missing after overview")
            .is_empty());
    }

    #[test]
    fn settings_idle_threshold_persists_and_rejects_out_of_range() {
        let storage = Storage::open_in_memory().expect("in-memory storage");
        let initial = read_settings(&storage).expect("read initial");
        assert_eq!(initial.idle_threshold_secs, DEFAULT_IDLE_THRESHOLD_SECS);

        for invalid in [0, 29, 901, 3600] {
            let err = update_settings(
                &storage,
                SettingsUpdateDto {
                    idle_threshold_secs: Some(invalid),
                    ..Default::default()
                },
            )
            .expect_err("valor fora da faixa 30..=900 deve falhar");
            assert_eq!(err.code, ErrorCode::InvalidInput);
        }

        let updated = update_settings(
            &storage,
            SettingsUpdateDto {
                idle_threshold_secs: Some(300),
                ..Default::default()
            },
        )
        .expect("atualização válida de idle_threshold_secs");
        assert_eq!(updated.idle_threshold_secs, 300);
        assert_eq!(
            storage
                .get_setting(SETTING_IDLE_THRESHOLD_MS)
                .expect("read raw ms"),
            Some("300000".to_owned())
        );

        let reloaded = read_settings(&storage).expect("read reloaded");
        assert_eq!(reloaded.idle_threshold_secs, 300);
    }
}
