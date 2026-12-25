//! Estado compartilhado do shell Tauri v2 (`S03.3`, `S03.4`, `S03.5`).
//!
//! A UI nunca é autoridade de permissão: toda transição de sessão, evento de SO
//! e checagem de saúde do indicador passa pelo [`ConsentManager`] em Rust.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use second_sight_core::{
    ConsentManager, MonotonicClock, OsLifecycleEvent, PolicyConfig, SessionSnapshot, SessionState,
    StopReason, SystemMonotonicClock, KNOWN_SAFE_APP_KEYS,
};
use second_sight_platform::{to_lifecycle_event, SessionEventListener};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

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
    listener: Mutex<Option<SessionEventListener>>,
    tray_healthy: AtomicBool,
    quitting: AtomicBool,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    /// Inicializa o estado com `ConsentManager` em `OFF` e política carregando
    /// apenas o catálogo positivo padrão (`KNOWN_SAFE_APP_KEYS`).
    #[must_use]
    pub fn new() -> Self {
        let (shared_clock, clock) = SharedClock::new();
        let allowed_keys: BTreeSet<String> = KNOWN_SAFE_APP_KEYS
            .iter()
            .map(|key| (*key).to_owned())
            .collect();
        let policy = PolicyConfig::new(allowed_keys);
        let consent = Arc::new(ConsentManager::new(shared_clock, policy));

        Self {
            consent,
            clock,
            listener: Mutex::new(None),
            tray_healthy: AtomicBool::new(true),
            quitting: AtomicBool::new(false),
        }
    }

    /// Inicia o listener Win32 (`WM_WTSSESSION_CHANGE` + `WM_POWERBROADCAST`).
    /// Qualquer falha de inicialização aciona `SAFE_OFF` (`StopReason::SensorError`).
    pub fn start_session_listener<F>(&self, on_event_after_apply: F)
    where
        F: Fn(&SessionSnapshot) + Send + Sync + 'static,
    {
        let Ok(mut guard) = self.listener.lock() else {
            let _ = self.consent.force_safe_off(StopReason::SensorError);
            return;
        };
        if guard.is_some() {
            return;
        }

        let consent_ev = Arc::clone(&self.consent);
        let consent_fatal = Arc::clone(&self.consent);
        let on_event = Arc::new(on_event_after_apply);
        let on_event_fatal = Arc::clone(&on_event);

        match SessionEventListener::start_with_fatal(
            move |ev| {
                let snapshot = consent_ev.handle_os_event(to_lifecycle_event(ev));
                on_event(&snapshot);
            },
            move || {
                let snapshot = consent_fatal.force_safe_off(StopReason::SensorError);
                on_event_fatal(&snapshot);
            },
        ) {
            Ok(listener) => {
                *guard = Some(listener);
            }
            Err(_) => {
                let _ = self.consent.force_safe_off(StopReason::SensorError);
            }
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

        if let Ok(mut guard) = self.listener.lock() {
            if let Some(listener) = guard.take() {
                listener.stop();
            }
        }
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
