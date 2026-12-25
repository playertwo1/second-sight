//! Spike mínimo de plataforma Windows 11 (S01.4, PR-01b).
//!
//! Lê apenas: tempo ocioso (`GetLastInputInfo`), nome-base do processo em
//! primeiro plano e métricas do próprio processo. Não lê título, URL, caminho
//! completo nem linha de comando, e não instala hooks de entrada.

pub mod activity_source;
pub mod metrics;
pub mod monitor;
pub mod sensor;
pub mod session_events;

pub use activity_source::{ActivitySampler, WindowsActivitySource};
pub use monitor::{Observation, SpikeMonitor, SpikeState, StartError};
pub use sensor::{PlatformError, SensorReader, WindowsSensor};
pub use session_events::{
    apply_os_event_to_monitor, decode_win32_message, to_lifecycle_event, OsSessionEvent,
    SessionEventListener,
};
