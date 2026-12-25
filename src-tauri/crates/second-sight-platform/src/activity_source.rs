//! Adaptador `ActivitySource` fail-closed para Windows 11 (`S03.1`, `S03.2`, `S03.6`).
//!
//! Garantias invioláveis:
//! - Toda leitura de plataforma é mediada por [`ConsentManager`] via [`PolicyEngine::can_observe`].
//! - Fora de `ACTIVE_METADATA`, em erro/lock/suspensão/expiração, o sensor **nem é consultado**.
//! - Chaves brutas de aplicativos são descartadas imediatamente após a decisão de política.
//! - Apps bloqueados (ou sem janela acessível) geram lacuna anônima (`Unobserved` / `Gap`, `app_id: None`).
//! - Falha de API do sensor aciona `force_safe_off(StopReason::SensorError)` sem elevar privilégios (`AC20`).

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use second_sight_core::{
    ActivitySource, ActivityState, ConsentManager, ConsentMode, DomainError, ErrorCode,
    MinimumActivityEvent, MonotonicClock, ObservationQuality, OsState, PolicyDecision,
    PolicyEngine, SessionSnapshot, SessionState, StopReason, DEFAULT_IDLE_THRESHOLD_MS,
    SCHEMA_VERSION,
};
use uuid::Uuid;

use crate::sensor::{PlatformError, SensorReader};

/// Adaptador mínimo de atividade que roteia toda decisão pelo [`ConsentManager`].
pub struct WindowsActivitySource<C: MonotonicClock> {
    consent: Arc<ConsentManager<C>>,
    sensor: Arc<dyn SensorReader + Send + Sync>,
    idle_threshold_ms: u64,
    clock: Arc<dyn MonotonicClock>,
    /// `(session_id, origin_ms, last_rel_end_ms)` para emitir intervalos relativos
    /// e estritamente monotônicos (`end_ms > start_ms`, `SPEC.md` §9).
    session_timeline: Mutex<Option<(Uuid, u64, u64)>>,
}

impl<C: MonotonicClock> WindowsActivitySource<C> {
    /// Cria o adaptador com limiar de inatividade configurável (em milissegundos).
    #[must_use]
    pub fn new(
        consent: Arc<ConsentManager<C>>,
        sensor: Arc<dyn SensorReader + Send + Sync>,
        idle_threshold_ms: u64,
        clock: Arc<dyn MonotonicClock>,
    ) -> Self {
        Self {
            consent,
            sensor,
            idle_threshold_ms,
            clock,
            session_timeline: Mutex::new(None),
        }
    }

    /// Cria o adaptador usando o limiar padrão de inatividade (`120_000 ms`).
    #[must_use]
    pub fn with_default_idle(
        consent: Arc<ConsentManager<C>>,
        sensor: Arc<dyn SensorReader + Send + Sync>,
        clock: Arc<dyn MonotonicClock>,
    ) -> Self {
        Self::new(consent, sensor, DEFAULT_IDLE_THRESHOLD_MS, clock)
    }

    /// Limiar de inatividade configurado em milissegundos.
    #[must_use]
    pub fn idle_threshold_ms(&self) -> u64 {
        self.idle_threshold_ms
    }

    fn is_live_and_active(&self, snapshot: &SessionSnapshot, now_ms: u64) -> bool {
        let live = self.consent.snapshot();
        live.state == SessionState::ActiveMetadata
            && live.mode == ConsentMode::Metadata
            && live.os_flags.to_effective_os_state() == OsState::Active
            && live.session_id == snapshot.session_id
            && live.consent_id == snapshot.consent_id
            && live.policy_scope_sha256 == snapshot.policy_scope_sha256
            && now_ms < live.expires_at_ms
            && self.consent.is_policy_healthy()
    }

    fn next_interval(
        &self,
        session_id: Uuid,
        started_at_ms: Option<u64>,
        resumed_at_ms: Option<u64>,
        now_ms: u64,
    ) -> (u64, u64) {
        let mut tracker = self
            .session_timeline
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (origin_ms, last_rel_end_ms) = match *tracker {
            Some((tracked_id, origin, last_end)) if tracked_id == session_id => (origin, last_end),
            _ => {
                let origin = match started_at_ms {
                    Some(s) if s > 0 => s.min(now_ms),
                    _ => now_ms,
                };
                (origin, 0)
            }
        };
        let rel_now = now_ms.saturating_sub(origin_ms);
        // Se houve pausa e retomada (`resume` define `resumed_at_ms`), avança o início
        // para o instante da retomada para que o `Intervalizer` emita a lacuna anônima (`AC09`),
        // sem interferir em amostras contíguas normais que apenas atualizam `last_heartbeat_ms` (`N1`).
        let resume_rel = resumed_at_ms
            .map(|resumed| resumed.saturating_sub(origin_ms))
            .unwrap_or(0);
        let start_ms = last_rel_end_ms.max(resume_rel);
        let end_ms = rel_now.max(start_ms.saturating_add(1));
        *tracker = Some((session_id, origin_ms, end_ms));
        (start_ms, end_ms)
    }
}

impl<C: MonotonicClock> ActivitySource for WindowsActivitySource<C> {
    fn read(
        &self,
        snapshot: &SessionSnapshot,
    ) -> Result<Option<MinimumActivityEvent>, DomainError> {
        let now_before = self.clock.now_ms();
        // Fail-closed antes de tocar no sensor: OFF/PAUSED/SAFE_OFF/LOCKED/expirado não leem plataforma.
        if !self.is_live_and_active(snapshot, now_before) {
            return Ok(None);
        }

        let (Some(session_id), Some(consent_id)) = (snapshot.session_id, snapshot.consent_id)
        else {
            return Ok(None);
        };

        let raw_app = match self.sensor.foreground_app_key() {
            Ok(app) => app,
            Err(_) => {
                let _ = self.consent.force_safe_off(StopReason::SensorError);
                return Err(DomainError::policy_unavailable(
                    "falha ao ler aplicativo em primeiro plano",
                ));
            }
        };

        let idle_ms = match self.sensor.idle_ms() {
            Ok(ms) => u64::from(ms),
            Err(_) => {
                let _ = self.consent.force_safe_off(StopReason::SensorError);
                return Err(DomainError::policy_unavailable(
                    "falha ao ler tempo de inatividade",
                ));
            }
        };

        let now_ms = self.clock.now_ms();
        let live_resumed_ms = match (
            self.consent.snapshot().resumed_at_ms,
            snapshot.resumed_at_ms,
        ) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let os_state = self.consent.effective_os_state();

        match raw_app {
            Some(raw) => {
                let decision = PolicyEngine::can_observe(
                    self.consent.as_ref(),
                    snapshot,
                    &raw,
                    ConsentMode::Metadata,
                    os_state,
                    now_ms,
                );
                // Descarta imediatamente a chave bruta antes de retornar qualquer estrutura.
                drop(raw);

                match decision {
                    PolicyDecision::Allow { app_id } => {
                        let is_idle = idle_ms >= self.idle_threshold_ms;
                        let state = if is_idle {
                            ActivityState::Idle
                        } else {
                            ActivityState::Active
                        };
                        let quality = if is_idle {
                            ObservationQuality::EstimatedIdle
                        } else {
                            ObservationQuality::Observed
                        };
                        let (start_ms, end_ms) = self.next_interval(
                            session_id,
                            snapshot.started_at_ms,
                            live_resumed_ms,
                            now_ms,
                        );
                        Ok(Some(MinimumActivityEvent {
                            schema_version: SCHEMA_VERSION,
                            session_id,
                            consent_id,
                            app_id: Some(app_id),
                            state,
                            start_ms,
                            end_ms,
                            quality,
                        }))
                    }
                    PolicyDecision::Deny {
                        reason: ErrorCode::DeniedScope,
                    } => {
                        // App bloqueado ou incerto gera lacuna anônima sem identidade (AC02/AC07).
                        let (start_ms, end_ms) = self.next_interval(
                            session_id,
                            snapshot.started_at_ms,
                            live_resumed_ms,
                            now_ms,
                        );
                        Ok(Some(MinimumActivityEvent {
                            schema_version: SCHEMA_VERSION,
                            session_id,
                            consent_id,
                            app_id: None,
                            state: ActivityState::Unobserved,
                            start_ms,
                            end_ms,
                            quality: ObservationQuality::Gap,
                        }))
                    }
                    PolicyDecision::Deny { .. } => Ok(None),
                }
            }
            None => {
                // Sem janela em primeiro plano ou processo inacessível/elevado (AC20): lacuna anônima.
                if !self.is_live_and_active(snapshot, now_ms) {
                    return Ok(None);
                }
                let (start_ms, end_ms) =
                    self.next_interval(session_id, snapshot.started_at_ms, live_resumed_ms, now_ms);
                Ok(Some(MinimumActivityEvent {
                    schema_version: SCHEMA_VERSION,
                    session_id,
                    consent_id,
                    app_id: None,
                    state: ActivityState::Unobserved,
                    start_ms,
                    end_ms,
                    quality: ObservationQuality::Gap,
                }))
            }
        }
    }
}

/// Loop de amostragem cooperativo em thread dedicada com corte imediato (`AC04`).
pub struct ActivitySampler {
    stop_signal: Arc<(Mutex<bool>, Condvar)>,
    thread: Option<JoinHandle<()>>,
}

impl ActivitySampler {
    /// Inicia a thread de amostragem. Retorna imediatamente; o loop só consulta o sensor
    /// enquanto o `ConsentManager` estiver em `ACTIVE_METADATA`.
    pub fn start<C, F>(
        source: Arc<WindowsActivitySource<C>>,
        consent: Arc<ConsentManager<C>>,
        interval: Duration,
        on_event: F,
    ) -> Result<Self, PlatformError>
    where
        C: MonotonicClock + 'static,
        F: Fn(MinimumActivityEvent) + Send + 'static,
    {
        let stop_signal = Arc::new((Mutex::new(false), Condvar::new()));
        let signal_worker = Arc::clone(&stop_signal);

        let handle = thread::Builder::new()
            .name("second-sight-activity-sampler".to_owned())
            .spawn(move || {
                let (lock, cvar) = &*signal_worker;
                loop {
                    let should_stop = lock.lock().map(|g| *g).unwrap_or(true);
                    if should_stop {
                        break;
                    }

                    let snapshot = consent.snapshot();
                    if snapshot.state == SessionState::ActiveMetadata {
                        if let Ok(Some(event)) = source.read(&snapshot) {
                            let event_session_id = event.session_id;
                            // `catch_unwind` envolve a barreira inteira para que eventual pânico em
                            // `on_event` libere `event_gate.read()` antes de `force_safe_off` (sem deadlock).
                            let panicked = catch_unwind(AssertUnwindSafe(|| {
                                let _ = consent.dispatch_if_active(event_session_id, || {
                                    let still_running = lock.lock().map(|g| !*g).unwrap_or(false);
                                    if still_running {
                                        on_event(event);
                                    }
                                });
                            }))
                            .is_err();
                            if panicked {
                                let _ = consent.force_safe_off(StopReason::SensorError);
                                break;
                            }
                        }
                    }

                    let Ok(guard) = lock.lock() else {
                        break;
                    };
                    if *guard {
                        break;
                    }
                    if !interval.is_zero() {
                        let _ = cvar.wait_timeout(guard, interval);
                    } else {
                        drop(guard);
                        thread::yield_now();
                    }
                }
            })
            .map_err(|_| PlatformError::Api("activity_sampler::spawn"))?;

        Ok(Self {
            stop_signal,
            thread: Some(handle),
        })
    }

    /// Sinaliza parada imediata (acordando a thread via `Condvar`) e aguarda encerramento.
    pub fn stop(&mut self) {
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

impl Drop for ActivitySampler {
    fn drop(&mut self) {
        self.stop();
    }
}
