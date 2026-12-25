//! Estado compartilhado do shell Tauri v2 (`S03.3`, `S03.4`, `S03.5`).
//!
//! A UI nunca é autoridade de permissão: toda transição de sessão, evento de SO
//! e checagem de saúde do indicador passa pelo [`ConsentManager`] em Rust.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use second_sight_analysis::{
    DeduplicationKey, DeterministicPatternEngine, FeedbackEntry, InMemoryShortcutCatalog,
    InMemoryTrialService, MarkdownPlanService, ReviewManager,
};
use second_sight_core::{
    AutomationPlan, ConsentManager, DeleteReport, DeleteScope, DomainError, MonotonicClock,
    Opportunity, OpportunityConfidence, OpportunityEvidence, OpportunityStatus, OsLifecycleEvent,
    PolicyConfig, RetentionPolicy, SessionSnapshot, SessionState, StopReason, SystemMonotonicClock,
    KNOWN_SAFE_APP_KEYS, SCHEMA_VERSION,
};
use second_sight_platform::{to_lifecycle_event, SessionEventListener};
use second_sight_storage::{current_utc_iso, Storage};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ipc::insights::PendingExportQueue;
use crate::ipc::privacy_health::{parse_retention, SETTING_RETENTION};

type SessionEventCallback = Arc<dyn Fn(&SessionSnapshot) + Send + Sync>;

struct ListenerSlot {
    generation: u64,
    listener: Option<SessionEventListener>,
}

struct WatchdogHandle {
    stop_signal: Arc<(Mutex<bool>, Condvar)>,
    thread: Option<JoinHandle<()>>,
}

impl WatchdogHandle {
    fn stop(&mut self) {
        let (lock, cvar) = &*self.stop_signal;
        if let Ok(mut guard) = lock.lock() {
            *guard = true;
        }
        cvar.notify_all();
        if let Some(handle) = self.thread.take() {
            if handle.thread().id() != thread::current().id() {
                let _ = handle.join();
            }
        }
    }
}

fn spawn_watchdog<C, F>(
    consent: Arc<ConsentManager<C>>,
    quitting: Arc<AtomicBool>,
    interval: Duration,
    on_refresh: F,
) -> Option<WatchdogHandle>
where
    C: MonotonicClock + 'static,
    F: Fn(&SessionSnapshot) + Send + Sync + 'static,
{
    let stop_signal = Arc::new((Mutex::new(false), Condvar::new()));
    let worker_signal = Arc::clone(&stop_signal);
    let on_refresh = Arc::new(on_refresh);

    let thread = thread::Builder::new()
        .name("second-sight-watchdog".to_owned())
        .spawn(move || {
            let (lock, cvar) = &*worker_signal;
            loop {
                let Ok(stop_guard) = lock.lock() else {
                    break;
                };
                if *stop_guard || quitting.load(Ordering::Acquire) {
                    break;
                }
                let (stop_guard, _) = cvar
                    .wait_timeout(stop_guard, interval)
                    .unwrap_or_else(|e| e.into_inner());
                if *stop_guard || quitting.load(Ordering::Acquire) {
                    break;
                }
                drop(stop_guard);

                let expired = consent.tick_expiration();
                let snapshot = expired.clone().unwrap_or_else(|| consent.snapshot());
                let should_refresh = expired.is_some()
                    || matches!(
                        snapshot.state,
                        SessionState::ActiveMetadata
                            | SessionState::Paused
                            | SessionState::ConsentPending
                    );
                if should_refresh && !quitting.load(Ordering::Acquire) {
                    on_refresh(&snapshot);
                }
            }
        })
        .ok()?;

    Some(WatchdogHandle {
        stop_signal,
        thread: Some(thread),
    })
}

fn handle_listener_fatal_shared(
    generation: u64,
    listener_slot: &Mutex<ListenerSlot>,
    listener_healthy: &AtomicBool,
    consent: &ConsentManager<SharedClock>,
    quitting: &AtomicBool,
    on_event: &(dyn Fn(&SessionSnapshot) + Send + Sync),
) {
    let (is_current, dead_listener) = match listener_slot.lock() {
        Ok(mut guard) => {
            if guard.generation == generation {
                listener_healthy.store(false, Ordering::Release);
                (true, guard.listener.take())
            } else {
                (false, None)
            }
        }
        Err(_) => {
            listener_healthy.store(false, Ordering::Release);
            (true, None)
        }
    };

    if !is_current {
        return;
    }

    let snapshot = consent.force_safe_off(StopReason::SensorError);
    drop(dead_listener);
    if !quitting.load(Ordering::Acquire) {
        on_event(&snapshot);
    }
}

/// Relógio monotônico compartilhável entre `ConsentManager` e sensores.
#[derive(Clone)]
pub struct SharedClock(pub Arc<SystemMonotonicClock>);

impl SharedClock {
    #[must_use]
    pub fn new() -> (Self, Arc<SystemMonotonicClock>) {
        let clock = Arc::new(SystemMonotonicClock::new());
        (Self(Arc::clone(&clock)), clock)
    }
}

impl MonotonicClock for SharedClock {
    fn now_ms(&self) -> u64 {
        self.0.now_ms()
    }
}

/// DTO redigido com o estado atual do indicador na bandeja (`System Tray`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrayStatusDto {
    pub state: SessionState,
    pub label: String,
    pub remaining_seconds: u64,
    pub indicator_healthy: bool,
}

/// Estado global gerenciado pelo Tauri via `app.manage(AppState::new())`.
pub struct AppState {
    pub consent: Arc<ConsentManager<SharedClock>>,
    pub clock: Arc<SystemMonotonicClock>,
    pub storage: Arc<Storage>,
    pub storage_is_file_backed: bool,
    pub pattern_engine: Mutex<DeterministicPatternEngine>,
    pub review_manager: Mutex<ReviewManager>,
    pub shortcut_catalog: Arc<InMemoryShortcutCatalog>,
    pub trial_service: Mutex<InMemoryTrialService>,
    pub plan_service: Arc<MarkdownPlanService>,
    pub plans_store: Mutex<Vec<AutomationPlan>>,
    pub(crate) pending_exports: Mutex<PendingExportQueue>,
    pub opp_sessions: Mutex<BTreeMap<Uuid, Uuid>>,
    listener: Arc<Mutex<ListenerSlot>>,
    listener_healthy: Arc<AtomicBool>,
    on_event_cb: Mutex<Option<SessionEventCallback>>,
    watchdog: Mutex<Option<WatchdogHandle>>,
    tray_healthy: AtomicBool,
    quitting: Arc<AtomicBool>,
    #[cfg(test)]
    fail_listener_start: AtomicBool,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for AppState {
    fn drop(&mut self) {
        self.quitting.store(true, Ordering::Release);
        self.stop_watchdog();
        self.stop_listener();
    }
}

impl AppState {
    /// Inicializa o estado com `ConsentManager` em `OFF` e política carregando
    /// apenas o catálogo positivo padrão (`KNOWN_SAFE_APP_KEYS`).
    ///
    /// Tenta abrir o banco SQLite WAL com ACL Win32 em `%LOCALAPPDATA%\SecondSight\data\second_sight.db`;
    /// apenas em caso de falha recai para armazenamento em memória (`storage_is_file_backed = false`).
    #[must_use]
    pub fn new() -> Self {
        let (storage, storage_is_file_backed) = match Storage::open_default() {
            Ok(file_storage) => (Arc::new(file_storage), true),
            Err(_) => (
                Arc::new(
                    Storage::open_in_memory().expect("falha ao inicializar armazenamento local"),
                ),
                false,
            ),
        };
        Self::with_storage(storage, storage_is_file_backed)
    }

    /// Inicializa o estado isolado em memória (para testes unitários).
    #[must_use]
    pub fn new_in_memory() -> Self {
        let storage =
            Arc::new(Storage::open_in_memory().expect("falha ao inicializar armazenamento local"));
        Self::with_storage(storage, false)
    }

    /// Inicializa o estado com uma instância explícita de [`Storage`],
    /// aplicando retenção automática configurada (`AC18`/`AC22`) e
    /// reidratando revisões/feedback persistidos (`AC12`).
    #[must_use]
    pub fn with_storage(storage: Arc<Storage>, storage_is_file_backed: bool) -> Self {
        let (shared_clock, clock) = SharedClock::new();
        let allowed_keys: BTreeSet<String> = KNOWN_SAFE_APP_KEYS
            .iter()
            .map(|key| (*key).to_owned())
            .collect();
        let policy = PolicyConfig::new(allowed_keys);
        let consent = Arc::new(ConsentManager::new(shared_clock, policy));

        let state = Self {
            consent,
            clock,
            storage,
            storage_is_file_backed,
            pattern_engine: Mutex::new(DeterministicPatternEngine::new()),
            review_manager: Mutex::new(ReviewManager::new()),
            shortcut_catalog: Arc::new(InMemoryShortcutCatalog::with_seed()),
            trial_service: Mutex::new(InMemoryTrialService::new()),
            plan_service: Arc::new(MarkdownPlanService::new()),
            plans_store: Mutex::new(Vec::new()),
            pending_exports: Mutex::new(PendingExportQueue::new()),
            opp_sessions: Mutex::new(BTreeMap::new()),
            listener: Arc::new(Mutex::new(ListenerSlot {
                generation: 0,
                listener: None,
            })),
            listener_healthy: Arc::new(AtomicBool::new(false)),
            on_event_cb: Mutex::new(None),
            watchdog: Mutex::new(None),
            tray_healthy: AtomicBool::new(true),
            quitting: Arc::new(AtomicBool::new(false)),
            #[cfg(test)]
            fail_listener_start: AtomicBool::new(false),
        };
        let _ = state.apply_configured_retention(None);
        state.reload_persisted_reviews();
        state
    }

    /// Aplica a política de retenção salva em `settings` (`"retention_policy"`,
    /// padrão `Days30` conforme `ADR-002`).
    ///
    /// - Se `EndOfSession` e `ended_session` for `Some(sid)`, limpa apenas aquela sessão.
    /// - Se `EndOfSession` e `ended_session` for `None`, limpa todas as sessões já
    ///   encerradas (`ended_at.is_some()`), somando contadores no `DeleteReport`.
    /// - Se `Days1`/`Days7`/`Days30`, aplica corte temporal.
    /// - Invalida `pending_exports` se qualquer item for removido.
    pub fn apply_configured_retention(
        &self,
        ended_session: Option<Uuid>,
    ) -> Result<DeleteReport, DomainError> {
        let raw = self.storage.get_setting(SETTING_RETENTION)?;
        let policy = parse_retention(raw.as_deref());
        let now = current_utc_iso();

        let report = if policy == RetentionPolicy::EndOfSession {
            if let Some(sid) = ended_session {
                self.storage
                    .apply_retention(RetentionPolicy::EndOfSession, &now, Some(sid))?
            } else {
                let sessions = self.storage.list_sessions()?;
                let mut deleted_intervals = 0u64;
                let mut deleted_aggregates = 0u64;
                let mut deleted_opportunities = 0u64;
                let mut wal_checkpointed = true;
                for session in sessions {
                    if session.ended_at.is_some() {
                        let r = self.storage.apply_retention(
                            RetentionPolicy::EndOfSession,
                            &now,
                            Some(session.id),
                        )?;
                        deleted_intervals = deleted_intervals.saturating_add(r.deleted_intervals);
                        deleted_aggregates =
                            deleted_aggregates.saturating_add(r.deleted_aggregates);
                        deleted_opportunities =
                            deleted_opportunities.saturating_add(r.deleted_opportunities);
                        wal_checkpointed &= r.wal_checkpointed;
                    }
                }
                DeleteReport {
                    scope: DeleteScope::OlderThanDays { days: 0 },
                    deleted_sessions: 0,
                    deleted_intervals,
                    deleted_aggregates,
                    deleted_opportunities,
                    wal_checkpointed,
                    completed_at: now,
                }
            }
        } else {
            self.storage.apply_retention(policy, &now, None)?
        };

        if report.deleted_sessions > 0
            || report.deleted_intervals > 0
            || report.deleted_aggregates > 0
            || report.deleted_opportunities > 0
        {
            if let Ok(mut pending) = self.pending_exports.lock() {
                pending.clear();
            }
        }

        Ok(report)
    }

    /// Reidrata revisões/feedback persistidos do SQLite no `ReviewManager` e no
    /// `DeterministicPatternEngine`, preservando notas e supressões entre reinicializações.
    pub fn reload_persisted_reviews(&self) {
        let Ok(reviews) = self.storage.list_persisted_reviews() else {
            return;
        };
        if reviews.is_empty() {
            return;
        }

        // Recupera `dedup_key` e evidências reais para sessões que ainda possuem intervalos.
        let session_ids: BTreeSet<Uuid> = reviews.iter().map(|r| r.session_id).collect();
        let probe_engine = DeterministicPatternEngine::new().with_max_suggestions(usize::MAX);
        let mut live_by_opp_id: BTreeMap<Uuid, (DeduplicationKey, Opportunity)> = BTreeMap::new();
        for sid in session_ids {
            if let Ok(intervals) = self.storage.list_intervals(sid) {
                if !intervals.is_empty() {
                    if let Ok(evaluated) = probe_engine.evaluate_with_keys(sid, 1, &intervals) {
                        for (dedup_key, opp) in evaluated {
                            live_by_opp_id.insert(opp.id, (dedup_key, opp));
                        }
                    }
                }
            }
        }

        let Ok(review_guard) = self.review_manager.lock() else {
            return;
        };
        let Ok(mut engine_guard) = self.pattern_engine.lock() else {
            return;
        };
        let mut opp_sessions_guard = self.opp_sessions.lock().ok();

        for rev in reviews {
            let confidence = match rev.confidence.as_str() {
                "confirmed" => OpportunityConfidence::Confirmed,
                "medium" => OpportunityConfidence::Medium,
                _ => OpportunityConfidence::Low,
            };
            let status = match rev.status.as_str() {
                "candidate" => OpportunityStatus::Candidate,
                "actionable" => OpportunityStatus::Actionable,
                "dismissed" => OpportunityStatus::Dismissed,
                "trial" => OpportunityStatus::Trial,
                "measured" => OpportunityStatus::Measured,
                "archived" => OpportunityStatus::Archived,
                _ => OpportunityStatus::NeedsConfirmation,
            };

            let (dedup_key, opp) = match live_by_opp_id.get(&rev.opportunity_id) {
                Some((key, live_opp)) => {
                    let mut restored = live_opp.clone();
                    restored.hypothesis = rev.hypothesis;
                    restored.confidence = confidence;
                    restored.status = status;
                    (Some(key.clone()), restored)
                }
                None => {
                    let restored = Opportunity {
                        schema_version: SCHEMA_VERSION,
                        id: rev.opportunity_id,
                        session_id: rev.session_id,
                        rule_key: rev.rule_key,
                        rule_version: rev.rule_version,
                        kind: "persisted_review".to_owned(),
                        hypothesis: rev.hypothesis,
                        confidence,
                        status,
                        evidence: OpportunityEvidence {
                            id: Uuid::nil(),
                            observation_kind: "persisted_review".to_owned(),
                            interval_ids: Vec::new(),
                            count: 0,
                            window_ms: 0,
                            coverage_bps: 0,
                            bounded_range: String::new(),
                        },
                        limitation: "O que não sabemos: apenas metadados persistidos; intervalos brutos podem ter expirado.".to_owned(),
                        next_action: String::new(),
                        created_at: rev.updated_at.clone(),
                    };
                    (None, restored)
                }
            };

            let feedback = FeedbackEntry {
                opportunity_id: rev.opportunity_id,
                verdict: rev.verdict,
                note: rev.note,
                updated_at: rev.updated_at,
            };
            let _ = review_guard.restore_entry(dedup_key, opp, feedback);
            if let Some(map) = opp_sessions_guard.as_mut() {
                map.insert(rev.opportunity_id, rev.session_id);
            }
        }

        let _ = review_guard.apply_to_engine(&mut engine_guard);
    }

    /// Limpa todo o estado efêmero em memória de insights, revisões, ensaios,
    /// planos rascunhados e previews de exportação pendentes (`AC17`).
    pub fn clear_all_ephemeral_insights(&self) {
        if let Ok(mut guard) = self.review_manager.lock() {
            *guard = ReviewManager::new();
        }
        if let Ok(mut guard) = self.trial_service.lock() {
            *guard = InMemoryTrialService::new();
        }
        if let Ok(mut guard) = self.plans_store.lock() {
            guard.clear();
        }
        if let Ok(mut guard) = self.pending_exports.lock() {
            guard.clear();
        }
        if let Ok(mut guard) = self.pattern_engine.lock() {
            *guard = DeterministicPatternEngine::new();
        }
        if let Ok(mut guard) = self.opp_sessions.lock() {
            guard.clear();
        }
    }

    /// Invalida todos os previews de exportação pendentes e limpa estado efêmero
    /// associado a uma sessão removida (`AC17`).
    ///
    /// Fail-closed: como `ReviewManager` e `InMemoryTrialService` não expõem
    /// remoção granular por sessão, qualquer sessão excluída também reinicia
    /// esses caches e o motor de padrões para evitar resíduos em memória.
    pub fn clear_session_ephemeral_insights(&self, session_id: Uuid) {
        if let Ok(mut guard) = self.pending_exports.lock() {
            guard.clear();
        }
        let removed_opps: BTreeSet<Uuid> = if let Ok(mut map) = self.opp_sessions.lock() {
            let ids: BTreeSet<Uuid> = map
                .iter()
                .filter_map(|(opp_id, sid)| (*sid == session_id).then_some(*opp_id))
                .collect();
            for id in &ids {
                map.remove(id);
            }
            ids
        } else {
            BTreeSet::new()
        };
        if let Ok(mut plans) = self.plans_store.lock() {
            if removed_opps.is_empty() {
                plans.clear();
            } else {
                plans.retain(|p| !removed_opps.contains(&p.task_id));
            }
        }
        if let Ok(mut guard) = self.review_manager.lock() {
            *guard = ReviewManager::new();
        }
        if let Ok(mut guard) = self.trial_service.lock() {
            *guard = InMemoryTrialService::new();
        }
        if let Ok(mut guard) = self.pattern_engine.lock() {
            *guard = DeterministicPatternEngine::new();
        }
    }

    /// Indica se o listener Win32 de eventos de sessão e energia está saudável (`B1`).
    #[must_use]
    pub fn is_listener_healthy(&self) -> bool {
        self.listener_healthy.load(Ordering::Acquire)
    }

    /// Inicia o listener Win32 (`WM_WTSSESSION_CHANGE` + `WM_POWERBROADCAST`).
    /// Qualquer falha de inicialização aciona `SAFE_OFF` (`StopReason::SensorError`)
    /// e notifica `on_event_after_apply` para atualizar imediatamente o tray (`B1`).
    pub fn start_session_listener<F>(&self, on_event_after_apply: F)
    where
        F: Fn(&SessionSnapshot) + Send + Sync + 'static,
    {
        let cb: SessionEventCallback = Arc::new(on_event_after_apply);
        if let Ok(mut guard) = self.on_event_cb.lock() {
            *guard = Some(cb);
        }
        let _ = self.ensure_session_listener();
    }

    /// Garante que o listener Win32 esteja ativo e saudável, recriando-o caso tenha
    /// falhado ou morrido (`B1`). Em caso de falha, força `SAFE_OFF` e notifica o tray.
    pub fn ensure_session_listener(&self) -> Result<(), DomainError> {
        let on_event = match self.on_event_cb.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => {
                self.listener_healthy.store(false, Ordering::Release);
                let _ = self.consent.force_safe_off(StopReason::SensorError);
                return Err(DomainError::policy_unavailable(
                    "callback do listener de sessão indisponível",
                ));
            }
        };
        let Some(on_event) = on_event else {
            self.listener_healthy.store(false, Ordering::Release);
            let _ = self.consent.force_safe_off(StopReason::SensorError);
            return Err(DomainError::policy_unavailable(
                "listener de eventos do sistema não configurado",
            ));
        };

        let Ok(mut guard) = self.listener.lock() else {
            self.listener_healthy.store(false, Ordering::Release);
            let snapshot = self.consent.force_safe_off(StopReason::SensorError);
            if !self.is_quitting() {
                on_event(&snapshot);
            }
            return Err(DomainError::policy_unavailable(
                "estado do listener de sessão indisponível",
            ));
        };

        if guard.listener.is_some() && self.listener_healthy.load(Ordering::Acquire) {
            return Ok(());
        }

        if self.is_quitting() {
            return Err(DomainError::policy_unavailable(
                "aplicativo em encerramento",
            ));
        }

        let old_listener = guard.listener.take();

        #[cfg(test)]
        if self.fail_listener_start.load(Ordering::Acquire) {
            self.listener_healthy.store(false, Ordering::Release);
            let snapshot = self.consent.force_safe_off(StopReason::SensorError);
            drop(guard);
            drop(old_listener);
            if !self.is_quitting() {
                on_event(&snapshot);
            }
            return Err(DomainError::policy_unavailable(
                "falha ao iniciar listener de eventos do sistema",
            ));
        }

        guard.generation = guard.generation.wrapping_add(1);
        let generation = guard.generation;

        let consent_ev = Arc::clone(&self.consent);
        let consent_fatal = Arc::clone(&self.consent);
        let quitting_ev = Arc::clone(&self.quitting);
        let quitting_fatal = Arc::clone(&self.quitting);
        let listener_slot = Arc::clone(&self.listener);
        let healthy_flag = Arc::clone(&self.listener_healthy);
        let on_event_ev = Arc::clone(&on_event);
        let on_event_fatal = Arc::clone(&on_event);

        match SessionEventListener::start_with_fatal(
            move |ev| {
                let snapshot = consent_ev.handle_os_event(to_lifecycle_event(ev));
                if !quitting_ev.load(Ordering::Acquire) {
                    on_event_ev(&snapshot);
                }
            },
            move || {
                handle_listener_fatal_shared(
                    generation,
                    &listener_slot,
                    &healthy_flag,
                    &consent_fatal,
                    &quitting_fatal,
                    &*on_event_fatal,
                );
            },
        ) {
            Ok(listener) => {
                guard.listener = Some(listener);
                self.listener_healthy.store(true, Ordering::Release);
                drop(guard);
                drop(old_listener);
                Ok(())
            }
            Err(_) => {
                self.listener_healthy.store(false, Ordering::Release);
                let snapshot = self.consent.force_safe_off(StopReason::SensorError);
                drop(guard);
                drop(old_listener);
                if !self.is_quitting() {
                    on_event(&snapshot);
                }
                Err(DomainError::policy_unavailable(
                    "falha ao iniciar listener de eventos do sistema",
                ))
            }
        }
    }

    /// Inicia o watchdog cooperativo de expiração e refresh do indicador com intervalo de 1 s (`B2`).
    pub fn start_watchdog<F>(&self, on_refresh: F)
    where
        F: Fn(&SessionSnapshot) + Send + Sync + 'static,
    {
        self.start_watchdog_with_interval(Duration::from_secs(1), on_refresh);
    }

    /// Inicia o watchdog cooperativo com intervalo configurável (`B2`).
    pub fn start_watchdog_with_interval<F>(&self, interval: Duration, on_refresh: F)
    where
        F: Fn(&SessionSnapshot) + Send + Sync + 'static,
    {
        let Ok(mut guard) = self.watchdog.lock() else {
            return;
        };
        if guard.is_some() || self.is_quitting() {
            return;
        }

        if let Some(handle) = spawn_watchdog(
            Arc::clone(&self.consent),
            Arc::clone(&self.quitting),
            interval,
            on_refresh,
        ) {
            *guard = Some(handle);
        }
    }

    fn stop_watchdog(&self) {
        let handle = self.watchdog.lock().ok().and_then(|mut guard| guard.take());
        if let Some(mut handle) = handle {
            handle.stop();
        }
    }

    fn stop_listener(&self) {
        self.listener_healthy.store(false, Ordering::Release);
        let listener = self
            .listener
            .lock()
            .ok()
            .and_then(|mut guard| guard.listener.take());
        if let Some(listener) = listener {
            listener.stop();
        }
    }

    /// Marca falha no indicador (`System Tray`), forçando `SAFE_OFF` (`AC06`).
    pub fn mark_indicator_failed(&self) -> SessionSnapshot {
        self.tray_healthy.store(false, Ordering::Release);
        self.consent
            .handle_os_event(OsLifecycleEvent::IndicatorFailed)
    }

    /// Marca que o indicador foi criado/atualizado com sucesso.
    pub fn mark_indicator_healthy(&self) {
        self.tray_healthy.store(true, Ordering::Release);
    }

    /// Indica se o processo está em encerramento explícito solicitado pelo usuário.
    #[must_use]
    pub fn is_quitting(&self) -> bool {
        self.quitting.load(Ordering::Acquire)
    }

    /// Prepara o desligamento limpo do app (`Sair` no tray): encerra sessão ativa
    /// e interrompe o listener de eventos do SO.
    pub fn shutdown_for_quit(&self) {
        self.quitting.store(true, Ordering::Release);
        let snapshot = self.consent.snapshot();
        match snapshot.state {
            SessionState::ActiveMetadata | SessionState::Paused => {
                if let Some(session_id) = snapshot.session_id {
                    if self
                        .consent
                        .stop(Uuid::new_v4(), session_id, StopReason::UserStopped)
                        .is_err()
                    {
                        let _ = self.consent.force_safe_off(StopReason::UserStopped);
                    }
                } else {
                    let _ = self.consent.force_safe_off(StopReason::UserStopped);
                }
            }
            SessionState::ConsentPending => {
                let _ = self
                    .consent
                    .stop(Uuid::new_v4(), Uuid::nil(), StopReason::UserStopped);
            }
            _ => {}
        }

        self.stop_watchdog();
        self.stop_listener();
    }

    /// Calcula o status redigido exibido no tooltip da bandeja e no IPC `tray_get_status`.
    #[must_use]
    pub fn compute_tray_status(&self) -> TrayStatusDto {
        let _ = self.consent.tick_expiration();
        let snapshot = self.consent.snapshot();
        let now_ms = self.clock.now_ms();
        let remaining_seconds = match snapshot.state {
            SessionState::ActiveMetadata | SessionState::Paused => {
                snapshot.expires_at_ms.saturating_sub(now_ms) / 1_000
            }
            _ => 0,
        };

        let label = match snapshot.state {
            SessionState::Off | SessionState::ConsentPending => {
                "Second Sight — Desligado".to_owned()
            }
            SessionState::ActiveMetadata => {
                let minutes = remaining_seconds / 60;
                let seconds = remaining_seconds % 60;
                format!("Second Sight — Ativo · {minutes:02}:{seconds:02}")
            }
            SessionState::Paused => "Second Sight — Pausado".to_owned(),
            SessionState::Stopping => "Second Sight — Encerrando".to_owned(),
            SessionState::SafeOff => "Second Sight — SAFE_OFF".to_owned(),
        };

        let indicator_healthy =
            self.tray_healthy.load(Ordering::Acquire) && snapshot.os_flags.indicator_healthy;

        TrayStatusDto {
            state: snapshot.state,
            label,
            remaining_seconds,
            indicator_healthy,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;
    use std::time::Instant;

    use second_sight_core::{AllowedDurationMinutes, ConsentMode, ErrorCode, FakeClock};

    use super::*;

    struct SharedFakeClock(Arc<FakeClock>);

    impl MonotonicClock for SharedFakeClock {
        fn now_ms(&self) -> u64 {
            self.0.now_ms()
        }
    }

    #[test]
    fn b1_listener_start_failure_forces_safe_off_and_notifies_tray() {
        let state = AppState::new_in_memory();
        state.fail_listener_start.store(true, Ordering::Release);

        let notified = Arc::new(Mutex::new(Vec::<SessionState>::new()));
        let notified_cb = Arc::clone(&notified);
        state.start_session_listener(move |snap| {
            notified_cb.lock().expect("lock notified").push(snap.state);
        });

        assert!(!state.is_listener_healthy());
        let snap = state.consent.snapshot();
        assert_eq!(snap.state, SessionState::SafeOff);
        assert_eq!(snap.stop_reason, Some(StopReason::SensorError));
        assert_eq!(
            *notified.lock().expect("lock notified"),
            vec![SessionState::SafeOff]
        );
        assert_eq!(state.compute_tray_status().label, "Second Sight — SAFE_OFF");
    }

    #[test]
    fn b1_dead_listener_keeps_safe_off_until_listener_is_recreated() {
        let state = AppState::new_in_memory();
        let notified = Arc::new(Mutex::new(Vec::<SessionState>::new()));
        let notified_cb = Arc::clone(&notified);
        state.start_session_listener(move |snap| {
            notified_cb.lock().expect("lock notified").push(snap.state);
        });
        assert!(state.is_listener_healthy());

        let preview = state
            .consent
            .request_session(
                Uuid::new_v4(),
                ConsentMode::Metadata,
                vec!["editor".to_owned()],
                AllowedDurationMinutes::M15,
            )
            .expect("request session");
        let active = state
            .consent
            .confirm(Uuid::new_v4(), preview.preview_id)
            .expect("confirm session");
        assert_eq!(active.state, SessionState::ActiveMetadata);

        let gen = state.listener.lock().expect("lock listener").generation;
        let cb = state
            .on_event_cb
            .lock()
            .expect("lock cb")
            .clone()
            .expect("cb configured");
        handle_listener_fatal_shared(
            gen,
            &state.listener,
            &state.listener_healthy,
            &state.consent,
            &state.quitting,
            &*cb,
        );

        assert!(!state.is_listener_healthy());
        assert_eq!(state.consent.snapshot().state, SessionState::SafeOff);
        assert_eq!(
            state.consent.snapshot().stop_reason,
            Some(StopReason::SensorError)
        );
        assert_eq!(
            notified.lock().expect("lock notified").last().copied(),
            Some(SessionState::SafeOff)
        );

        // Tentativa de reset sem listener saudável deve falhar mantendo SAFE_OFF.
        state.fail_listener_start.store(true, Ordering::Release);
        let err = state
            .ensure_session_listener()
            .expect_err("recriação com falha deve retornar erro");
        assert_eq!(err.code, ErrorCode::PolicyUnavailable);
        assert!(!state.is_listener_healthy());
        assert_eq!(state.consent.snapshot().state, SessionState::SafeOff);

        // Após recriação bem-sucedida, reset deve transicionar exclusivamente para OFF.
        state.fail_listener_start.store(false, Ordering::Release);
        state
            .ensure_session_listener()
            .expect("recriação saudável deve suceder");
        assert!(state.is_listener_healthy());

        let reset = state
            .consent
            .reset_safe_off_to_off()
            .expect("reset para OFF com listener saudável");
        assert_eq!(reset.state, SessionState::Off);

        state.shutdown_for_quit();
        assert!(!state.is_listener_healthy());
        assert!(state.is_quitting());
    }

    #[test]
    fn b1_quitting_suppresses_fatal_tray_callback() {
        let state = AppState::new_in_memory();
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_cb = Arc::clone(&calls);
        state.start_session_listener(move |_| {
            calls_cb.fetch_add(1, Ordering::SeqCst);
        });
        assert!(state.is_listener_healthy());

        let gen = state.listener.lock().expect("lock listener").generation;
        let cb = state
            .on_event_cb
            .lock()
            .expect("lock cb")
            .clone()
            .expect("cb configured");
        state.quitting.store(true, Ordering::Release);
        handle_listener_fatal_shared(
            gen,
            &state.listener,
            &state.listener_healthy,
            &state.consent,
            &state.quitting,
            &*cb,
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        state.shutdown_for_quit();
    }

    #[test]
    fn b2_watchdog_refreshes_and_expires_session_automatically() {
        let clock = Arc::new(FakeClock::new(10_000));
        let allowed: BTreeSet<String> = ["editor".to_owned()].into_iter().collect();
        let consent = Arc::new(ConsentManager::new(
            SharedFakeClock(Arc::clone(&clock)),
            PolicyConfig::new(allowed),
        ));

        let preview = consent
            .request_session(
                Uuid::new_v4(),
                ConsentMode::Metadata,
                vec!["editor".to_owned()],
                AllowedDurationMinutes::M15,
            )
            .expect("request session");
        let active = consent
            .confirm(Uuid::new_v4(), preview.preview_id)
            .expect("confirm session");
        assert_eq!(active.state, SessionState::ActiveMetadata);

        let quitting = Arc::new(AtomicBool::new(false));
        let refreshes = Arc::new(Mutex::new(Vec::<SessionState>::new()));
        let refreshes_cb = Arc::clone(&refreshes);

        let mut watchdog = spawn_watchdog(
            Arc::clone(&consent),
            Arc::clone(&quitting),
            Duration::from_millis(10),
            move |snap| {
                refreshes_cb
                    .lock()
                    .expect("lock refreshes")
                    .push(snap.state);
            },
        )
        .expect("watchdog spawn");

        // Deve disparar refresh enquanto ACTIVE_METADATA (contador MM:SS do tooltip).
        let deadline = Instant::now() + Duration::from_secs(1);
        while refreshes
            .lock()
            .expect("lock refreshes")
            .iter()
            .all(|s| *s != SessionState::ActiveMetadata)
        {
            assert!(
                Instant::now() < deadline,
                "watchdog não disparou refresh durante sessão ativa"
            );
            thread::sleep(Duration::from_millis(5));
        }

        // Avança o relógio além do prazo sem chamar `tick_expiration()` manualmente.
        clock.set_ms(active.expires_at_ms);
        let expire_deadline = Instant::now() + Duration::from_secs(1);
        while consent.snapshot().state != SessionState::Off {
            assert!(
                Instant::now() < expire_deadline,
                "watchdog não expirou a sessão automaticamente"
            );
            thread::sleep(Duration::from_millis(5));
        }

        let final_snap = consent.snapshot();
        assert_eq!(final_snap.state, SessionState::Off);
        assert_eq!(final_snap.stop_reason, Some(StopReason::Expired));

        let wait_cb = Instant::now() + Duration::from_secs(1);
        while refreshes
            .lock()
            .expect("lock refreshes")
            .iter()
            .all(|s| *s != SessionState::Off)
        {
            assert!(
                Instant::now() < wait_cb,
                "watchdog não notificou callback após expiração"
            );
            thread::sleep(Duration::from_millis(5));
        }

        let t0 = Instant::now();
        quitting.store(true, Ordering::Release);
        watchdog.stop();
        assert!(t0.elapsed() < Duration::from_secs(1));
    }
}
