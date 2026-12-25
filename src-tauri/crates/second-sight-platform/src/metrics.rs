//! Métricas do próprio processo para o baseline: tempo de CPU e Working Set.

use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

use crate::sensor::PlatformError;

/// Instantâneo de tempo de CPU acumulado (100 ns) do processo atual.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuTimes {
    /// Soma de tempo de kernel e de usuário, em unidades de 100 ns.
    pub busy_100ns: u64,
}

/// Lê o tempo de CPU acumulado do processo atual.
pub fn read_cpu_times() -> Result<CpuTimes, PlatformError> {
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: pseudo-handle do processo atual; os FILETIME são destinos válidos.
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    }
    .map_err(|_| PlatformError::Api("GetProcessTimes"))?;
    Ok(CpuTimes {
        busy_100ns: filetime_to_u64(kernel) + filetime_to_u64(user),
    })
}

/// Memória de trabalho do processo atual, em bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryUsage {
    /// Working Set atual.
    pub working_set_bytes: u64,
    /// Pico de Working Set desde o início do processo.
    pub peak_working_set_bytes: u64,
}

/// Lê o Working Set atual e o pico do processo atual.
pub fn read_memory_usage() -> Result<MemoryUsage, PlatformError> {
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = u32::try_from(std::mem::size_of::<PROCESS_MEMORY_COUNTERS>())
        .map_err(|_| PlatformError::Api("PROCESS_MEMORY_COUNTERS size"))?;
    counters.cb = size;
    // SAFETY: `counters.cb` foi preenchido com o tamanho correto da struct.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) };
    if !ok.as_bool() {
        return Err(PlatformError::Api("K32GetProcessMemoryInfo"));
    }
    Ok(MemoryUsage {
        working_set_bytes: u64::try_from(counters.WorkingSetSize).unwrap_or(0),
        peak_working_set_bytes: u64::try_from(counters.PeakWorkingSetSize).unwrap_or(0),
    })
}

/// Percentual de CPU de um intervalo, normalizado pelo número de núcleos lógicos.
///
/// Retorna `None` se o intervalo tem duração zero.
#[must_use]
pub fn cpu_percent(
    start: CpuTimes,
    end: CpuTimes,
    wall_secs: f64,
    logical_cores: usize,
) -> Option<f64> {
    if wall_secs <= 0.0 || logical_cores == 0 {
        return None;
    }
    let busy_secs = end.busy_100ns.saturating_sub(start.busy_100ns) as f64 / 10_000_000.0;
    Some(busy_secs / wall_secs / logical_cores as f64 * 100.0)
}

fn filetime_to_u64(ft: FILETIME) -> u64 {
    (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime)
}

#[cfg(test)]
mod tests {
    use super::{cpu_percent, filetime_to_u64, CpuTimes};
    use windows::Win32::Foundation::FILETIME;

    #[test]
    fn filetime_combines_high_and_low_parts() {
        let ft = FILETIME {
            dwLowDateTime: 5,
            dwHighDateTime: 1,
        };
        assert_eq!(filetime_to_u64(ft), (1u64 << 32) + 5);
    }

    #[test]
    fn cpu_percent_is_normalized_by_cores() {
        // 1 s de CPU em 2 s de parede com 4 núcleos => 12.5 %.
        let start = CpuTimes { busy_100ns: 0 };
        let end = CpuTimes {
            busy_100ns: 10_000_000,
        };
        let pct = cpu_percent(start, end, 2.0, 4).unwrap();
        assert!((pct - 12.5).abs() < 1e-9);
        assert!(cpu_percent(start, end, 0.0, 4).is_none());
        assert!(cpu_percent(start, end, 1.0, 0).is_none());
    }
}
