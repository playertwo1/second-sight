//! Baseline do spike de plataforma (S01.5).
//!
//! Uso (PowerShell, a partir da raiz do repositório):
//!   cargo run -p second-sight-platform --release --bin baseline_spike -- --duration-secs 60
//!
//! Opções:
//!   --duration-secs N   duração da fase de amostragem contínua (padrão: 60)
//!   --interval-ms M     intervalo entre amostras (padrão: 500)
//!   --cut-cycles K      ciclos de medição de pause/lock/stop (padrão: 200)
//!
//! A saída é um único JSON em stdout. Nenhum nome de app, título, URL ou caminho é impresso:
//! apenas contagens agregadas e métricas de tempo/memória.

use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use second_sight_core::RunId;
use second_sight_platform::metrics::{cpu_percent, read_cpu_times, read_memory_usage};
use second_sight_platform::{SpikeMonitor, SpikeState, WindowsSensor};

#[derive(Debug, Clone, Copy)]
struct Args {
    duration_secs: u64,
    interval_ms: u64,
    cut_cycles: u32,
}

fn parse_args<I: Iterator<Item = String>>(mut it: I) -> Result<Args, String> {
    let mut args = Args {
        duration_secs: 60,
        interval_ms: 500,
        cut_cycles: 200,
    };
    while let Some(flag) = it.next() {
        match flag.as_str() {
            "--duration-secs" => {
                let v = it.next().ok_or("--duration-secs requer um valor")?;
                args.duration_secs = v.parse().map_err(|_| "--duration-secs inválido")?;
            }
            "--interval-ms" => {
                let v = it.next().ok_or("--interval-ms requer um valor")?;
                args.interval_ms = v.parse().map_err(|_| "--interval-ms inválido")?;
            }
            "--cut-cycles" => {
                let v = it.next().ok_or("--cut-cycles requer um valor")?;
                args.cut_cycles = v.parse().map_err(|_| "--cut-cycles inválido")?;
            }
            "--help" | "-h" => {
                return Err(
                    "uso: baseline_spike [--duration-secs N] [--interval-ms M] [--cut-cycles K]"
                        .to_owned(),
                )
            }
            other => return Err(format!("argumento desconhecido: {other}")),
        }
    }
    if args.interval_ms == 0 || args.cut_cycles == 0 {
        return Err("--interval-ms e --cut-cycles devem ser maiores que zero".to_owned());
    }
    Ok(args)
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let rank = (p * (sorted.len() as f64 - 1.0)).round() as usize;
    sorted[rank.min(sorted.len() - 1)]
}

fn summarize_us(mut values: Vec<f64>) -> serde_json::Value {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    serde_json::json!({
        "samples": values.len(),
        "p50_us": round3(percentile(&values, 0.50)),
        "p95_us": round3(percentile(&values, 0.95)),
        "max_us": round3(values.last().copied().unwrap_or(f64::NAN)),
    })
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn mib(bytes: u64) -> f64 {
    round3(bytes as f64 / 1_048_576.0)
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::from(2);
        }
    };

    let sensor = WindowsSensor;
    let mut monitor = SpikeMonitor::new();
    let run_id = RunId::new();
    let logical_cores = thread::available_parallelism().map_or(1, usize::from);

    // 1) Boot em OFF: nenhuma amostra pode ser emitida.
    let boot_state = monitor.state();
    let off_samples_at_boot = u64::from(monitor.sample(&sensor).is_some());
    let mem_boot = read_memory_usage().ok();

    // 2) Amostragem contínua em Running.
    monitor
        .start()
        .expect("start a partir de OFF deve funcionar");
    let cpu_start = read_cpu_times().ok();
    let wall_start = Instant::now();
    let interval = Duration::from_millis(args.interval_ms);
    let duration = Duration::from_secs(args.duration_secs);
    let mut samples: u64 = 0;
    let mut samples_with_app_key: u64 = 0;
    while wall_start.elapsed() < duration {
        if let Some(obs) = monitor.sample(&sensor) {
            samples += 1;
            if obs.foreground_app.is_some() {
                samples_with_app_key += 1;
            }
        }
        thread::sleep(interval);
    }
    let wall_secs = wall_start.elapsed().as_secs_f64();
    let cpu_end = read_cpu_times().ok();
    let mem_run = read_memory_usage().ok();
    let cpu_avg_pct = match (cpu_start, cpu_end) {
        (Some(s), Some(e)) => cpu_percent(s, e, wall_secs, logical_cores),
        _ => None,
    };

    // 3) Ciclos de corte: pause, lock e stop. Cada latência mede a transição
    //    de estado; em seguida verifica que a amostragem não emite nada.
    let mut pause_us = Vec::new();
    let mut lock_us = Vec::new();
    let mut stop_us = Vec::new();
    let mut events_after_cut: u64 = 0;
    let mut cut_anomalies: u64 = 0;
    for _ in 0..args.cut_cycles {
        if monitor.start().is_err() || monitor.sample(&sensor).is_none() {
            cut_anomalies += 1;
        }

        let t = Instant::now();
        monitor.pause();
        pause_us.push(t.elapsed().as_secs_f64() * 1e6);
        if monitor.state() != SpikeState::Paused {
            cut_anomalies += 1;
        }
        events_after_cut += u64::from(monitor.sample(&sensor).is_some());

        if monitor.start().is_err() || monitor.sample(&sensor).is_none() {
            cut_anomalies += 1;
        }
        let t = Instant::now();
        monitor.on_lock();
        lock_us.push(t.elapsed().as_secs_f64() * 1e6);
        if monitor.state() != SpikeState::Locked {
            cut_anomalies += 1;
        }
        events_after_cut += u64::from(monitor.sample(&sensor).is_some());
        monitor.on_unlock();

        if monitor.start().is_err() || monitor.sample(&sensor).is_none() {
            cut_anomalies += 1;
        }
        let t = Instant::now();
        monitor.stop();
        stop_us.push(t.elapsed().as_secs_f64() * 1e6);
        if monitor.state() != SpikeState::Off {
            cut_anomalies += 1;
        }
        events_after_cut += u64::from(monitor.sample(&sensor).is_some());
    }
    let state_end = monitor.state();

    let report = serde_json::json!({
        "run_id": run_id.as_hyphenated(),
        "config": {
            "duration_secs_requested": args.duration_secs,
            "interval_ms": args.interval_ms,
            "cut_cycles": args.cut_cycles,
            "logical_cores": logical_cores,
        },
        "boot": {
            "initial_state": format!("{boot_state:?}"),
            "samples_while_off": off_samples_at_boot,
        },
        "sampling": {
            "wall_secs_measured": round3(wall_secs),
            "samples": samples,
            "samples_with_foreground_app_key": samples_with_app_key,
            "sensor_failures": monitor.sensor_failures(),
            "cpu_avg_percent": cpu_avg_pct.map(round3),
        },
        "memory_mib": {
            "boot_working_set": mem_boot.map(|m| mib(m.working_set_bytes)),
            "run_working_set": mem_run.map(|m| mib(m.working_set_bytes)),
            "run_peak_working_set": mem_run.map(|m| mib(m.peak_working_set_bytes)),
        },
        "cut_latency": {
            "pause": summarize_us(pause_us),
            "lock": summarize_us(lock_us),
            "stop": summarize_us(stop_us),
        },
        "privacy_checks": {
            "events_after_pause_lock_stop": events_after_cut,
            "state_transition_anomalies": cut_anomalies,
            "final_state": format!("{state_end:?}"),
        },
    });

    println!(
        "{}",
        serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_owned())
    );

    let ok = off_samples_at_boot == 0 && events_after_cut == 0 && cut_anomalies == 0;
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
