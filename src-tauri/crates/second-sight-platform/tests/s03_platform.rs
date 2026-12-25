//! Testes de integração da fatia S03 (`AC02`, `AC04`, `AC05`, `AC06`, `AC07`, `AC20`).

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use second_sight_core::{
    ActivitySource, ActivityState, AllowedDurationMinutes, ConsentManager, ConsentMode, FakeClock,
    MinimumActivityEvent, MonotonicClock, ObservationQuality, OpaqueAppId, OsLifecycleEvent,
    PolicyConfig, SessionSnapshot, SessionState, StopReason, DEFAULT_IDLE_THRESHOLD_MS,
};
use second_sight_platform::{
    decode_win32_message, to_lifecycle_event, ActivitySampler, OsSessionEvent, PlatformError,
    SensorReader, WindowsActivitySource,
};
use uuid::Uuid;
use windows::Win32::UI::WindowsAndMessaging::{
    WM_WTSSESSION_CHANGE, WTS_CONSOLE_CONNECT, WTS_REMOTE_CONNECT,
};

struct SharedFakeClock(Arc<FakeClock>);

impl MonotonicClock for SharedFakeClock {
    fn now_ms(&self) -> u64 {
        self.0.now_ms()
    }
}

struct MockSensor {
    app_key: Mutex<Option<String>>,
    idle_ms: AtomicU32,
    fail_app: AtomicBool,
    fail_idle: AtomicBool,
    calls: AtomicU64,
}

impl MockSensor {
    fn new(app: Option<&str>, idle_ms: u32) -> Self {
        Self {
            app_key: Mutex::new(app.map(str::to_owned)),
            idle_ms: AtomicU32::new(idle_ms),
            fail_app: AtomicBool::new(false),
            fail_idle: AtomicBool::new(false),
            calls: AtomicU64::new(0),
        }
    }

    fn set_app(&self, app: Option<&str>) {
        *self.app_key.lock().expect("lock app_key") = app.map(str::to_owned);
    }

    fn set_idle(&self, idle_ms: u32) {
        self.idle_ms.store(idle_ms, Ordering::SeqCst);
    }

    fn set_fail_app(&self, fail: bool) {
        self.fail_app.store(fail, Ordering::SeqCst);
    }

    fn set_fail_idle(&self, fail: bool) {
        self.fail_idle.store(fail, Ordering::SeqCst);
    }

    fn calls(&self) -> u64 {
        self.calls.load(Ordering::SeqCst)
    }
}

impl SensorReader for MockSensor {
    fn idle_ms(&self) -> Result<u32, PlatformError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.fail_idle.load(Ordering::SeqCst) {
            return Err(PlatformError::Api("GetLastInputInfo"));
        }
        Ok(self.idle_ms.load(Ordering::SeqCst))
    }

    fn foreground_app_key(&self) -> Result<Option<String>, PlatformError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.fail_app.load(Ordering::SeqCst) {
            return Err(PlatformError::Api("QueryFullProcessImageNameW"));
        }
        Ok(self.app_key.lock().expect("lock app_key").clone())
    }
}

fn setup_active_session(
    apps: &[&str],
) -> (
    Arc<FakeClock>,
    Arc<ConsentManager<SharedFakeClock>>,
    SessionSnapshot,
) {
    let clock = Arc::new(FakeClock::new(1_000));
    let allowed: BTreeSet<String> = apps.iter().map(|s| (*s).to_owned()).collect();
    let policy = PolicyConfig::new(allowed.clone());
    let consent = Arc::new(ConsentManager::new(
        SharedFakeClock(Arc::clone(&clock)),
        policy,
    ));

    let req_keys: Vec<String> = apps.iter().map(|s| (*s).to_owned()).collect();
    let preview = consent
        .request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            req_keys,
            AllowedDurationMinutes::M30,
        )
        .expect("request_session deve aprovar apps conhecidos seguros");
    let snap = consent
        .confirm(Uuid::new_v4(), preview.preview_id)
        .expect("confirm deve ativar ACTIVE_METADATA");
    assert_eq!(snap.state, SessionState::ActiveMetadata);
    (clock, consent, snap)
}

#[test]
fn ac04_concurrent_sampler_cuts_immediately_on_pause_and_stop_with_zero_post_events() {
    let (clock, consent, _snap) = setup_active_session(&["editor"]);
    let sensor = Arc::new(MockSensor::new(Some("editor.exe"), 500));
    let source = Arc::new(WindowsActivitySource::with_default_idle(
        Arc::clone(&consent),
        Arc::clone(&sensor) as Arc<dyn SensorReader + Send + Sync>,
        Arc::new(SharedFakeClock(Arc::clone(&clock))),
    ));

    let emitted = Arc::new(Mutex::new(Vec::<(Instant, MinimumActivityEvent)>::new()));
    let emitted_cb = Arc::clone(&emitted);
    let mut sampler = ActivitySampler::start(
        Arc::clone(&source),
        Arc::clone(&consent),
        Duration::from_micros(100),
        move |ev| {
            emitted_cb
                .lock()
                .expect("lock emitted")
                .push((Instant::now(), ev));
        },
    )
    .expect("sampler start");

    let mut pause_latencies = Vec::with_capacity(20);
    let mut stop_latencies = Vec::with_capacity(20);

    for _ in 0..20 {
        // Garante ao menos um evento emitido enquanto ativo.
        let before = emitted.lock().expect("lock emitted").len();
        let deadline = Instant::now() + Duration::from_secs(1);
        while emitted.lock().expect("lock emitted").len() == before {
            assert!(
                Instant::now() < deadline,
                "sampler não emitiu enquanto ativo"
            );
            thread::sleep(Duration::from_micros(200));
        }

        let snap = consent.snapshot();
        let session_id = snap.session_id.expect("session_id ativo");

        let t0 = Instant::now();
        let paused = consent
            .pause(Uuid::new_v4(), session_id)
            .expect("pause deve suceder");
        let elapsed = t0.elapsed();
        assert_eq!(paused.state, SessionState::Paused);
        pause_latencies.push(elapsed);

        let count_at_pause = emitted.lock().expect("lock emitted").len();
        thread::sleep(Duration::from_millis(5));
        let count_after_pause = emitted.lock().expect("lock emitted").len();
        assert_eq!(
            count_after_pause, count_at_pause,
            "0 eventos permitidos após pause (AC04)"
        );

        let resumed = consent
            .resume(Uuid::new_v4(), session_id)
            .expect("resume manual deve suceder");
        assert_eq!(resumed.state, SessionState::ActiveMetadata);

        let before_stop = emitted.lock().expect("lock emitted").len();
        while emitted.lock().expect("lock emitted").len() == before_stop {
            thread::sleep(Duration::from_micros(200));
        }

        let t1 = Instant::now();
        let stopped = consent
            .stop(Uuid::new_v4(), session_id, StopReason::UserStopped)
            .expect("stop deve suceder");
        let stop_elapsed = t1.elapsed();
        assert_eq!(stopped.state, SessionState::Off);
        stop_latencies.push(stop_elapsed);

        let count_at_stop = emitted.lock().expect("lock emitted").len();
        thread::sleep(Duration::from_millis(5));
        let count_after_stop = emitted.lock().expect("lock emitted").len();
        assert_eq!(
            count_after_stop, count_at_stop,
            "0 eventos permitidos após stop (AC04)"
        );

        // Nova sessão para o próximo ciclo.
        let preview = consent
            .request_session(
                Uuid::new_v4(),
                ConsentMode::Metadata,
                vec!["editor".to_owned()],
                AllowedDurationMinutes::M30,
            )
            .expect("novo request_session");
        let _ = consent
            .confirm(Uuid::new_v4(), preview.preview_id)
            .expect("novo confirm");
    }

    sampler.stop();

    pause_latencies.sort();
    stop_latencies.sort();
    let p95_pause = pause_latencies[18];
    let p95_stop = stop_latencies[18];
    println!(
        "AC04 latência medida: pause p95 = {:?}, stop p95 = {:?}, max_pause = {:?}, max_stop = {:?}",
        p95_pause,
        p95_stop,
        pause_latencies.last().copied().unwrap_or_default(),
        stop_latencies.last().copied().unwrap_or_default(),
    );

    assert!(p95_pause <= Duration::from_secs(1), "pause p95 > 1 s");
    assert!(p95_stop <= Duration::from_secs(1), "stop p95 > 1 s");
}

#[test]
fn ac05_os_lifecycle_events_stop_without_auto_resume_and_preserve_lock_across_reconnect() {
    for (event, expected_reason) in [
        (OsLifecycleEvent::SessionLock, StopReason::SessionLocked),
        (OsLifecycleEvent::SystemSuspend, StopReason::SystemSuspended),
        (OsLifecycleEvent::SessionLogoff, StopReason::Logoff),
        (
            OsLifecycleEvent::SessionDisconnect,
            StopReason::SessionDisconnected,
        ),
    ] {
        let (clock, consent, snap) = setup_active_session(&["editor"]);
        let sensor = Arc::new(MockSensor::new(Some("editor.exe"), 0));
        let source = WindowsActivitySource::with_default_idle(
            Arc::clone(&consent),
            sensor,
            Arc::new(SharedFakeClock(clock)),
        );

        let after = consent.handle_os_event(event);
        assert_eq!(after.state, SessionState::SafeOff);
        assert_eq!(after.stop_reason, Some(expected_reason));
        assert!(
            source.read(&snap).expect("read em SafeOff").is_none(),
            "nenhum evento após {event:?}"
        );
    }

    // Disconnect + Reconnect: não retoma automaticamente.
    let (clock, consent, snap) = setup_active_session(&["editor"]);
    let sensor = Arc::new(MockSensor::new(Some("editor.exe"), 0));
    let source = WindowsActivitySource::with_default_idle(
        Arc::clone(&consent),
        sensor,
        Arc::new(SharedFakeClock(clock)),
    );
    let _ = consent.handle_os_event(OsLifecycleEvent::SessionDisconnect);
    let after_reconnect = consent.handle_os_event(OsLifecycleEvent::SessionReconnect);
    assert_eq!(after_reconnect.state, SessionState::SafeOff);
    assert!(!after_reconnect.os_flags.disconnected);
    assert!(source.read(&snap).expect("read").is_none());

    // Lock + Disconnect + Reconnect: permanece locked até Unlock explícito.
    let (_clock, consent, _snap) = setup_active_session(&["editor"]);
    let _ = consent.handle_os_event(OsLifecycleEvent::SessionLock);
    let _ = consent.handle_os_event(OsLifecycleEvent::SessionDisconnect);
    let after_reconnect = consent.handle_os_event(OsLifecycleEvent::SessionReconnect);
    assert!(after_reconnect.os_flags.locked);
    assert!(!after_reconnect.os_flags.disconnected);
    assert_eq!(after_reconnect.state, SessionState::SafeOff);

    let after_unlock = consent.handle_os_event(OsLifecycleEvent::SessionUnlock);
    assert!(!after_unlock.os_flags.locked);
    assert_eq!(after_unlock.state, SessionState::SafeOff);
}

#[test]
fn ac06_indicator_failed_forces_safe_off_and_blocks_read() {
    let (clock, consent, snap) = setup_active_session(&["editor"]);
    let sensor = Arc::new(MockSensor::new(Some("editor.exe"), 100));
    let source = WindowsActivitySource::with_default_idle(
        Arc::clone(&consent),
        Arc::clone(&sensor) as Arc<dyn SensorReader + Send + Sync>,
        Arc::new(SharedFakeClock(clock)),
    );

    let before = sensor.calls();
    let after = consent.handle_os_event(OsLifecycleEvent::IndicatorFailed);
    assert_eq!(after.state, SessionState::SafeOff);
    assert_eq!(after.stop_reason, Some(StopReason::IndicatorFailure));
    assert!(!after.os_flags.indicator_healthy);

    let result = source.read(&snap).expect("read após IndicatorFailed");
    assert!(result.is_none());
    assert_eq!(sensor.calls(), before, "sensor não deve ser consultado");
}

#[test]
fn ac20_sensor_errors_fail_closed_and_unavailable_foreground_emits_gap() {
    let (clock, consent, snap) = setup_active_session(&["editor"]);
    let sensor = Arc::new(MockSensor::new(Some("editor.exe"), 100));
    let source = WindowsActivitySource::with_default_idle(
        Arc::clone(&consent),
        Arc::clone(&sensor) as Arc<dyn SensorReader + Send + Sync>,
        Arc::new(SharedFakeClock(Arc::clone(&clock))),
    );

    // Processo inacessível / elevado (`Ok(None)`): gera lacuna anônima sem elevar privilégios.
    sensor.set_app(None);
    let gap = source
        .read(&snap)
        .expect("Ok(None) não deve erro")
        .expect("deve emitir lacuna");
    assert_eq!(gap.state, ActivityState::Unobserved);
    assert_eq!(gap.app_id, None);
    assert_eq!(gap.quality, ObservationQuality::Gap);

    // Erro de API em `foreground_app_key`: força SAFE_OFF (`SensorError`).
    sensor.set_fail_app(true);
    let err = source.read(&snap);
    assert!(err.is_err());
    assert_eq!(consent.snapshot().state, SessionState::SafeOff);
    assert_eq!(
        consent.snapshot().stop_reason,
        Some(StopReason::SensorError)
    );

    // Nova sessão: erro de API em `idle_ms` também força SAFE_OFF (`SensorError`).
    let (clock2, consent2, snap2) = setup_active_session(&["editor"]);
    let sensor2 = Arc::new(MockSensor::new(Some("editor.exe"), 100));
    sensor2.set_fail_idle(true);
    let source2 = WindowsActivitySource::with_default_idle(
        Arc::clone(&consent2),
        sensor2,
        Arc::new(SharedFakeClock(clock2)),
    );
    let err2 = source2.read(&snap2);
    assert!(err2.is_err());
    assert_eq!(consent2.snapshot().state, SessionState::SafeOff);
    assert_eq!(
        consent2.snapshot().stop_reason,
        Some(StopReason::SensorError)
    );
}

#[test]
fn ac02_ac07_blocked_apps_and_canaries_emit_anonymous_gap_with_zero_leaks() {
    let (clock, consent, snap) = setup_active_session(&["editor"]);
    let sensor = Arc::new(MockSensor::new(Some("editor.exe"), 10));
    let source = WindowsActivitySource::with_default_idle(
        Arc::clone(&consent),
        Arc::clone(&sensor) as Arc<dyn SensorReader + Send + Sync>,
        Arc::new(SharedFakeClock(clock)),
    );

    let blocked_inputs = [
        "CANARY_TITLE_SECRET_991",
        "browser_bank_fixture.exe",
        "chrome.exe",
        r"C:\Secret\CANARY_PATH_C_SECRET_664\app.exe",
    ];
    let forbidden_tokens = [
        "CANARY_TITLE_SECRET_991",
        "CANARY_PATH_C_SECRET_664",
        "browser_bank_fixture",
        "chrome",
    ];

    for input in blocked_inputs {
        sensor.set_app(Some(input));
        let event = source
            .read(&snap)
            .expect("read não deve falhar para app bloqueado")
            .expect("app bloqueado deve emitir lacuna anônima");
        assert_eq!(event.state, ActivityState::Unobserved);
        assert_eq!(event.app_id, None);
        assert_eq!(event.quality, ObservationQuality::Gap);

        let json = serde_json::to_string(&event).expect("serialize MinimumActivityEvent");
        for token in forbidden_tokens {
            assert!(
                !json.contains(token),
                "token proibido `{token}` vazou no JSON: {json}"
            );
        }
    }
}

#[test]
fn idle_threshold_transitions_active_and_idle_correctly() {
    let (clock, consent, snap) = setup_active_session(&["editor"]);
    let sensor = Arc::new(MockSensor::new(Some("editor.exe"), 119_999));
    let source = WindowsActivitySource::with_default_idle(
        Arc::clone(&consent),
        Arc::clone(&sensor) as Arc<dyn SensorReader + Send + Sync>,
        Arc::new(SharedFakeClock(clock)),
    );
    assert_eq!(source.idle_threshold_ms(), DEFAULT_IDLE_THRESHOLD_MS);

    let active_ev = source.read(&snap).expect("read").expect("evento ativo");
    assert_eq!(active_ev.state, ActivityState::Active);
    assert_eq!(active_ev.quality, ObservationQuality::Observed);
    assert_eq!(
        active_ev.app_id,
        Some(OpaqueAppId::from_normalized_key("editor"))
    );

    sensor.set_idle(120_000);
    let idle_ev = source.read(&snap).expect("read").expect("evento ocioso");
    assert_eq!(idle_ev.state, ActivityState::Idle);
    assert_eq!(idle_ev.quality, ObservationQuality::EstimatedIdle);
    assert_eq!(
        idle_ev.app_id,
        Some(OpaqueAppId::from_normalized_key("editor"))
    );

    sensor.set_idle(50);
    let back_ev = source.read(&snap).expect("read").expect("retorno ativo");
    assert_eq!(back_ev.state, ActivityState::Active);
    assert_eq!(back_ev.quality, ObservationQuality::Observed);
}

#[test]
fn decodes_wts_reconnect_messages_and_maps_all_lifecycle_events() {
    assert_eq!(
        decode_win32_message(WM_WTSSESSION_CHANGE, WTS_CONSOLE_CONNECT as usize),
        Some(OsSessionEvent::SessionReconnect)
    );
    assert_eq!(
        decode_win32_message(WM_WTSSESSION_CHANGE, WTS_REMOTE_CONNECT as usize),
        Some(OsSessionEvent::SessionReconnect)
    );

    let pairs = [
        (OsSessionEvent::SessionLock, OsLifecycleEvent::SessionLock),
        (
            OsSessionEvent::SessionUnlock,
            OsLifecycleEvent::SessionUnlock,
        ),
        (
            OsSessionEvent::SessionLogoff,
            OsLifecycleEvent::SessionLogoff,
        ),
        (
            OsSessionEvent::SessionDisconnect,
            OsLifecycleEvent::SessionDisconnect,
        ),
        (
            OsSessionEvent::SessionReconnect,
            OsLifecycleEvent::SessionReconnect,
        ),
        (
            OsSessionEvent::SystemSuspend,
            OsLifecycleEvent::SystemSuspend,
        ),
        (OsSessionEvent::SystemResume, OsLifecycleEvent::SystemResume),
    ];
    for (os_ev, lifecycle_ev) in pairs {
        assert_eq!(to_lifecycle_event(os_ev), lifecycle_ev);
    }
}

#[test]
fn b3_activity_sampler_emits_relative_monotonic_non_empty_intervals() {
    let (clock, consent, snap1) = setup_active_session(&["editor"]);
    let session1_id = snap1.session_id.expect("session1_id");
    let sensor = Arc::new(MockSensor::new(Some("editor.exe"), 500));
    let source = Arc::new(WindowsActivitySource::with_default_idle(
        Arc::clone(&consent),
        Arc::clone(&sensor) as Arc<dyn SensorReader + Send + Sync>,
        Arc::new(SharedFakeClock(Arc::clone(&clock))),
    ));

    // Coleta direta com mesmo timestamp e avanço de relógio (inclusive Gap).
    let e0 = source.read(&snap1).expect("read 0").expect("ev 0");
    let e1 = source.read(&snap1).expect("read 1").expect("ev 1");
    clock.advance_ms(250);
    sensor.set_app(None);
    let e2 = source.read(&snap1).expect("read 2").expect("ev 2");
    clock.advance_ms(100);
    sensor.set_app(Some("editor.exe"));
    let e3 = source.read(&snap1).expect("read 3").expect("ev 3");

    assert_eq!(e0.start_ms, 0);
    assert!(e0.end_ms > e0.start_ms);
    assert_eq!(e1.start_ms, e0.end_ms);
    assert!(e1.end_ms > e1.start_ms);
    assert_eq!(e2.start_ms, e1.end_ms);
    assert!(e2.end_ms > e2.start_ms);
    assert_eq!(e2.state, ActivityState::Unobserved);
    assert_eq!(e3.start_ms, e2.end_ms);
    assert!(e3.end_ms > e3.start_ms);

    // Via ActivitySampler real na mesma sessão.
    let sampled = Arc::new(Mutex::new(Vec::<MinimumActivityEvent>::new()));
    let sampled_cb = Arc::clone(&sampled);
    let mut sampler = ActivitySampler::start(
        Arc::clone(&source),
        Arc::clone(&consent),
        Duration::from_micros(200),
        move |ev| {
            sampled_cb.lock().expect("lock sampled").push(ev);
        },
    )
    .expect("sampler start");

    let deadline = Instant::now() + Duration::from_secs(1);
    while sampled.lock().expect("lock sampled").len() < 4 {
        assert!(Instant::now() < deadline, "sampler não emitiu 4 eventos");
        thread::sleep(Duration::from_micros(200));
    }
    let _ = consent
        .stop(Uuid::new_v4(), session1_id, StopReason::UserStopped)
        .expect("stop session 1");
    sampler.stop();

    let events = sampled.lock().expect("lock sampled").clone();
    let mut prev_end = e3.end_ms;
    for ev in &events {
        assert_eq!(ev.session_id, session1_id);
        assert!(ev.end_ms > ev.start_ms, "end_ms deve ser > start_ms");
        assert!(
            ev.start_ms >= prev_end,
            "start_ms deve ser monotônico: {} < {}",
            ev.start_ms,
            prev_end
        );
        prev_end = ev.end_ms;
    }

    // Nova sessão deve reiniciar a linha do tempo em 0.
    clock.advance_ms(5_000);
    let preview2 = consent
        .request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec!["editor".to_owned()],
            AllowedDurationMinutes::M30,
        )
        .expect("request session 2");
    let snap2 = consent
        .confirm(Uuid::new_v4(), preview2.preview_id)
        .expect("confirm session 2");
    let ev_s2 = source.read(&snap2).expect("read s2").expect("ev session 2");
    assert_eq!(ev_s2.session_id, snap2.session_id.expect("session2_id"));
    assert_eq!(ev_s2.start_ms, 0);
    assert!(ev_s2.end_ms > ev_s2.start_ms);
}

#[test]
fn b6_event_gate_stress_zero_callbacks_outside_active_or_wrong_session() {
    let (clock, consent, _snap) = setup_active_session(&["editor"]);
    let sensor = Arc::new(MockSensor::new(Some("editor.exe"), 100));
    let source = Arc::new(WindowsActivitySource::with_default_idle(
        Arc::clone(&consent),
        Arc::clone(&sensor) as Arc<dyn SensorReader + Send + Sync>,
        Arc::new(SharedFakeClock(Arc::clone(&clock))),
    ));

    let consent_cb = Arc::clone(&consent);
    let violations = Arc::new(AtomicU64::new(0));
    let violations_cb = Arc::clone(&violations);
    let count = Arc::new(AtomicU64::new(0));
    let count_cb = Arc::clone(&count);

    let mut sampler = ActivitySampler::start(
        Arc::clone(&source),
        Arc::clone(&consent),
        Duration::ZERO,
        move |ev| {
            let live = consent_cb.snapshot();
            if live.state != SessionState::ActiveMetadata || live.session_id != Some(ev.session_id)
            {
                violations_cb.fetch_add(1, Ordering::SeqCst);
            }
            // Segura o callback brevemente para estressar a barreira `event_gate`.
            thread::sleep(Duration::from_micros(50));
            count_cb.fetch_add(1, Ordering::SeqCst);
        },
    )
    .expect("sampler start");

    for _ in 0..40 {
        let before = count.load(Ordering::SeqCst);
        let deadline = Instant::now() + Duration::from_secs(1);
        while count.load(Ordering::SeqCst) == before {
            assert!(
                Instant::now() < deadline,
                "sampler não emitiu enquanto ativo"
            );
            thread::yield_now();
        }

        let session_id = consent.snapshot().session_id.expect("session_id ativo");
        let _ = consent
            .pause(Uuid::new_v4(), session_id)
            .expect("pause deve suceder");
        let at_pause = count.load(Ordering::SeqCst);
        thread::sleep(Duration::from_millis(2));
        assert_eq!(
            count.load(Ordering::SeqCst),
            at_pause,
            "event_gate deve drenar callbacks antes de pause retornar"
        );

        let _ = consent
            .resume(Uuid::new_v4(), session_id)
            .expect("resume deve suceder");
        let before_stop = count.load(Ordering::SeqCst);
        let stop_deadline = Instant::now() + Duration::from_secs(1);
        while count.load(Ordering::SeqCst) == before_stop {
            assert!(
                Instant::now() < stop_deadline,
                "sampler não emitiu após resume"
            );
            thread::yield_now();
        }

        let _ = consent
            .stop(Uuid::new_v4(), session_id, StopReason::UserStopped)
            .expect("stop deve suceder");
        let at_stop = count.load(Ordering::SeqCst);
        thread::sleep(Duration::from_millis(2));
        assert_eq!(
            count.load(Ordering::SeqCst),
            at_stop,
            "event_gate deve drenar callbacks antes de stop retornar"
        );

        let preview = consent
            .request_session(
                Uuid::new_v4(),
                ConsentMode::Metadata,
                vec!["editor".to_owned()],
                AllowedDurationMinutes::M30,
            )
            .expect("novo request_session");
        let _ = consent
            .confirm(Uuid::new_v4(), preview.preview_id)
            .expect("novo confirm");
    }

    sampler.stop();
    assert_eq!(
        violations.load(Ordering::SeqCst),
        0,
        "nenhum callback pode iniciar fora de ActiveMetadata ou com session_id divergente"
    );
}

#[test]
fn b6_panic_in_on_event_forces_safe_off_without_deadlock() {
    let (clock, consent, _snap) = setup_active_session(&["editor"]);
    let sensor = Arc::new(MockSensor::new(Some("editor.exe"), 100));
    let source = Arc::new(WindowsActivitySource::with_default_idle(
        Arc::clone(&consent),
        Arc::clone(&sensor) as Arc<dyn SensorReader + Send + Sync>,
        Arc::new(SharedFakeClock(clock)),
    ));

    let mut sampler = ActivitySampler::start(
        source,
        Arc::clone(&consent),
        Duration::from_micros(200),
        |_ev| {
            panic!("pânico simulado em on_event");
        },
    )
    .expect("sampler start");

    let deadline = Instant::now() + Duration::from_secs(2);
    while consent.snapshot().state != SessionState::SafeOff {
        assert!(
            Instant::now() < deadline,
            "pânico em on_event deve forçar SAFE_OFF"
        );
        thread::sleep(Duration::from_millis(5));
    }

    let snap = consent.snapshot();
    assert_eq!(snap.state, SessionState::SafeOff);
    assert_eq!(snap.stop_reason, Some(StopReason::SensorError));
    sampler.stop();
}

#[test]
fn n1_pause_span_leaves_gap_for_intervalizer_and_is_not_attributed_to_app() {
    let (clock, consent, snap) = setup_active_session(&["editor"]);
    let session_id = snap.session_id.expect("session_id");
    let sensor = Arc::new(MockSensor::new(Some("editor.exe"), 100));
    let source = WindowsActivitySource::with_default_idle(
        Arc::clone(&consent),
        Arc::clone(&sensor) as Arc<dyn SensorReader + Send + Sync>,
        Arc::new(SharedFakeClock(Arc::clone(&clock))),
    );

    // 5 leituras de 1s antes da pausa → [0..5000].
    let mut last_before_pause = None;
    for _ in 0..5 {
        clock.advance_ms(1_000);
        let ev = source
            .read(&consent.snapshot())
            .expect("read before pause")
            .expect("event before pause");
        assert!(ev.end_ms > ev.start_ms);
        last_before_pause = Some(ev);
    }
    let last_before_pause = last_before_pause.expect("at least one event");
    assert_eq!(last_before_pause.end_ms, 5_000);

    // Pausa por 600s: durante a pausa não emite nada.
    let paused = consent
        .pause(Uuid::new_v4(), session_id)
        .expect("pause session");
    assert_eq!(paused.state, SessionState::Paused);
    clock.advance_ms(600_000);
    assert!(source
        .read(&consent.snapshot())
        .expect("read during pause")
        .is_none());

    // Retoma e avança 1s: o primeiro evento deve começar no instante da retomada (605_000..606_000),
    // deixando o vão de 600_000 ms para o Intervalizer emitir como Unobserved/Gap (AC09).
    let resumed = consent
        .resume(Uuid::new_v4(), session_id)
        .expect("resume session");
    assert_eq!(resumed.state, SessionState::ActiveMetadata);
    clock.advance_ms(1_000);
    let after_resume = source
        .read(&resumed)
        .expect("read after resume")
        .expect("event after resume");
    assert_eq!(after_resume.state, ActivityState::Active);
    assert!(after_resume.app_id.is_some());
    assert_eq!(after_resume.start_ms, 605_000);
    assert_eq!(after_resume.end_ms, 606_000);
    assert_eq!(after_resume.end_ms - after_resume.start_ms, 1_000);
}
