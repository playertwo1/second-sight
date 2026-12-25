//! Spike mínimo de plataforma Windows 11 (S01.4, PR-01b).
//!
//! Lê apenas: tempo ocioso (`GetLastInputInfo`), nome-base do processo em
//! primeiro plano e métricas do próprio processo. Não lê título, URL, caminho
//! completo nem linha de comando, e não instala hooks de entrada.

pub mod metrics;
pub mod monitor;
pub mod sensor;

pub use monitor::{Observation, SpikeMonitor, SpikeState, StartError};
pub use sensor::{PlatformError, SensorReader, WindowsSensor};
