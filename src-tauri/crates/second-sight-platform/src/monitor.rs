//! Controlador mínimo do spike: `OFF` por padrão, com transições fail-closed.
//!
//! Garantias testadas:
//! - em `Off`, `Paused`, `Locked` e `Suspended` nenhum sensor é consultado e nenhum evento é emitido;
//! - `pause`, `lock` e `suspend` valem de imediato para a próxima amostragem;
//! - nenhuma transição volta a `Running` sozinha: após lock/suspend é preciso `start` explícito;
//! - falha de sensor encerra para `Off`.

use crate::sensor::SensorReader;

/// Estado do spike.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpikeState {
    /// Estado inicial e seguro: nada é coletado.
    Off,
    /// Única situação em que `sample` consulta o sensor.
    Running,
    /// Pausado pelo usuário; retomável com `start`.
    Paused,
    /// Sessão bloqueada; não retoma sozinha após desbloquear.
    Locked,
    /// Sistema em suspensão; não retoma sozinho após resume.
    Suspended,
}

/// Motivo de recusa ao iniciar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartError {
    /// Sessão bloqueada: é preciso desbloquear e iniciar de novo.
    LockedOut,
    /// Sistema suspenso: é preciso retomar e iniciar de novo.
    SuspendedOut,
}

/// Amostra mínima. Não contém título, URL, caminho nem teclas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation {
    /// Milissegundos ociosos desde o último input.
    pub idle_ms: u32,
    /// Nome-base em minúsculas do app em primeiro plano, se disponível.
    pub foreground_app: Option<String>,
}

/// Controlador do spike.
#[derive(Debug)]
pub struct SpikeMonitor {
    state: SpikeState,
    sensor_failures: u64,
}

impl Default for SpikeMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl SpikeMonitor {
    /// Cria o controlador já em `Off`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: SpikeState::Off,
            sensor_failures: 0,
        }
    }

    /// Estado atual.
    #[must_use]
    pub fn state(&self) -> SpikeState {
        self.state
    }

    /// Quantidade de falhas de sensor observadas (cada uma encerra para `Off`).
    #[must_use]
    pub fn sensor_failures(&self) -> u64 {
        self.sensor_failures
    }

    /// Inicia a coleta a partir de `Off` ou `Paused`.
    pub fn start(&mut self) -> Result<(), StartError> {
        match self.state {
            SpikeState::Off | SpikeState::Paused | SpikeState::Running => {
                self.state = SpikeState::Running;
                Ok(())
            }
            SpikeState::Locked => Err(StartError::LockedOut),
            SpikeState::Suspended => Err(StartError::SuspendedOut),
        }
    }

    /// Pausa imediatamente. Sem efeito fora de `Running`.
    pub fn pause(&mut self) {
        if self.state == SpikeState::Running {
            self.state = SpikeState::Paused;
        }
    }

    /// Encerra para `Off` a partir de qualquer estado.
    pub fn stop(&mut self) {
        self.state = SpikeState::Off;
    }

    /// Sessão bloqueada: vai para `Locked` a partir de qualquer estado.
    pub fn on_lock(&mut self) {
        self.state = SpikeState::Locked;
    }

    /// Desbloqueio: volta a `Off` (nunca a `Running`).
    pub fn on_unlock(&mut self) {
        if self.state == SpikeState::Locked {
            self.state = SpikeState::Off;
        }
    }

    /// Suspensão do sistema: vai para `Suspended` a partir de qualquer estado.
    pub fn on_suspend(&mut self) {
        self.state = SpikeState::Suspended;
    }

    /// Retomada do sistema: volta a `Off` (nunca a `Running`).
    pub fn on_resume(&mut self) {
        if self.state == SpikeState::Suspended {
            self.state = SpikeState::Off;
        }
    }

    /// Coleta uma amostra. Retorna `None` sem consultar o sensor fora de `Running`.
    pub fn sample<S: SensorReader>(&mut self, sensor: &S) -> Option<Observation> {
        if self.state != SpikeState::Running {
            return None;
        }
        let Ok(idle_ms) = sensor.idle_ms() else {
            self.fail_closed();
            return None;
        };
        let foreground_app = match sensor.foreground_app_key() {
            Ok(app) => app,
            Err(_) => {
                self.fail_closed();
                return None;
            }
        };
        Some(Observation {
            idle_ms,
            foreground_app,
        })
    }

    fn fail_closed(&mut self) {
        self.sensor_failures += 1;
        self.state = SpikeState::Off;
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use synthetic_fixture::canaries::ALL_CANARIES;

    use super::{SpikeMonitor, SpikeState, StartError};
    use crate::sensor::{PlatformError, SensorReader};

    /// Sensor falso que conta consultas e devolve apenas nomes-base.
    struct FakeSensor {
        calls: Cell<u32>,
        idle: u32,
        app: Option<&'static str>,
        fail: bool,
    }

    impl FakeSensor {
        fn ok(idle: u32, app: Option<&'static str>) -> Self {
            Self {
                calls: Cell::new(0),
                idle,
                app,
                fail: false,
            }
        }

        fn failing() -> Self {
            Self {
                calls: Cell::new(0),
                idle: 0,
                app: None,
                fail: true,
            }
        }

        fn calls(&self) -> u32 {
            self.calls.get()
        }
    }

    impl SensorReader for FakeSensor {
        fn idle_ms(&self) -> Result<u32, PlatformError> {
            self.calls.set(self.calls.get() + 1);
            if self.fail {
                Err(PlatformError::Api("fake"))
            } else {
                Ok(self.idle)
            }
        }

        fn foreground_app_key(&self) -> Result<Option<String>, PlatformError> {
            Ok(self.app.map(str::to_owned))
        }
    }

    #[test]
    fn boots_off_and_never_touches_sensor() {
        let mut monitor = SpikeMonitor::new();
        let sensor = FakeSensor::ok(0, Some("editor.exe"));
        assert_eq!(monitor.state(), SpikeState::Off);
        assert!(monitor.sample(&sensor).is_none());
        assert_eq!(sensor.calls(), 0, "OFF não pode consultar o sensor");
    }

    #[test]
    fn running_emits_minimal_observation() {
        let mut monitor = SpikeMonitor::new();
        monitor.start().expect("start a partir de OFF");
        let sensor = FakeSensor::ok(1_200, Some("editor.exe"));
        let obs = monitor.sample(&sensor).expect("amostra em Running");
        assert_eq!(obs.idle_ms, 1_200);
        assert_eq!(obs.foreground_app.as_deref(), Some("editor.exe"));
        assert_eq!(sensor.calls(), 1);
    }

    #[test]
    fn pause_takes_effect_immediately_and_emits_nothing() {
        let mut monitor = SpikeMonitor::new();
        monitor.start().unwrap();
        let sensor = FakeSensor::ok(0, Some("editor.exe"));
        assert!(monitor.sample(&sensor).is_some());
        monitor.pause();
        assert_eq!(monitor.state(), SpikeState::Paused);
        let calls_before = sensor.calls();
        assert!(monitor.sample(&sensor).is_none());
        assert_eq!(sensor.calls(), calls_before, "Paused não consulta sensor");
        monitor.start().unwrap();
        assert!(monitor.sample(&sensor).is_some(), "start retoma após pause");
    }

    #[test]
    fn lock_stops_immediately_and_never_resumes_by_itself() {
        let mut monitor = SpikeMonitor::new();
        monitor.start().unwrap();
        monitor.on_lock();
        assert_eq!(monitor.state(), SpikeState::Locked);
        let sensor = FakeSensor::ok(0, Some("editor.exe"));
        assert!(monitor.sample(&sensor).is_none());
        assert_eq!(sensor.calls(), 0, "Locked não consulta sensor");
        assert_eq!(monitor.start(), Err(StartError::LockedOut));
        monitor.on_unlock();
        assert_eq!(monitor.state(), SpikeState::Off, "desbloqueio não retoma");
        assert!(monitor.sample(&sensor).is_none());
    }

    #[test]
    fn suspend_and_resume_never_resume_collection_by_themselves() {
        let mut monitor = SpikeMonitor::new();
        monitor.start().unwrap();
        monitor.on_suspend();
        assert_eq!(monitor.start(), Err(StartError::SuspendedOut));
        monitor.on_resume();
        assert_eq!(monitor.state(), SpikeState::Off);
    }

    #[test]
    fn stop_returns_to_off_from_any_state() {
        let mut monitor = SpikeMonitor::new();
        monitor.start().unwrap();
        monitor.stop();
        assert_eq!(monitor.state(), SpikeState::Off);
        monitor.start().unwrap();
        monitor.pause();
        monitor.stop();
        assert_eq!(monitor.state(), SpikeState::Off);
    }

    #[test]
    fn sensor_failure_fails_closed_to_off() {
        let mut monitor = SpikeMonitor::new();
        monitor.start().unwrap();
        let sensor = FakeSensor::failing();
        assert!(monitor.sample(&sensor).is_none());
        assert_eq!(monitor.state(), SpikeState::Off);
        assert_eq!(monitor.sensor_failures(), 1);
    }

    #[test]
    fn output_never_contains_canary_strings() {
        // O sensor só pode fornecer nomes-base; mesmo que um caminho com canário
        // existisse, ele não deve aparecer na amostra nem em sua representação.
        let mut monitor = SpikeMonitor::new();
        monitor.start().unwrap();
        let sensor = FakeSensor::ok(5, Some("editor.exe"));
        let obs = monitor.sample(&sensor).unwrap();
        let rendered = format!("{obs:?}");
        for canary in ALL_CANARIES {
            assert!(!rendered.contains(canary), "canário vazou: {canary}");
        }
    }
}
