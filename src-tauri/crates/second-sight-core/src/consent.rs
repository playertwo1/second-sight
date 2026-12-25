//! `ConsentManager` e máquina de estados determinística fail-closed (`ADR-003`).
//!
//! Invariantes principais:
//! - Toda sessão inicia em [`SessionState::Off`] (`AC01`).
//! - `locked` e `suspended` são flags independentes: `SystemResume` limpa apenas
//!   `suspended`, mantendo `locked = true` até `SessionUnlock` explícito (`AC05`).
//! - Nenhum evento de SO ou recuperação de erro retoma coleta automaticamente.
//! - Operações mutáveis são idempotentes por `request_id` e serializadas por `Mutex`.

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use uuid::Uuid;

use crate::domain::{
    AllowedDurationMinutes, ConsentMode, OpaqueAppId, OsFlags, OsLifecycleEvent, OsState,
    SessionSnapshot, SessionState, StopReason, SCHEMA_VERSION,
};
use crate::error::{DomainError, ErrorCode};
use crate::policy::{
    evaluate_policy, normalize_app_key, HardDenyList, PolicyConfig, PolicyDecision,
};
use crate::traits::{ConsentService, PolicyEngine};

/// Tempo padrão de validade de um preview de consentimento (2 minutos).
pub const DEFAULT_PREVIEW_TTL_MS: u64 = 120_000;

/// Fonte de tempo monotônico para duração e expiração de sessão (`SPEC.md` §5).
pub trait MonotonicClock: Send + Sync {
    /// Tempo decorrido em milissegundos monotônicos.
    fn now_ms(&self) -> u64;
}

/// Relógio monotônico real baseado em [`std::time::Instant`].
pub struct SystemMonotonicClock {
    origin: Instant,
}

impl SystemMonotonicClock {
    #[must_use]
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Default for SystemMonotonicClock {
    fn default() -> Self {
        Self::new()
    }
}

impl MonotonicClock for SystemMonotonicClock {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

/// Relógio falso determinístico para testes unitários.
pub struct FakeClock {
    now: AtomicU64,
}

impl FakeClock {
    #[must_use]
    pub const fn new(initial_ms: u64) -> Self {
        Self {
            now: AtomicU64::new(initial_ms),
        }
    }

    pub fn advance_ms(&self, delta_ms: u64) {
        self.now.fetch_add(delta_ms, Ordering::SeqCst);
    }

    pub fn set_ms(&self, value_ms: u64) {
        self.now.store(value_ms, Ordering::SeqCst);
    }
}

impl MonotonicClock for FakeClock {
    fn now_ms(&self) -> u64 {
        self.now.load(Ordering::SeqCst)
    }
}

struct ConsentInner {
    snapshot: SessionSnapshot,
    policy: PolicyConfig,
    policy_corrupted: bool,
    pending_preview: Option<crate::domain::ConsentPreview>,
    req_cache: HashMap<Uuid, crate::domain::ConsentPreview>,
    confirm_cache: HashMap<Uuid, SessionSnapshot>,
    pause_cache: HashMap<Uuid, SessionSnapshot>,
    resume_cache: HashMap<Uuid, SessionSnapshot>,
    stop_cache: HashMap<Uuid, SessionSnapshot>,
}

impl ConsentInner {
    fn is_policy_ok(&self) -> bool {
        !self.policy_corrupted && self.policy.verify_integrity().is_ok()
    }

    fn transition_to_safe_off(&mut self, now_ms: u64, reason: StopReason) -> SessionSnapshot {
        self.pending_preview = None;
        self.snapshot.state = SessionState::SafeOff;
        self.snapshot.mode = ConsentMode::Off;
        self.snapshot.ended_at_ms = Some(now_ms);
        self.snapshot.last_heartbeat_ms = now_ms;
        self.snapshot.stop_reason = Some(reason);
        self.snapshot.clone()
    }

    fn transition_to_off(&mut self, now_ms: u64, reason: StopReason) -> SessionSnapshot {
        self.pending_preview = None;
        // Transição lógica Stopping -> Off concluída atomicamente sob Mutex.
        self.snapshot.state = SessionState::Off;
        self.snapshot.mode = ConsentMode::Off;
        self.snapshot.ended_at_ms = Some(now_ms);
        self.snapshot.last_heartbeat_ms = now_ms;
        self.snapshot.stop_reason = Some(reason);
        self.snapshot.clone()
    }

    fn has_live_session_or_preview(&self) -> bool {
        matches!(
            self.snapshot.state,
            SessionState::ConsentPending | SessionState::ActiveMetadata | SessionState::Paused
        )
    }
}

/// Gerenciador thread-safe da máquina de estados de consentimento (`ADR-003`).
pub struct ConsentManager<C: MonotonicClock> {
    clock: C,
    inner: Mutex<ConsentInner>,
}

impl<C: MonotonicClock> ConsentManager<C> {
    /// Cria um novo gerenciador iniciando **sempre** em [`SessionState::Off`].
    #[must_use]
    pub fn new(clock: C, policy: PolicyConfig) -> Self {
        let policy_corrupted = policy.verify_integrity().is_err();
        let snapshot =
            SessionSnapshot::initial_off(policy.policy_version.clone(), policy.scope_hash());
        let inner = ConsentInner {
            snapshot,
            policy,
            policy_corrupted,
            pending_preview: None,
            req_cache: HashMap::new(),
            confirm_cache: HashMap::new(),
            pause_cache: HashMap::new(),
            resume_cache: HashMap::new(),
            stop_cache: HashMap::new(),
        };
        Self {
            clock,
            inner: Mutex::new(inner),
        }
    }

    fn lock_inner(&self) -> Result<std::sync::MutexGuard<'_, ConsentInner>, DomainError> {
        self.inner
            .lock()
            .map_err(|_| DomainError::policy_unavailable("estado de consentimento indisponível"))
    }

    /// Retorna o snapshot atual da sessão.
    #[must_use]
    pub fn snapshot(&self) -> SessionSnapshot {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .snapshot
            .clone()
    }

    /// Retorna as flags atuais de ciclo de vida do SO.
    #[must_use]
    pub fn os_flags(&self) -> OsFlags {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .snapshot
            .os_flags
    }

    /// Retorna o [`OsState`] efetivo derivado das flags atuais.
    #[must_use]
    pub fn effective_os_state(&self) -> OsState {
        self.os_flags().to_effective_os_state()
    }

    /// Indica se a política atual está íntegra e não marcada como corrompida.
    #[must_use]
    pub fn is_policy_healthy(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_policy_ok()
    }

    /// Retorna uma cópia da configuração de política atual.
    #[must_use]
    pub fn policy(&self) -> PolicyConfig {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .policy
            .clone()
    }

    /// Solicita preview de sessão de metadados (idempotente por `request_id`).
    pub fn request_session(
        &self,
        request_id: Uuid,
        mode: ConsentMode,
        raw_app_keys: Vec<String>,
        duration: AllowedDurationMinutes,
    ) -> Result<crate::domain::ConsentPreview, DomainError> {
        let mut inner = self.lock_inner()?;
        if let Some(cached) = inner.req_cache.get(&request_id) {
            return Ok(cached.clone());
        }

        let now = self.clock.now_ms();

        if !inner.is_policy_ok() {
            inner.transition_to_safe_off(now, StopReason::PolicyFailure);
            return Err(DomainError::policy_unavailable(
                "política indisponível ou inválida",
            ));
        }

        match inner.snapshot.os_flags.to_effective_os_state() {
            OsState::Active => {}
            OsState::Unavailable => {
                inner.transition_to_safe_off(now, StopReason::IndicatorFailure);
                return Err(DomainError::policy_unavailable(
                    "indicador de consentimento indisponível",
                ));
            }
            _ => {
                return Err(DomainError::locked(
                    "sessão do sistema indisponível para iniciar coleta",
                ));
            }
        }

        match mode {
            ConsentMode::Metadata => {}
            ConsentMode::OnDemand => {
                return Err(DomainError::unsupported(
                    "modo solicitado não está habilitado no MVP",
                ));
            }
            ConsentMode::Off => {
                return Err(DomainError::denied_scope(
                    "modo solicitado não permite sessão de observação",
                ));
            }
        }

        if raw_app_keys.is_empty() {
            return Err(DomainError::invalid_input(
                "lista de aplicativos permitidos não pode ser vazia",
            ));
        }

        if matches!(
            inner.snapshot.state,
            SessionState::ActiveMetadata | SessionState::Paused | SessionState::Stopping
        ) {
            return Err(DomainError::invalid_input(
                "encerre a sessão atual antes de solicitar novo escopo",
            ));
        }
        if inner.snapshot.state == SessionState::SafeOff {
            return Err(DomainError::policy_unavailable(
                "sessão em SAFE_OFF exige verificação antes de novo pedido",
            ));
        }

        let mut allowed_app_ids = BTreeSet::new();
        for raw in raw_app_keys {
            let Some(normalized) = normalize_app_key(&raw) else {
                return Err(DomainError::denied_scope(
                    "aplicativo solicitado não pôde ser validado",
                ));
            };
            if HardDenyList::is_denied(&normalized) {
                return Err(DomainError::denied_scope(
                    "aplicativo pertencente a categoria bloqueada",
                ));
            }
            allowed_app_ids.insert(OpaqueAppId::from_normalized_key(&normalized));
        }

        let preview = crate::domain::ConsentPreview {
            preview_id: Uuid::new_v4(),
            schema_version: SCHEMA_VERSION,
            policy_version: inner.policy.policy_version.clone(),
            policy_scope_sha256: inner.policy.scope_hash(),
            mode,
            allowed_app_ids: allowed_app_ids.clone(),
            duration,
            requested_at_ms: now,
            expires_at_ms: now.saturating_add(DEFAULT_PREVIEW_TTL_MS),
        };

        inner.pending_preview = Some(preview.clone());
        inner.snapshot.state = SessionState::ConsentPending;
        inner.snapshot.mode = ConsentMode::Off;
        inner.snapshot.allowed_app_ids = allowed_app_ids;
        inner.snapshot.planned_ms = duration.as_ms();
        inner.snapshot.policy_version = inner.policy.policy_version.clone();
        inner.snapshot.policy_scope_sha256 = inner.policy.scope_hash();
        inner.snapshot.last_heartbeat_ms = now;
        inner.snapshot.stop_reason = None;
        inner.req_cache.insert(request_id, preview.clone());

        Ok(preview)
    }

    /// Confirma o preview de consentimento e ativa `ACTIVE_METADATA`.
    pub fn confirm(
        &self,
        request_id: Uuid,
        preview_id: Uuid,
    ) -> Result<SessionSnapshot, DomainError> {
        let mut inner = self.lock_inner()?;
        if let Some(cached) = inner.confirm_cache.get(&request_id) {
            return Ok(cached.clone());
        }

        let now = self.clock.now_ms();

        if !inner.is_policy_ok() {
            inner.transition_to_safe_off(now, StopReason::PolicyFailure);
            return Err(DomainError::policy_unavailable(
                "política indisponível ou corrompida",
            ));
        }

        match inner.snapshot.os_flags.to_effective_os_state() {
            OsState::Active => {}
            OsState::Unavailable => {
                inner.transition_to_safe_off(now, StopReason::IndicatorFailure);
                return Err(DomainError::policy_unavailable(
                    "indicador de consentimento indisponível",
                ));
            }
            _ => {
                inner.transition_to_safe_off(now, StopReason::SessionLocked);
                return Err(DomainError::locked(
                    "sistema bloqueado ou indisponível durante confirmação",
                ));
            }
        }

        if inner.snapshot.state != SessionState::ConsentPending {
            return Err(DomainError::consent_required(
                "nenhum pedido de consentimento pendente",
            ));
        }

        let Some(preview) = inner.pending_preview.take() else {
            inner.transition_to_off(now, StopReason::PolicyFailure);
            return Err(DomainError::consent_required(
                "preview de consentimento ausente",
            ));
        };

        if preview.preview_id != preview_id {
            inner.pending_preview = Some(preview);
            return Err(DomainError::invalid_input(
                "identificador de preview divergente",
            ));
        }

        if now >= preview.expires_at_ms {
            inner.transition_to_off(now, StopReason::Expired);
            return Err(DomainError::session_expired(
                "preview de consentimento expirado",
            ));
        }

        if preview.policy_scope_sha256 != inner.policy.scope_hash() {
            inner.transition_to_off(now, StopReason::ScopeChanged);
            return Err(DomainError::denied_scope(
                "escopo de política alterado; solicite novo consentimento",
            ));
        }

        let planned_ms = preview.duration.as_ms();
        let os_flags = inner.snapshot.os_flags;
        let snapshot = SessionSnapshot {
            schema_version: SCHEMA_VERSION,
            session_id: Some(Uuid::new_v4()),
            consent_id: Some(Uuid::new_v4()),
            state: SessionState::ActiveMetadata,
            mode: ConsentMode::Metadata,
            policy_version: inner.policy.policy_version.clone(),
            policy_scope_sha256: preview.policy_scope_sha256,
            allowed_app_ids: preview.allowed_app_ids,
            planned_ms,
            started_at_ms: Some(now),
            expires_at_ms: now.saturating_add(planned_ms),
            ended_at_ms: None,
            last_heartbeat_ms: now,
            stop_reason: None,
            os_flags,
        };

        inner.snapshot = snapshot.clone();
        inner.confirm_cache.insert(request_id, snapshot.clone());
        Ok(snapshot)
    }

    /// Pausa uma sessão ativa (`ACTIVE_METADATA` → `PAUSED`).
    pub fn pause(
        &self,
        request_id: Uuid,
        session_id: Uuid,
    ) -> Result<SessionSnapshot, DomainError> {
        let mut inner = self.lock_inner()?;
        if let Some(cached) = inner.pause_cache.get(&request_id) {
            return Ok(cached.clone());
        }

        if inner.snapshot.state != SessionState::ActiveMetadata {
            return Err(DomainError::consent_required(
                "não há sessão ativa para pausar",
            ));
        }
        if inner.snapshot.session_id != Some(session_id) {
            return Err(DomainError::invalid_input(
                "identificador de sessão divergente",
            ));
        }

        let now = self.clock.now_ms();
        if now >= inner.snapshot.expires_at_ms {
            inner.transition_to_off(now, StopReason::Expired);
            return Err(DomainError::session_expired("sessão expirada"));
        }

        inner.snapshot.state = SessionState::Paused;
        inner.snapshot.last_heartbeat_ms = now;
        let snapshot = inner.snapshot.clone();
        inner.pause_cache.insert(request_id, snapshot.clone());
        Ok(snapshot)
    }

    /// Retoma manualmente uma sessão pausada se política, prazo e SO estiverem íntegros.
    ///
    /// Proibido retomar de `OFF`, `CONSENT_PENDING`, `STOPPING`, `SAFE_OFF`, `LOCKED`
    /// ou após expiração (`AC05`).
    pub fn resume(
        &self,
        request_id: Uuid,
        session_id: Uuid,
    ) -> Result<SessionSnapshot, DomainError> {
        let mut inner = self.lock_inner()?;
        if let Some(cached) = inner.resume_cache.get(&request_id) {
            return Ok(cached.clone());
        }

        let now = self.clock.now_ms();

        if !inner.is_policy_ok() {
            inner.transition_to_safe_off(now, StopReason::PolicyFailure);
            return Err(DomainError::policy_unavailable(
                "política indisponível ou corrompida",
            ));
        }

        match inner.snapshot.os_flags.to_effective_os_state() {
            OsState::Active => {}
            OsState::Unavailable => {
                inner.transition_to_safe_off(now, StopReason::IndicatorFailure);
                return Err(DomainError::policy_unavailable(
                    "indicador de consentimento indisponível",
                ));
            }
            _ => {
                if inner.has_live_session_or_preview() {
                    inner.transition_to_safe_off(now, StopReason::SessionLocked);
                }
                return Err(DomainError::locked(
                    "retomada bloqueada enquanto sistema estiver indisponível",
                ));
            }
        }

        if inner.snapshot.state != SessionState::Paused {
            return Err(DomainError::consent_required(
                "retomada permitida apenas a partir de PAUSED",
            ));
        }
        if inner.snapshot.session_id != Some(session_id) {
            return Err(DomainError::invalid_input(
                "identificador de sessão divergente",
            ));
        }

        if now >= inner.snapshot.expires_at_ms {
            inner.transition_to_off(now, StopReason::Expired);
            return Err(DomainError::session_expired("sessão expirada"));
        }

        if inner.snapshot.policy_scope_sha256 != inner.policy.scope_hash() {
            inner.transition_to_off(now, StopReason::ScopeChanged);
            return Err(DomainError::denied_scope(
                "escopo alterado exige novo consentimento",
            ));
        }

        inner.snapshot.state = SessionState::ActiveMetadata;
        inner.snapshot.last_heartbeat_ms = now;
        let snapshot = inner.snapshot.clone();
        inner.resume_cache.insert(request_id, snapshot.clone());
        Ok(snapshot)
    }

    /// Encerra explicitamente a sessão (`ACTIVE_METADATA`/`PAUSED`/`CONSENT_PENDING` → `STOPPING` → `OFF`).
    pub fn stop(
        &self,
        request_id: Uuid,
        session_id: Uuid,
        reason: StopReason,
    ) -> Result<SessionSnapshot, DomainError> {
        let mut inner = self.lock_inner()?;
        if let Some(cached) = inner.stop_cache.get(&request_id) {
            return Ok(cached.clone());
        }

        if !inner.has_live_session_or_preview() {
            return Err(DomainError::consent_required(
                "nenhuma sessão ativa, pausada ou pendente para encerrar",
            ));
        }

        if inner.snapshot.state != SessionState::ConsentPending
            && inner.snapshot.session_id != Some(session_id)
        {
            return Err(DomainError::invalid_input(
                "identificador de sessão divergente",
            ));
        }

        let now = self.clock.now_ms();
        let snapshot = inner.transition_to_off(now, reason);
        inner.stop_cache.insert(request_id, snapshot.clone());
        Ok(snapshot)
    }

    /// Verifica expiração monotônica e encerra para `OFF` se o prazo foi atingido.
    #[must_use]
    pub fn tick_expiration(&self) -> Option<SessionSnapshot> {
        let mut inner = self.inner.lock().ok()?;
        if !matches!(
            inner.snapshot.state,
            SessionState::ActiveMetadata | SessionState::Paused
        ) {
            return None;
        }
        let now = self.clock.now_ms();
        if now >= inner.snapshot.expires_at_ms {
            Some(inner.transition_to_off(now, StopReason::Expired))
        } else {
            None
        }
    }

    /// Aplica evento de ciclo de vida do SO ou falha de indicador/política (fail-closed).
    #[must_use]
    pub fn handle_os_event(&self, event: OsLifecycleEvent) -> SessionSnapshot {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let now = self.clock.now_ms();

        match event {
            OsLifecycleEvent::SessionLock => {
                inner.snapshot.os_flags.locked = true;
                if inner.has_live_session_or_preview() {
                    inner.transition_to_safe_off(now, StopReason::SessionLocked);
                }
            }
            OsLifecycleEvent::SessionUnlock => {
                inner.snapshot.os_flags.locked = false;
                // Nunca retoma automaticamente.
            }
            OsLifecycleEvent::SessionLogoff => {
                inner.snapshot.os_flags.logged_off = true;
                if inner.has_live_session_or_preview() {
                    inner.transition_to_safe_off(now, StopReason::Logoff);
                }
            }
            OsLifecycleEvent::SessionDisconnect => {
                inner.snapshot.os_flags.disconnected = true;
                if inner.has_live_session_or_preview() {
                    inner.transition_to_safe_off(now, StopReason::SessionDisconnected);
                }
            }
            OsLifecycleEvent::SystemSuspend => {
                inner.snapshot.os_flags.suspended = true;
                if inner.has_live_session_or_preview() {
                    inner.transition_to_safe_off(now, StopReason::SystemSuspended);
                }
            }
            OsLifecycleEvent::SystemResume => {
                // Limpa APENAS `suspended`; preserva `locked = true` até `SessionUnlock`.
                inner.snapshot.os_flags.suspended = false;
                // Nunca retoma automaticamente.
            }
            OsLifecycleEvent::IndicatorFailed => {
                inner.snapshot.os_flags.indicator_healthy = false;
                inner.transition_to_safe_off(now, StopReason::IndicatorFailure);
            }
            OsLifecycleEvent::IndicatorRecovered => {
                inner.snapshot.os_flags.indicator_healthy = true;
                // Nunca retoma automaticamente.
            }
            OsLifecycleEvent::PolicyCorrupted => {
                inner.policy_corrupted = true;
                inner.transition_to_safe_off(now, StopReason::PolicyFailure);
            }
        }

        inner.snapshot.clone()
    }

    /// Força transição imediata para `SAFE_OFF` com o motivo informado.
    #[must_use]
    pub fn force_safe_off(&self, reason: StopReason) -> SessionSnapshot {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let now = self.clock.now_ms();
        inner.transition_to_safe_off(now, reason)
    }

    /// Permite sair de `SAFE_OFF` exclusivamente para `OFF` (nunca `ACTIVE_METADATA`)
    /// quando política e indicador estiverem saudáveis novamente.
    pub fn reset_safe_off_to_off(&self) -> Result<SessionSnapshot, DomainError> {
        let mut inner = self.lock_inner()?;
        if !inner.is_policy_ok() {
            return Err(DomainError::policy_unavailable(
                "política permanece indisponível ou corrompida",
            ));
        }
        if !inner.snapshot.os_flags.indicator_healthy {
            return Err(DomainError::policy_unavailable(
                "indicador de consentimento ainda indisponível",
            ));
        }

        match inner.snapshot.state {
            SessionState::SafeOff => {
                let now = self.clock.now_ms();
                inner.pending_preview = None;
                inner.snapshot.state = SessionState::Off;
                inner.snapshot.mode = ConsentMode::Off;
                inner.snapshot.last_heartbeat_ms = now;
                Ok(inner.snapshot.clone())
            }
            SessionState::Off => Ok(inner.snapshot.clone()),
            _ => Err(DomainError::invalid_input(
                "reset permitido apenas a partir de SAFE_OFF",
            )),
        }
    }

    /// Atualiza a política. Se corrompida, força `SAFE_OFF` (`AC20`). Se o escopo
    /// mudar durante sessão ativa/pausada/pendente, encerra para `OFF` (`AC03`).
    pub fn update_policy(&self, new_policy: PolicyConfig) -> Result<(), DomainError> {
        let mut inner = self.lock_inner()?;
        let now = self.clock.now_ms();

        if new_policy.verify_integrity().is_err() {
            inner.policy_corrupted = true;
            inner.transition_to_safe_off(now, StopReason::PolicyFailure);
            return Err(DomainError::policy_unavailable(
                "nova política reprovou verificação de integridade",
            ));
        }

        let old_scope = inner.policy.scope_hash();
        let new_scope = new_policy.scope_hash();
        inner.policy = new_policy;
        inner.policy_corrupted = false;
        inner.snapshot.policy_version = inner.policy.policy_version.clone();

        if old_scope != new_scope {
            inner.snapshot.policy_scope_sha256 = new_scope;
            if inner.has_live_session_or_preview() {
                inner.transition_to_off(now, StopReason::ScopeChanged);
            }
        }

        Ok(())
    }
}

impl<C: MonotonicClock> ConsentService for ConsentManager<C> {
    fn request_session(
        &self,
        request_id: Uuid,
        mode: ConsentMode,
        raw_app_keys: Vec<String>,
        duration: AllowedDurationMinutes,
    ) -> Result<crate::domain::ConsentPreview, DomainError> {
        Self::request_session(self, request_id, mode, raw_app_keys, duration)
    }

    fn confirm(&self, request_id: Uuid, preview_id: Uuid) -> Result<SessionSnapshot, DomainError> {
        Self::confirm(self, request_id, preview_id)
    }

    fn pause(&self, request_id: Uuid, session_id: Uuid) -> Result<SessionSnapshot, DomainError> {
        Self::pause(self, request_id, session_id)
    }

    fn resume(&self, request_id: Uuid, session_id: Uuid) -> Result<SessionSnapshot, DomainError> {
        Self::resume(self, request_id, session_id)
    }

    fn stop(
        &self,
        request_id: Uuid,
        session_id: Uuid,
        reason: StopReason,
    ) -> Result<SessionSnapshot, DomainError> {
        Self::stop(self, request_id, session_id, reason)
    }

    fn snapshot(&self) -> SessionSnapshot {
        Self::snapshot(self)
    }

    fn handle_os_event(&self, event: OsLifecycleEvent) -> SessionSnapshot {
        Self::handle_os_event(self, event)
    }
}

impl<C: MonotonicClock> PolicyEngine for ConsentManager<C> {
    fn can_observe(
        &self,
        snapshot: &SessionSnapshot,
        app_key: &str,
        mode: ConsentMode,
        os_state: OsState,
        now_ms: u64,
    ) -> PolicyDecision {
        let Ok(inner) = self.inner.lock() else {
            return PolicyDecision::Deny {
                reason: ErrorCode::PolicyUnavailable,
            };
        };
        if inner.policy_corrupted {
            return PolicyDecision::Deny {
                reason: ErrorCode::PolicyUnavailable,
            };
        }
        evaluate_policy(&inner.policy, snapshot, app_key, mode, os_state, now_ms)
    }
}
