//! `ConsentManager` e máquina de estados determinística fail-closed (`ADR-003`).
//!
//! Invariantes principais:
//! - Toda sessão inicia em [`SessionState::Off`] (`AC01`).
//! - `locked` e `suspended` são flags independentes: `SystemResume` limpa apenas
//!   `suspended`, mantendo `locked = true` até `SessionUnlock` explícito (`AC05`).
//! - Nenhum evento de SO ou recuperação de erro retoma coleta automaticamente.
//! - Operações mutáveis são idempotentes por `request_id` e serializadas por `Mutex`.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};
use std::time::Instant;

use uuid::Uuid;

use crate::domain::{
    AllowedDurationMinutes, ConsentMode, ConsentPreview, OpaqueAppId, OsFlags, OsLifecycleEvent,
    OsState, SessionSnapshot, SessionState, StopReason, POLICY_VERSION, SCHEMA_VERSION,
};
use crate::error::{DomainError, ErrorCode};
use crate::policy::{
    classify_app, evaluate_policy, normalize_app_key, AppClassification, PolicyConfig,
    PolicyDecision,
};
use crate::traits::{ConsentService, PolicyEngine};

/// Tempo padrão de validade de um preview de consentimento (2 minutos).
pub const DEFAULT_PREVIEW_TTL_MS: u64 = 120_000;

/// Capacidade máxima FIFO de cada cache de idempotência.
pub const MAX_IDEMPOTENCY_ENTRIES: usize = 64;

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

#[derive(Debug, Clone, PartialEq, Eq)]
struct RequestSessionParams {
    mode: ConsentMode,
    raw_app_keys: Vec<String>,
    duration: AllowedDurationMinutes,
}

struct IdempotencyCache<P, V> {
    order: VecDeque<Uuid>,
    entries: HashMap<Uuid, (P, V)>,
    cap: usize,
}

impl<P: PartialEq, V: Clone> IdempotencyCache<P, V> {
    fn new(cap: usize) -> Self {
        Self {
            order: VecDeque::new(),
            entries: HashMap::new(),
            cap,
        }
    }

    fn lookup(&self, request_id: &Uuid, params: &P) -> Result<Option<V>, DomainError> {
        match self.entries.get(request_id) {
            None => Ok(None),
            Some((stored_params, value)) => {
                if stored_params == params {
                    Ok(Some(value.clone()))
                } else {
                    Err(DomainError::invalid_input(
                        "request_id reutilizado com parâmetros divergentes",
                    ))
                }
            }
        }
    }

    fn insert(&mut self, request_id: Uuid, params: P, value: V) {
        if let Some(entry) = self.entries.get_mut(&request_id) {
            *entry = (params, value);
            return;
        }
        if self.cap == 0 {
            return;
        }
        while self.order.len() >= self.cap {
            if let Some(oldest) = self.order.pop_front() {
                self.entries.remove(&oldest);
            }
        }
        self.order.push_back(request_id);
        self.entries.insert(request_id, (params, value));
    }
}

fn poisoned_safe_off_snapshot(reason: StopReason) -> SessionSnapshot {
    let mut snap = SessionSnapshot::initial_off(POLICY_VERSION, String::new());
    snap.state = SessionState::SafeOff;
    snap.os_flags.indicator_healthy = false;
    snap.stop_reason = Some(reason);
    snap
}

fn os_state_severity(state: OsState) -> u8 {
    match state {
        OsState::Active => 0,
        OsState::Suspended => 1,
        OsState::Locked => 2,
        OsState::Disconnected => 3,
        OsState::LoggedOff => 4,
        OsState::Unavailable => 5,
    }
}

fn most_restrictive_os_state(a: OsState, b: OsState) -> OsState {
    if os_state_severity(a) >= os_state_severity(b) {
        a
    } else {
        b
    }
}

struct ConsentInner {
    snapshot: SessionSnapshot,
    policy: PolicyConfig,
    policy_corrupted: bool,
    pending_preview: Option<ConsentPreview>,
    req_cache: IdempotencyCache<RequestSessionParams, ConsentPreview>,
    confirm_cache: IdempotencyCache<Uuid, SessionSnapshot>,
    pause_cache: IdempotencyCache<Uuid, SessionSnapshot>,
    resume_cache: IdempotencyCache<Uuid, SessionSnapshot>,
    stop_cache: IdempotencyCache<(Uuid, StopReason), SessionSnapshot>,
}

impl ConsentInner {
    fn is_policy_ok(&self) -> bool {
        !self.policy_corrupted && self.policy.verify_integrity().is_ok()
    }

    fn is_already_ended(&self) -> bool {
        matches!(
            self.snapshot.state,
            SessionState::Off | SessionState::SafeOff
        ) && self.snapshot.ended_at_ms.is_some()
    }

    fn transition_to_safe_off(&mut self, now_ms: u64, reason: StopReason) -> SessionSnapshot {
        self.pending_preview = None;
        let preserve_end = self.is_already_ended();
        self.snapshot.state = SessionState::SafeOff;
        self.snapshot.mode = ConsentMode::Off;
        if !preserve_end {
            self.snapshot.ended_at_ms = Some(now_ms);
            self.snapshot.stop_reason = Some(reason);
        }
        self.snapshot.last_heartbeat_ms = now_ms;
        self.snapshot.clone()
    }

    fn transition_to_off(&mut self, now_ms: u64, reason: StopReason) -> SessionSnapshot {
        self.pending_preview = None;
        let preserve_end = self.is_already_ended();
        // Transição lógica Stopping -> Off concluída atomicamente sob Mutex.
        self.snapshot.state = SessionState::Off;
        self.snapshot.mode = ConsentMode::Off;
        if !preserve_end {
            self.snapshot.ended_at_ms = Some(now_ms);
            self.snapshot.stop_reason = Some(reason);
        }
        self.snapshot.last_heartbeat_ms = now_ms;
        self.snapshot.clone()
    }

    fn has_live_session_or_preview(&self) -> bool {
        matches!(
            self.snapshot.state,
            SessionState::ConsentPending | SessionState::ActiveMetadata | SessionState::Paused
        )
    }

    fn ensure_policy_and_os_active(&mut self, now_ms: u64) -> Result<(), DomainError> {
        if !self.is_policy_ok() {
            if self.has_live_session_or_preview() {
                self.transition_to_safe_off(now_ms, StopReason::PolicyFailure);
            }
            return Err(DomainError::policy_unavailable(
                "política indisponível ou corrompida",
            ));
        }

        match self.snapshot.os_flags.to_effective_os_state() {
            OsState::Active => Ok(()),
            OsState::Unavailable => {
                if self.has_live_session_or_preview() {
                    self.transition_to_safe_off(now_ms, StopReason::IndicatorFailure);
                }
                Err(DomainError::policy_unavailable(
                    "indicador de consentimento indisponível",
                ))
            }
            _ => {
                if self.has_live_session_or_preview() {
                    self.transition_to_safe_off(now_ms, StopReason::SessionLocked);
                }
                Err(DomainError::locked(
                    "sistema bloqueado ou indisponível para autorizar operação",
                ))
            }
        }
    }
}

/// Gerenciador thread-safe da máquina de estados de consentimento (`ADR-003`).
pub struct ConsentManager<C: MonotonicClock> {
    clock: C,
    inner: Mutex<ConsentInner>,
    event_gate: RwLock<()>,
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
            req_cache: IdempotencyCache::new(MAX_IDEMPOTENCY_ENTRIES),
            confirm_cache: IdempotencyCache::new(MAX_IDEMPOTENCY_ENTRIES),
            pause_cache: IdempotencyCache::new(MAX_IDEMPOTENCY_ENTRIES),
            resume_cache: IdempotencyCache::new(MAX_IDEMPOTENCY_ENTRIES),
            stop_cache: IdempotencyCache::new(MAX_IDEMPOTENCY_ENTRIES),
        };
        Self {
            clock,
            inner: Mutex::new(inner),
            event_gate: RwLock::new(()),
        }
    }

    fn drain_event_gate(&self) {
        let _guard = self.event_gate.write().unwrap_or_else(|e| e.into_inner());
    }

    /// Executa `f` sob barreira de leitura apenas se a sessão `session_id` continuar
    /// em [`SessionState::ActiveMetadata`].
    ///
    /// Transições que saem de `ActiveMetadata` (`pause`, `stop`, `handle_os_event`,
    /// `force_safe_off`, `tick_expiration` e `update_policy`) adquirem e soltam a escrita
    /// desta barreira **após** liberar `self.inner`, drenando qualquer despacho em voo
    /// antes de retornar (`AC04`). A closure `f` nunca deve chamar métodos que adquiram
    /// escrita em `event_gate`.
    pub fn dispatch_if_active<F>(&self, session_id: Uuid, f: F) -> bool
    where
        F: FnOnce(),
    {
        let _gate = self.event_gate.read().unwrap_or_else(|e| e.into_inner());
        let snap = self.snapshot();
        if snap.state == SessionState::ActiveMetadata && snap.session_id == Some(session_id) {
            f();
            true
        } else {
            false
        }
    }

    fn lock_inner(&self) -> Result<std::sync::MutexGuard<'_, ConsentInner>, DomainError> {
        self.inner
            .lock()
            .map_err(|_| DomainError::policy_unavailable("estado de consentimento indisponível"))
    }

    /// Retorna o snapshot atual da sessão (em caso de mutex envenenado, `SafeOff` fail-closed).
    #[must_use]
    pub fn snapshot(&self) -> SessionSnapshot {
        match self.inner.lock() {
            Ok(inner) => inner.snapshot.clone(),
            Err(_) => poisoned_safe_off_snapshot(StopReason::PolicyFailure),
        }
    }

    /// Retorna as flags atuais de ciclo de vida do SO.
    #[must_use]
    pub fn os_flags(&self) -> OsFlags {
        match self.inner.lock() {
            Ok(inner) => inner.snapshot.os_flags,
            Err(_) => OsFlags {
                indicator_healthy: false,
                ..OsFlags::default()
            },
        }
    }

    /// Retorna o [`OsState`] efetivo derivado das flags atuais.
    #[must_use]
    pub fn effective_os_state(&self) -> OsState {
        self.os_flags().to_effective_os_state()
    }

    /// Indica se a política atual está íntegra e não marcada como corrompida.
    #[must_use]
    pub fn is_policy_healthy(&self) -> bool {
        match self.inner.lock() {
            Ok(inner) => inner.is_policy_ok(),
            Err(_) => false,
        }
    }

    /// Retorna uma cópia da configuração de política atual.
    #[must_use]
    pub fn policy(&self) -> PolicyConfig {
        match self.inner.lock() {
            Ok(inner) => inner.policy.clone(),
            Err(_) => PolicyConfig::corrupted(),
        }
    }

    /// Solicita preview de sessão de metadados (idempotente por `request_id`).
    pub fn request_session(
        &self,
        request_id: Uuid,
        mode: ConsentMode,
        raw_app_keys: Vec<String>,
        duration: AllowedDurationMinutes,
    ) -> Result<ConsentPreview, DomainError> {
        let mut inner = self.lock_inner()?;
        let now = self.clock.now_ms();
        let params = RequestSessionParams {
            mode,
            raw_app_keys: raw_app_keys.clone(),
            duration,
        };

        if let Some(cached) = inner.req_cache.lookup(&request_id, &params)? {
            inner.ensure_policy_and_os_active(now)?;
            if inner.snapshot.state != SessionState::ConsentPending {
                return Err(DomainError::consent_required(
                    "pedido de consentimento não está mais pendente",
                ));
            }
            if inner.pending_preview.as_ref().map(|p| p.preview_id) != Some(cached.preview_id) {
                return Err(DomainError::consent_required(
                    "preview de consentimento não corresponde ao pedido pendente",
                ));
            }
            if now >= cached.expires_at_ms {
                inner.transition_to_off(now, StopReason::Expired);
                return Err(DomainError::session_expired(
                    "preview de consentimento expirado",
                ));
            }
            if cached.policy_scope_sha256 != inner.policy.scope_hash() {
                inner.transition_to_off(now, StopReason::ScopeChanged);
                return Err(DomainError::denied_scope(
                    "escopo de política alterado; solicite novo consentimento",
                ));
            }
            return Ok(cached);
        }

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
            match classify_app(&raw) {
                AppClassification::HardDenied(_) => {
                    return Err(DomainError::denied_scope(
                        "aplicativo pertencente a categoria bloqueada",
                    ));
                }
                AppClassification::Uncertain => {
                    return Err(DomainError::denied_scope(
                        "aplicativo com classificação incerta negado por padrão",
                    ));
                }
                AppClassification::KnownSafe => {}
            }
            if !inner.policy.allows_normalized_key(&normalized) {
                return Err(DomainError::denied_scope(
                    "aplicativo não autorizado pela política vigente",
                ));
            }
            allowed_app_ids.insert(OpaqueAppId::from_normalized_key(&normalized));
        }

        let preview = ConsentPreview {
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
        inner.snapshot.session_id = None;
        inner.snapshot.consent_id = None;
        inner.snapshot.allowed_app_ids = allowed_app_ids;
        inner.snapshot.planned_ms = duration.as_ms();
        inner.snapshot.started_at_ms = None;
        inner.snapshot.expires_at_ms = 0;
        inner.snapshot.ended_at_ms = None;
        inner.snapshot.policy_version = inner.policy.policy_version.clone();
        inner.snapshot.policy_scope_sha256 = inner.policy.scope_hash();
        inner.snapshot.last_heartbeat_ms = now;
        inner.snapshot.stop_reason = None;
        inner.req_cache.insert(request_id, params, preview.clone());

        Ok(preview)
    }

    /// Confirma o preview de consentimento e ativa `ACTIVE_METADATA`.
    pub fn confirm(
        &self,
        request_id: Uuid,
        preview_id: Uuid,
    ) -> Result<SessionSnapshot, DomainError> {
        let mut inner = self.lock_inner()?;
        let now = self.clock.now_ms();

        if let Some(cached) = inner.confirm_cache.lookup(&request_id, &preview_id)? {
            let was_active = inner.snapshot.state == SessionState::ActiveMetadata;
            if let Err(err) = inner.ensure_policy_and_os_active(now) {
                let left_active =
                    was_active && inner.snapshot.state != SessionState::ActiveMetadata;
                drop(inner);
                if left_active {
                    self.drain_event_gate();
                }
                return Err(err);
            }
            if inner.snapshot.state != SessionState::ActiveMetadata
                || inner.snapshot.session_id != cached.session_id
            {
                return Err(DomainError::consent_required(
                    "sessão confirmada não está mais ativa",
                ));
            }
            if now >= inner.snapshot.expires_at_ms {
                inner.transition_to_off(now, StopReason::Expired);
                drop(inner);
                self.drain_event_gate();
                return Err(DomainError::session_expired("sessão expirada"));
            }
            if inner.snapshot.policy_scope_sha256 != inner.policy.scope_hash() {
                inner.transition_to_off(now, StopReason::ScopeChanged);
                drop(inner);
                self.drain_event_gate();
                return Err(DomainError::denied_scope(
                    "escopo alterado exige novo consentimento",
                ));
            }
            return Ok(cached);
        }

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
        inner
            .confirm_cache
            .insert(request_id, preview_id, snapshot.clone());
        Ok(snapshot)
    }

    /// Pausa uma sessão ativa (`ACTIVE_METADATA` → `PAUSED`).
    pub fn pause(
        &self,
        request_id: Uuid,
        session_id: Uuid,
    ) -> Result<SessionSnapshot, DomainError> {
        let mut inner = self.lock_inner()?;
        let now = self.clock.now_ms();

        if let Some(cached) = inner.pause_cache.lookup(&request_id, &session_id)? {
            inner.ensure_policy_and_os_active(now)?;
            if inner.snapshot.state == SessionState::Paused
                && inner.snapshot.session_id == Some(session_id)
            {
                if now >= inner.snapshot.expires_at_ms {
                    inner.transition_to_off(now, StopReason::Expired);
                    return Err(DomainError::session_expired("sessão expirada"));
                }
                return Ok(cached);
            }
            if inner.snapshot.state == SessionState::ActiveMetadata {
                return Err(DomainError::invalid_input(
                    "request_id de pausa já consumido em transição anterior",
                ));
            }
            return Err(DomainError::consent_required(
                "sessão pausada não está mais vigente",
            ));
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

        if now >= inner.snapshot.expires_at_ms {
            inner.transition_to_off(now, StopReason::Expired);
            drop(inner);
            self.drain_event_gate();
            return Err(DomainError::session_expired("sessão expirada"));
        }

        inner.snapshot.state = SessionState::Paused;
        inner.snapshot.last_heartbeat_ms = now;
        let snapshot = inner.snapshot.clone();
        inner
            .pause_cache
            .insert(request_id, session_id, snapshot.clone());
        drop(inner);
        self.drain_event_gate();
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
        let now = self.clock.now_ms();

        if let Some(cached) = inner.resume_cache.lookup(&request_id, &session_id)? {
            let was_active = inner.snapshot.state == SessionState::ActiveMetadata;
            if let Err(err) = inner.ensure_policy_and_os_active(now) {
                let left_active =
                    was_active && inner.snapshot.state != SessionState::ActiveMetadata;
                drop(inner);
                if left_active {
                    self.drain_event_gate();
                }
                return Err(err);
            }
            if inner.snapshot.state != SessionState::ActiveMetadata
                || inner.snapshot.session_id != Some(session_id)
            {
                return Err(DomainError::consent_required(
                    "sessão retomada não está mais ativa",
                ));
            }
            if now >= inner.snapshot.expires_at_ms {
                inner.transition_to_off(now, StopReason::Expired);
                drop(inner);
                self.drain_event_gate();
                return Err(DomainError::session_expired("sessão expirada"));
            }
            if inner.snapshot.policy_scope_sha256 != inner.policy.scope_hash() {
                inner.transition_to_off(now, StopReason::ScopeChanged);
                drop(inner);
                self.drain_event_gate();
                return Err(DomainError::denied_scope(
                    "escopo alterado exige novo consentimento",
                ));
            }
            return Ok(cached);
        }

        inner.ensure_policy_and_os_active(now)?;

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
        inner
            .resume_cache
            .insert(request_id, session_id, snapshot.clone());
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
        let params = (session_id, reason);
        if let Some(cached) = inner.stop_cache.lookup(&request_id, &params)? {
            if inner.has_live_session_or_preview() {
                return Err(DomainError::invalid_input(
                    "request_id de encerramento pertence a sessão anterior",
                ));
            }
            if inner.snapshot.session_id != cached.session_id {
                return Err(DomainError::invalid_input(
                    "request_id de encerramento pertence a sessão anterior",
                ));
            }
            return Ok(inner.snapshot.clone());
        }

        if !inner.has_live_session_or_preview() {
            return Err(DomainError::consent_required(
                "nenhuma sessão ativa, pausada ou pendente para encerrar",
            ));
        }

        if inner.snapshot.state == SessionState::ConsentPending {
            let pending_id = inner.pending_preview.as_ref().map(|p| p.preview_id);
            if !session_id.is_nil() && pending_id != Some(session_id) {
                return Err(DomainError::invalid_input(
                    "identificador de preview pendente divergente",
                ));
            }
        } else if inner.snapshot.session_id != Some(session_id) {
            return Err(DomainError::invalid_input(
                "identificador de sessão divergente",
            ));
        }

        let now = self.clock.now_ms();
        let was_active = inner.snapshot.state == SessionState::ActiveMetadata;
        let snapshot = inner.transition_to_off(now, reason);
        inner
            .stop_cache
            .insert(request_id, params, snapshot.clone());
        drop(inner);
        if was_active {
            self.drain_event_gate();
        }
        Ok(snapshot)
    }

    /// Verifica expiração monotônica de sessão ou preview pendente e encerra para `OFF`.
    #[must_use]
    pub fn tick_expiration(&self) -> Option<SessionSnapshot> {
        let mut inner = self.inner.lock().ok()?;
        let now = self.clock.now_ms();
        match inner.snapshot.state {
            SessionState::ConsentPending => {
                let expired = inner
                    .pending_preview
                    .as_ref()
                    .is_none_or(|preview| now >= preview.expires_at_ms);
                if expired {
                    Some(inner.transition_to_off(now, StopReason::Expired))
                } else {
                    None
                }
            }
            SessionState::ActiveMetadata | SessionState::Paused => {
                if now >= inner.snapshot.expires_at_ms {
                    let was_active = inner.snapshot.state == SessionState::ActiveMetadata;
                    let snapshot = inner.transition_to_off(now, StopReason::Expired);
                    drop(inner);
                    if was_active {
                        self.drain_event_gate();
                    }
                    Some(snapshot)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// Aplica evento de ciclo de vida do SO ou falha de indicador/política (fail-closed).
    #[must_use]
    pub fn handle_os_event(&self, event: OsLifecycleEvent) -> SessionSnapshot {
        let Ok(mut inner) = self.inner.lock() else {
            return poisoned_safe_off_snapshot(StopReason::PolicyFailure);
        };
        let now = self.clock.now_ms();
        let was_active = inner.snapshot.state == SessionState::ActiveMetadata;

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
            OsLifecycleEvent::SessionReconnect => {
                // Limpa APENAS `disconnected`; preserva `locked`, `suspended` e `logged_off`.
                inner.snapshot.os_flags.disconnected = false;
                // Nunca retoma automaticamente.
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
                let was_off = inner.snapshot.state == SessionState::Off;
                inner.transition_to_safe_off(now, StopReason::IndicatorFailure);
                if was_off {
                    inner.snapshot.stop_reason = Some(StopReason::IndicatorFailure);
                }
            }
            OsLifecycleEvent::IndicatorRecovered => {
                inner.snapshot.os_flags.indicator_healthy = true;
                // Nunca retoma automaticamente.
            }
            OsLifecycleEvent::PolicyCorrupted => {
                inner.policy_corrupted = true;
                let was_off = inner.snapshot.state == SessionState::Off;
                inner.transition_to_safe_off(now, StopReason::PolicyFailure);
                if was_off {
                    inner.snapshot.stop_reason = Some(StopReason::PolicyFailure);
                }
            }
        }

        let snapshot = inner.snapshot.clone();
        let left_active = was_active && snapshot.state != SessionState::ActiveMetadata;
        drop(inner);
        if left_active {
            self.drain_event_gate();
        }
        snapshot
    }

    /// Força transição imediata para `SAFE_OFF` com o motivo informado.
    #[must_use]
    pub fn force_safe_off(&self, reason: StopReason) -> SessionSnapshot {
        let Ok(mut inner) = self.inner.lock() else {
            return poisoned_safe_off_snapshot(reason);
        };
        let now = self.clock.now_ms();
        let was_active = inner.snapshot.state == SessionState::ActiveMetadata;
        let snapshot = inner.transition_to_safe_off(now, reason);
        drop(inner);
        if was_active {
            self.drain_event_gate();
        }
        snapshot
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
        let was_active = inner.snapshot.state == SessionState::ActiveMetadata;

        if new_policy.verify_integrity().is_err() {
            inner.policy_corrupted = true;
            inner.transition_to_safe_off(now, StopReason::PolicyFailure);
            drop(inner);
            if was_active {
                self.drain_event_gate();
            }
            return Err(DomainError::policy_unavailable(
                "nova política reprovou verificação de integridade",
            ));
        }

        let old_scope = inner.policy.scope_hash();
        let new_scope = new_policy.scope_hash();
        inner.policy = new_policy;
        inner.policy_corrupted = false;
        inner.snapshot.policy_version = inner.policy.policy_version.clone();

        let mut left_active = false;
        if old_scope != new_scope {
            inner.snapshot.policy_scope_sha256 = new_scope;
            if inner.has_live_session_or_preview() {
                inner.transition_to_off(now, StopReason::ScopeChanged);
                left_active = was_active;
            }
        }
        drop(inner);
        if left_active {
            self.drain_event_gate();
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
        if inner.snapshot.state != SessionState::ActiveMetadata
            || inner.snapshot.mode != ConsentMode::Metadata
        {
            return PolicyDecision::Deny {
                reason: ErrorCode::ConsentRequired,
            };
        }
        if snapshot.session_id != inner.snapshot.session_id
            || snapshot.consent_id != inner.snapshot.consent_id
            || snapshot.policy_scope_sha256 != inner.snapshot.policy_scope_sha256
        {
            return PolicyDecision::Deny {
                reason: ErrorCode::ConsentRequired,
            };
        }

        let effective_os_state =
            most_restrictive_os_state(inner.snapshot.os_flags.to_effective_os_state(), os_state);
        match effective_os_state {
            OsState::Active => {}
            OsState::Unavailable => {
                return PolicyDecision::Deny {
                    reason: ErrorCode::PolicyUnavailable,
                };
            }
            _ => {
                return PolicyDecision::Deny {
                    reason: ErrorCode::Locked,
                };
            }
        }

        let effective_now = now_ms.max(self.clock.now_ms());
        if effective_now >= inner.snapshot.expires_at_ms {
            return PolicyDecision::Deny {
                reason: ErrorCode::SessionExpired,
            };
        }

        evaluate_policy(
            &inner.policy,
            &inner.snapshot,
            app_key,
            mode,
            effective_os_state,
            effective_now,
        )
    }
}
