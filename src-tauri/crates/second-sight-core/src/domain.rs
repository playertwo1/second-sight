//! Tipos de domínio congelados do Second Sight (`SPEC.md` §§5, 6, 7, 9 e 10).
//!
//! Todos os tipos são livres de conteúdo proibido: nenhum campo aceita título
//! de janela, caminho completo de documento, URL, tecla, clipboard ou frame.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uuid::Uuid;

use crate::sha256::sha256;

/// Versão atual do schema lógico de domínio e persistência.
pub const SCHEMA_VERSION: u32 = 1;

/// Versão atual da política de consentimento e exclusões.
pub const POLICY_VERSION: &str = "1.0.0";

/// Limiar inicial de inatividade (AFK) em milissegundos (120 s).
pub const DEFAULT_IDLE_THRESHOLD_MS: u64 = 120_000;

/// Debounce inicial para trocas rápidas de aplicativo em milissegundos (1 s).
pub const DEFAULT_DEBOUNCE_MS: u64 = 1_000;

/// Namespace fixo do Second Sight para derivação determinística de [`OpaqueAppId`].
const APP_ID_NAMESPACE: [u8; 16] = [
    0x6e, 0x3b, 0x1a, 0x4c, 0x8f, 0x2d, 0x50, 0x91, 0xa7, 0x62, 0x34, 0xd8, 0x1e, 0x55, 0x90, 0x2b,
];

/// Serialização de [`Uuid`] como string hifenizada sem exigir a feature `serde`
/// no workspace root.
pub mod uuid_serde {
    use serde::{Deserialize, Deserializer, Serializer};
    use uuid::Uuid;

    pub fn serialize<S>(value: &Uuid, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&value.as_hyphenated().to_string())
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Uuid, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        Uuid::parse_str(&raw).map_err(serde::de::Error::custom)
    }
}

/// Serialização de `Option<Uuid>` como string hifenizada ou `null`.
pub mod option_uuid_serde {
    use serde::{Deserialize, Deserializer, Serializer};
    use uuid::Uuid;

    pub fn serialize<S>(value: &Option<Uuid>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match value {
            Some(id) => serializer.serialize_some(&id.as_hyphenated().to_string()),
            None => serializer.serialize_none(),
        }
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Option<Uuid>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw: Option<String> = Option::deserialize(deserializer)?;
        raw.map(|s| Uuid::parse_str(&s).map_err(serde::de::Error::custom))
            .transpose()
    }
}

/// Serialização de `Vec<Uuid>` como lista de strings hifenizadas.
pub mod vec_uuid_serde {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use uuid::Uuid;

    pub fn serialize<S>(values: &[Uuid], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let strings: Vec<String> = values
            .iter()
            .map(|id| id.as_hyphenated().to_string())
            .collect();
        strings.serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Vec<Uuid>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = Vec::<String>::deserialize(deserializer)?;
        raw.into_iter()
            .map(|s| Uuid::parse_str(&s).map_err(serde::de::Error::custom))
            .collect()
    }
}

/// Identificador opaco e determinístico de aplicativo permitido.
///
/// Derivado exclusivamente de `normalized_app_key` via SHA-256 com bits de
/// versão/variante RFC 4122 (estilo UUID v5). Nunca armazena caminho, título ou URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OpaqueAppId(Uuid);

impl OpaqueAppId {
    /// Deriva o `OpaqueAppId` determinístico a partir de uma chave já normalizada.
    #[must_use]
    pub fn from_normalized_key(normalized_app_key: &str) -> Self {
        let mut input = Vec::with_capacity(APP_ID_NAMESPACE.len() + normalized_app_key.len());
        input.extend_from_slice(&APP_ID_NAMESPACE);
        input.extend_from_slice(normalized_app_key.as_bytes());
        let digest = sha256(&input);
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&digest[..16]);
        // RFC 4122: versão 5 (0101) e variante (10xx).
        bytes[6] = (bytes[6] & 0x0f) | 0x50;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        Self(Uuid::from_bytes(bytes))
    }

    /// Constrói a partir de um [`Uuid`] já existente (ex.: leitura do banco).
    #[must_use]
    pub const fn from_uuid(id: Uuid) -> Self {
        Self(id)
    }

    /// Retorna o [`Uuid`] interno.
    #[must_use]
    pub const fn as_uuid(&self) -> Uuid {
        self.0
    }

    /// Representação textual hifenizada canônica.
    #[must_use]
    pub fn as_hyphenated(&self) -> String {
        self.0.as_hyphenated().to_string()
    }
}

impl fmt::Display for OpaqueAppId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.as_hyphenated())
    }
}

impl Serialize for OpaqueAppId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.as_hyphenated())
    }
}

impl<'de> Deserialize<'de> for OpaqueAppId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = String::deserialize(deserializer)?;
        let uuid = Uuid::parse_str(&raw).map_err(serde::de::Error::custom)?;
        Ok(Self(uuid))
    }
}

/// Estado da máquina de estados de sessão (`ADR-003`, `SPEC.md` §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SessionState {
    Off,
    ConsentPending,
    ActiveMetadata,
    Paused,
    Stopping,
    SafeOff,
}

/// Modo de consentimento. Apenas [`ConsentMode::Metadata`] é habilitado no MVP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConsentMode {
    Off,
    Metadata,
    OnDemand,
}

/// Estado de atividade observado em um intervalo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityState {
    Active,
    Idle,
    Unobserved,
}

/// Qualidade da observação do intervalo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservationQuality {
    Observed,
    EstimatedIdle,
    Gap,
    Recovered,
}

/// Motivo explícito de encerramento da sessão.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopReason {
    UserStopped,
    Expired,
    SessionLocked,
    SystemSuspended,
    Logoff,
    SessionDisconnected,
    PolicyFailure,
    IndicatorFailure,
    SensorError,
    CrashRecovered,
    ScopeChanged,
}

/// Durações permitidas para sessão de metadados (`SPEC.md` §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u64)]
pub enum AllowedDurationMinutes {
    M15 = 15,
    M30 = 30,
    M60 = 60,
    M90 = 90,
}

impl AllowedDurationMinutes {
    /// Duração correspondente em milissegundos.
    #[must_use]
    pub const fn as_ms(&self) -> u64 {
        (*self as u64) * 60_000
    }

    /// Converte minutos inteiros para o enum permitido, se válido.
    #[must_use]
    pub const fn from_minutes(minutes: u64) -> Option<Self> {
        match minutes {
            15 => Some(Self::M15),
            30 => Some(Self::M30),
            60 => Some(Self::M60),
            90 => Some(Self::M90),
            _ => None,
        }
    }
}

/// Estado efetivo do sistema operacional relevante para o gate fail-closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OsState {
    Active,
    Locked,
    Suspended,
    LoggedOff,
    Disconnected,
    Unavailable,
}

/// Flags independentes de ciclo de vida do sistema operacional e indicador.
///
/// `locked` e `suspended` são mantidos de forma independente para que um evento
/// `SystemResume` limpe apenas `suspended`, preservando `locked = true` até o
/// recebimento explícito de `SessionUnlock`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OsFlags {
    pub locked: bool,
    pub suspended: bool,
    pub logged_off: bool,
    pub disconnected: bool,
    pub indicator_healthy: bool,
}

impl Default for OsFlags {
    fn default() -> Self {
        Self {
            locked: false,
            suspended: false,
            logged_off: false,
            disconnected: false,
            indicator_healthy: true,
        }
    }
}

impl OsFlags {
    /// Deriva o [`OsState`] efetivo aplicando precedência fail-closed.
    #[must_use]
    pub const fn to_effective_os_state(&self) -> OsState {
        if !self.indicator_healthy {
            OsState::Unavailable
        } else if self.logged_off {
            OsState::LoggedOff
        } else if self.disconnected {
            OsState::Disconnected
        } else if self.locked {
            OsState::Locked
        } else if self.suspended {
            OsState::Suspended
        } else {
            OsState::Active
        }
    }
}

/// Eventos de ciclo de vida do SO e integridade recebidos pelo `ConsentManager`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OsLifecycleEvent {
    SessionLock,
    SessionUnlock,
    SessionLogoff,
    SessionDisconnect,
    SessionReconnect,
    SystemSuspend,
    SystemResume,
    IndicatorFailed,
    IndicatorRecovered,
    PolicyCorrupted,
}

/// Perfil de aplicativo autorizado (`app_profiles`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppProfile {
    pub id: OpaqueAppId,
    pub app_key: String,
    pub label: String,
    pub consent_scope: ConsentMode,
    pub enabled: bool,
    pub created_at: String,
}

/// Preview de escopo retornado antes da confirmação explícita do usuário.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentPreview {
    #[serde(with = "uuid_serde")]
    pub preview_id: Uuid,
    pub schema_version: u32,
    pub policy_version: String,
    pub policy_scope_sha256: String,
    pub mode: ConsentMode,
    pub allowed_app_ids: BTreeSet<OpaqueAppId>,
    pub duration: AllowedDurationMinutes,
    pub requested_at_ms: u64,
    pub expires_at_ms: u64,
}

/// Registro persistível de consentimento (`consent_records`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsentRecord {
    #[serde(with = "uuid_serde")]
    pub id: Uuid,
    pub scope_version: u32,
    pub mode: ConsentMode,
    pub approved_at: String,
    pub expires_at: String,
    pub revoked_at: Option<String>,
    pub policy_version: String,
    pub allowed_app_ids: BTreeSet<OpaqueAppId>,
}

/// Fotografia imutável do estado atual da sessão de consentimento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionSnapshot {
    pub schema_version: u32,
    #[serde(with = "option_uuid_serde")]
    pub session_id: Option<Uuid>,
    #[serde(with = "option_uuid_serde")]
    pub consent_id: Option<Uuid>,
    pub state: SessionState,
    pub mode: ConsentMode,
    pub policy_version: String,
    pub policy_scope_sha256: String,
    pub allowed_app_ids: BTreeSet<OpaqueAppId>,
    pub planned_ms: u64,
    pub started_at_ms: Option<u64>,
    pub expires_at_ms: u64,
    pub ended_at_ms: Option<u64>,
    pub last_heartbeat_ms: u64,
    #[serde(default)]
    pub resumed_at_ms: Option<u64>,
    pub stop_reason: Option<StopReason>,
    pub os_flags: OsFlags,
}

impl SessionSnapshot {
    /// Cria o snapshot inicial seguro (`OFF`, sem consentimento e sem apps).
    #[must_use]
    pub fn initial_off(policy_version: impl Into<String>, policy_scope_sha256: String) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            session_id: None,
            consent_id: None,
            state: SessionState::Off,
            mode: ConsentMode::Off,
            policy_version: policy_version.into(),
            policy_scope_sha256,
            allowed_app_ids: BTreeSet::new(),
            planned_ms: 0,
            started_at_ms: None,
            expires_at_ms: 0,
            ended_at_ms: None,
            last_heartbeat_ms: 0,
            resumed_at_ms: None,
            stop_reason: None,
            os_flags: OsFlags::default(),
        }
    }
}

/// Evento mínimo de atividade autorizado (`SPEC.md` §10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinimumActivityEvent {
    pub schema_version: u32,
    #[serde(with = "uuid_serde")]
    pub session_id: Uuid,
    #[serde(with = "uuid_serde")]
    pub consent_id: Uuid,
    pub app_id: Option<OpaqueAppId>,
    pub state: ActivityState,
    pub start_ms: u64,
    pub end_ms: u64,
    pub quality: ObservationQuality,
}

/// Intervalo consolidado de atividade (`activity_intervals`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityInterval {
    #[serde(with = "uuid_serde")]
    pub id: Uuid,
    #[serde(with = "uuid_serde")]
    pub session_id: Uuid,
    pub app_id: Option<OpaqueAppId>,
    pub start_ms: u64,
    pub end_ms: u64,
    pub state: ActivityState,
    pub quality: ObservationQuality,
}

/// Agregado de tempo e transições por sessão/app (`session_aggregates`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionAggregate {
    #[serde(with = "uuid_serde")]
    pub session_id: Uuid,
    pub app_id: Option<OpaqueAppId>,
    pub active_ms: u64,
    pub idle_ms: u64,
    pub unobserved_ms: u64,
    pub transitions: u64,
}

/// Par adjacente de transições entre apps permitidos (`transition_pairs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransitionPair {
    #[serde(with = "uuid_serde")]
    pub session_id: Uuid,
    pub from_app_id: OpaqueAppId,
    pub to_app_id: OpaqueAppId,
    pub window_start_ms: u64,
    pub count: u64,
}

/// Confiança qualitativa de uma hipótese (não é probabilidade de verdade).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpportunityConfidence {
    Low,
    Medium,
    Confirmed,
}

/// Ciclo de vida de uma oportunidade/hipótese (`SPEC.md` §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpportunityStatus {
    Candidate,
    NeedsConfirmation,
    Actionable,
    Dismissed,
    Trial,
    Measured,
    Archived,
}

/// Veredito voluntário de feedback do usuário.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackVerdict {
    Useful,
    NotApplicable,
    EditHypothesis,
    Dismiss,
}

/// Evidência agregada mínima vinculada a uma oportunidade.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpportunityEvidence {
    #[serde(with = "uuid_serde")]
    pub id: Uuid,
    pub observation_kind: String,
    #[serde(with = "vec_uuid_serde")]
    pub interval_ids: Vec<Uuid>,
    pub count: u64,
    pub window_ms: u64,
    /// Cobertura em basis points (`0..=10_000` equivalente a `0.0000..=1.0000`).
    pub coverage_bps: u16,
    pub bounded_range: String,
}

impl OpportunityEvidence {
    /// Retorna a cobertura como razão em `[0.0, 1.0]`.
    #[must_use]
    pub fn coverage_ratio(&self) -> f64 {
        f64::from(self.coverage_bps) / 10_000.0
    }
}

/// Oportunidade/hipótese proposta pelo motor de regras (`SPEC.md` §§6 e 10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opportunity {
    pub schema_version: u32,
    #[serde(with = "uuid_serde")]
    pub id: Uuid,
    #[serde(with = "uuid_serde")]
    pub session_id: Uuid,
    pub rule_key: String,
    pub rule_version: u32,
    pub kind: String,
    pub hypothesis: String,
    pub confidence: OpportunityConfidence,
    pub status: OpportunityStatus,
    pub evidence: OpportunityEvidence,
    pub limitation: String,
    pub next_action: String,
    pub created_at: String,
}

/// Item do catálogo curado e verificado de atalhos (`shortcuts`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortcutItem {
    #[serde(with = "uuid_serde")]
    pub id: Uuid,
    pub app_id: OpaqueAppId,
    pub version_range: String,
    pub layout: String,
    pub action: String,
    pub chord: String,
    pub docs_url: String,
    pub verified_at: String,
}

/// Tarefa declarada voluntariamente pelo usuário (`user_tasks`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserTask {
    #[serde(with = "uuid_serde")]
    pub id: Uuid,
    pub title: String,
    pub intent_category: String,
    pub created_at: String,
    pub archived: bool,
}

/// Registro de ensaio pareado antes/depois (`trials`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrialRecord {
    #[serde(with = "uuid_serde")]
    pub id: Uuid,
    #[serde(with = "uuid_serde")]
    pub task_id: Uuid,
    #[serde(with = "option_uuid_serde")]
    pub opportunity_id: Option<Uuid>,
    pub baseline_ms: u64,
    pub alternative_ms: u64,
    pub comparable: bool,
    pub result: String,
    pub created_at: String,
}

/// Resumo estatístico de ensaios pareados (`SPEC.md` §7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrialSummary {
    #[serde(with = "uuid_serde")]
    pub task_id: Uuid,
    pub sample_count: u64,
    pub median_diff_ms: Option<i64>,
    pub total_measured_gain_ms: i64,
    pub potential_gain_ms: Option<i64>,
    pub comparable_only: bool,
}

/// Plano revisável de automação (nunca executado automaticamente).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomationPlan {
    #[serde(with = "uuid_serde")]
    pub id: Uuid,
    #[serde(with = "uuid_serde")]
    pub task_id: Uuid,
    pub title: String,
    pub plan_markdown: String,
    pub risk: String,
    pub status: String,
    pub created_at: String,
}

/// Formatos suportados para exportação manual.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Markdown,
    Json,
    Csv,
}

/// Seleção explícita do conteúdo a incluir em um preview de exportação (`S06`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportSelection {
    Sessions(#[serde(with = "vec_uuid_serde")] Vec<Uuid>),
    Plans(#[serde(with = "vec_uuid_serde")] Vec<Uuid>),
    ReportRange { from_utc: String, to_utc: String },
}

/// Preview de exportação com hash antes da confirmação explícita.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportPreview {
    #[serde(with = "uuid_serde")]
    pub preview_id: Uuid,
    pub format: ExportFormat,
    pub payload_minimal: String,
    pub payload_hash_sha256: String,
    pub record_count: u64,
}

/// Recibo de exportação concluída após confirmação.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportReceipt {
    #[serde(with = "uuid_serde")]
    pub export_id: Uuid,
    pub format: ExportFormat,
    pub payload_hash_sha256: String,
    pub exported_at: String,
    pub status: String,
}

/// Escopo explícito de exclusão de dados locais.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeleteScope {
    Session {
        #[serde(with = "uuid_serde")]
        session_id: Uuid,
    },
    App {
        app_id: OpaqueAppId,
    },
    OlderThanDays {
        days: u32,
    },
    AllData,
}

/// Relatório redigido de execução de exclusão.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteReport {
    pub scope: DeleteScope,
    pub deleted_sessions: u64,
    pub deleted_intervals: u64,
    pub deleted_aggregates: u64,
    pub deleted_opportunities: u64,
    pub wal_checkpointed: bool,
    pub completed_at: String,
}

/// Verificação individual de saúde/diagnóstico redigida.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorCheck {
    pub key: String,
    pub ok: bool,
    pub detail: String,
}

/// Relatório consolidado do `HealthService::doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorReport {
    pub schema_version: u32,
    pub policy_version: String,
    pub all_ok: bool,
    pub checks: Vec<DoctorCheck>,
}

/// Política de retenção de agregados e intervalos (`SPEC.md` §3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetentionPolicy {
    EndOfSession,
    Days1,
    Days7,
    Days30,
}

impl RetentionPolicy {
    /// Número de dias de retenção (`None` para apagar ao encerrar a sessão).
    #[must_use]
    pub const fn days(&self) -> Option<u32> {
        match self {
            Self::EndOfSession => None,
            Self::Days1 => Some(1),
            Self::Days7 => Some(7),
            Self::Days30 => Some(30),
        }
    }
}
