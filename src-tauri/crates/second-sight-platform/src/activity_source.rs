//! Adaptador `ActivitySource` fail-closed para Windows 11 (`S03.1`, `S03.2`, `S03.6`).
//!
//! Garantias invioláveis:
//! - Toda leitura de plataforma é mediada por [`ConsentManager`] via [`PolicyEngine::can_observe`].
//! - Fora de `ACTIVE_METADATA`, em erro/lock/suspensão/expiração, o sensor **nem é consultado**.
//! - Chaves brutas de aplicativos são descartadas imediatamente após a decisão de política.
//! - Apps bloqueados (ou sem janela acessível) geram lacuna anônima (`Unobserved` / `Gap`, `app_id: None`).
//! - Falha de API do sensor aciona `force_safe_off(StopReason::SensorError)` sem elevar privilégios (`AC20`).

use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use second_sight_core::{
    ActivitySource, ActivityState, ConsentManager, ConsentMode, DomainError, ErrorCode,
    MinimumActivityEvent, MonotonicClock, ObservationQuality, OsState, PolicyDecision,
    PolicyEngine, SessionSnapshot, SessionState, StopReason, DEFAULT_IDLE_THRESHOLD_MS,
    SCHEMA_VERSION,
};

use crate::sensor::{PlatformError, SensorReader};

/// Adaptador mínimo de atividade que roteia toda decisão pelo [`ConsentManager`].
pub struct WindowsActivitySource<C: MonotonicClock> {
    consent: Arc<ConsentManager<C>>,
    sensor: Arc<dyn SensorReader + Send + Sync>,
    idle_threshold_ms: u64,
    clock: Arc<dyn MonotonicClock>,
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
                        Ok(Some(MinimumActivityEvent {
                            schema_version: SCHEMA_VERSION,
                            session_id,
                            consent_id,
                            app_id: Some(app_id),
                            state,
                            start_ms: now_ms,
                            end_ms: now_ms,
                            quality,
                        }))
                    }
                    PolicyDecision::Deny {
                        reason: ErrorCode::DeniedScope,
                    } => {
                        // App bloqueado ou incerto gera lacuna anônima sem identidade (AC02/AC07).
                        Ok(Some(MinimumActivityEvent {
                            schema_version: SCHEMA_VERSION,
                            session_id,
                            consent_id,
                            app_id: None,
                            state: ActivityState::Unobserved,
                            start_ms: now_ms,
                            end_ms: now_ms,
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
                Ok(Some(MinimumActivityEvent {
                    schema_version: SCHEMA_VERSION,
                    session_id,
                    consent_id,
                    app_id: None,
                    state: ActivityState::Unobserved,
                    start_ms: now_ms,
                    end_ms: now_ms,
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
                            let still_running = lock.lock().map(|g| !*g).unwrap_or(false);
                            // Reconfirma estado e cancelamento antes de despachar o evento (AC04).
                            if still_running
                                && consent.snapshot().state == SessionState::ActiveMetadata
                            {
                                on_event(event);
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
