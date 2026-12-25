//! Serviço de exportação manual com preview, TTL, consumo único e SHA-256
//! (`AC16`, `AC19`).

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use second_sight_core::{
    sha256_hex, DomainError, ExportFormat, ExportPreview, ExportReceipt, ExportSelection,
    ExportService as CoreExportService, MonotonicClock, SystemMonotonicClock,
};
use uuid::Uuid;

use crate::filter::{
    is_blocked_app_key, reject_if_forbidden, reject_if_url_or_path, validate_destination,
};
use crate::format::{render_payload, ExportRecord, ExportablePlan, ExportableSession};

/// Gera timestamp UTC ISO 8601 (`YYYY-MM-DDTHH:MM:SSZ`) sem dependências externas.
#[must_use]
pub fn current_utc_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let secs_of_day = secs.rem_euclid(86_400);
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    // Algoritmo civil_from_days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// TTL padrão de um preview de exportação em milissegundos (5 minutos).
pub const DEFAULT_EXPORT_PREVIEW_TTL_MS: u64 = 5 * 60_000;

/// Repositório em memória dos registros elegíveis para exportação.
#[derive(Debug, Default, Clone)]
pub struct ExportDataStore {
    sessions: Vec<ExportableSession>,
    plans: Vec<ExportablePlan>,
    raw_app_labels_by_session: HashMap<Uuid, Vec<String>>,
}

impl ExportDataStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adiciona uma sessão agregada exportável.
    pub fn add_session(&mut self, session: ExportableSession) {
        self.sessions.push(session);
    }

    /// Adiciona uma sessão juntamente com rótulos brutos de apps para validar
    /// que apps bloqueados nunca vazam no payload exportado.
    pub fn add_session_with_raw_apps(
        &mut self,
        session: ExportableSession,
        raw_app_keys: Vec<String>,
    ) {
        self.raw_app_labels_by_session
            .insert(session.session_id, raw_app_keys);
        self.sessions.push(session);
    }

    /// Adiciona um plano Markdown revisável exportável.
    pub fn add_plan(&mut self, plan: ExportablePlan) {
        self.plans.push(plan);
    }

    fn select_records(
        &self,
        selection: &ExportSelection,
    ) -> Result<Vec<ExportRecord>, DomainError> {
        let mut records = Vec::new();
        match selection {
            ExportSelection::Sessions(ids) => {
                if ids.is_empty() {
                    return Err(DomainError::invalid_input(
                        "seleção de sessões para exportação está vazia",
                    ));
                }
                for id in ids {
                    let Some(s) = self.sessions.iter().find(|s| s.session_id == *id) else {
                        return Err(DomainError::invalid_input(
                            "sessão solicitada para exportação não encontrada",
                        ));
                    };
                    self.validate_session(s)?;
                    records.push(ExportRecord::Session(s.clone()));
                }
            }
            ExportSelection::Plans(ids) => {
                if ids.is_empty() {
                    return Err(DomainError::invalid_input(
                        "seleção de planos para exportação está vazia",
                    ));
                }
                for id in ids {
                    let Some(p) = self.plans.iter().find(|p| p.plan_id == *id) else {
                        return Err(DomainError::invalid_input(
                            "plano solicitado para exportação não encontrado",
                        ));
                    };
                    Self::validate_plan(p)?;
                    records.push(ExportRecord::Plan(p.clone()));
                }
            }
            ExportSelection::ReportRange { from_utc, to_utc } => {
                if from_utc.trim().is_empty() || to_utc.trim().is_empty() || from_utc > to_utc {
                    return Err(DomainError::invalid_input(
                        "intervalo de datas inválido para exportação",
                    ));
                }
                for s in &self.sessions {
                    if s.started_at.as_str() >= from_utc.as_str()
                        && s.started_at.as_str() <= to_utc.as_str()
                    {
                        self.validate_session(s)?;
                        records.push(ExportRecord::Session(s.clone()));
                    }
                }
                for p in &self.plans {
                    if p.created_at.as_str() >= from_utc.as_str()
                        && p.created_at.as_str() <= to_utc.as_str()
                    {
                        Self::validate_plan(p)?;
                        records.push(ExportRecord::Plan(p.clone()));
                    }
                }
            }
        }
        Ok(records)
    }

    fn validate_session(&self, session: &ExportableSession) -> Result<(), DomainError> {
        if let Some(note) = &session.optional_note {
            reject_if_forbidden(note)?;
            reject_if_url_or_path(note)?;
        }
        reject_if_forbidden(&session.started_at)?;
        reject_if_forbidden(&session.ended_at)?;
        if let Some(raw_apps) = self.raw_app_labels_by_session.get(&session.session_id) {
            if raw_apps.iter().any(|k| is_blocked_app_key(k)) {
                return Err(DomainError::denied_scope(
                    "sessão contém aplicativo bloqueado não exportável",
                ));
            }
        }
        Ok(())
    }

    fn validate_plan(plan: &ExportablePlan) -> Result<(), DomainError> {
        reject_if_forbidden(&plan.title)?;
        reject_if_forbidden(&plan.plan_markdown)?;
        reject_if_forbidden(&plan.risk)?;
        reject_if_forbidden(&plan.status)?;
        reject_if_forbidden(&plan.created_at)?;
        Ok(())
    }
}

struct PendingPreview {
    preview: ExportPreview,
    destination: PathBuf,
    created_at_ms: u64,
    consumed: bool,
    consumed_by_request: Option<Uuid>,
    receipt: Option<ExportReceipt>,
}

/// Serviço local de exportação manual sem rede (`AC16`, `AC19`).
pub struct LocalExportService {
    store: ExportDataStore,
    clock: Arc<dyn MonotonicClock>,
    preview_ttl_ms: u64,
    pending: Mutex<HashMap<Uuid, PendingPreview>>,
}

impl LocalExportService {
    /// Cria o serviço com relógio monotônico do sistema e TTL padrão.
    #[must_use]
    pub fn new(store: ExportDataStore) -> Self {
        Self::with_clock(
            store,
            Arc::new(SystemMonotonicClock::new()),
            DEFAULT_EXPORT_PREVIEW_TTL_MS,
        )
    }

    /// Cria o serviço com relógio e TTL customizados (útil para testes).
    #[must_use]
    pub fn with_clock(
        store: ExportDataStore,
        clock: Arc<dyn MonotonicClock>,
        preview_ttl_ms: u64,
    ) -> Self {
        Self {
            store,
            clock,
            preview_ttl_ms,
            pending: Mutex::new(HashMap::new()),
        }
    }
}

impl CoreExportService for LocalExportService {
    fn preview(
        &self,
        selection: ExportSelection,
        format: ExportFormat,
        destination: &str,
    ) -> Result<ExportPreview, DomainError> {
        let dest_path = validate_destination(destination, format)?;
        let records = self.store.select_records(&selection)?;
        let payload_minimal = render_payload(format, &records)?;
        reject_if_forbidden(&payload_minimal)?;

        let payload_hash_sha256 = sha256_hex(payload_minimal.as_bytes());
        let preview_id = Uuid::new_v4();
        let preview = ExportPreview {
            preview_id,
            format,
            payload_minimal,
            payload_hash_sha256,
            record_count: records.len() as u64,
        };

        let now_ms = self.clock.now_ms();
        let mut guard = self
            .pending
            .lock()
            .map_err(|_| DomainError::policy_unavailable("serviço de exportação indisponível"))?;
        guard.insert(
            preview_id,
            PendingPreview {
                preview: preview.clone(),
                destination: dest_path,
                created_at_ms: now_ms,
                consumed: false,
                consumed_by_request: None,
                receipt: None,
            },
        );

        Ok(preview)
    }

    fn confirm(&self, preview_id: Uuid, request_id: Uuid) -> Result<ExportReceipt, DomainError> {
        let now_ms = self.clock.now_ms();
        let mut guard = self
            .pending
            .lock()
            .map_err(|_| DomainError::policy_unavailable("serviço de exportação indisponível"))?;

        let entry = guard.get_mut(&preview_id).ok_or_else(|| {
            DomainError::consent_required("preview de exportação ausente ou inválido")
        })?;

        if entry.consumed {
            if entry.consumed_by_request == Some(request_id) {
                if let Some(receipt) = &entry.receipt {
                    return Ok(receipt.clone());
                }
            }
            return Err(DomainError::consent_required(
                "preview de exportação já foi consumido",
            ));
        }

        if now_ms.saturating_sub(entry.created_at_ms) > self.preview_ttl_ms {
            return Err(DomainError::session_expired(
                "preview de exportação expirado; gere um novo preview",
            ));
        }

        let payload_bytes = entry.preview.payload_minimal.as_bytes();
        let current_hash = sha256_hex(payload_bytes);
        if current_hash != entry.preview.payload_hash_sha256 {
            return Err(DomainError::policy_unavailable(
                "integridade do preview de exportação violada",
            ));
        }

        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&entry.destination)
            .map_err(|_| {
                DomainError::invalid_input(
                    "não foi possível criar o arquivo de exportação no destino",
                )
            })?;

        file.write_all(payload_bytes)
            .map_err(|_| DomainError::storage_full("falha ao gravar o arquivo de exportação"))?;
        file.flush().map_err(|_| {
            DomainError::storage_full("falha ao finalizar gravação do arquivo de exportação")
        })?;

        let receipt = ExportReceipt {
            export_id: Uuid::new_v4(),
            format: entry.preview.format,
            payload_hash_sha256: current_hash,
            exported_at: current_utc_iso(),
            status: "exported".to_owned(),
        };

        entry.consumed = true;
        entry.consumed_by_request = Some(request_id);
        entry.receipt = Some(receipt.clone());

        Ok(receipt)
    }
}
