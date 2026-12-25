//! Suíte de testes de integração da fatia S02 (`second-sight-core`).
//!
//! Cobre `AC01`, `AC02`, `AC03`, `AC05`, `AC20`, `AC28`, idempotência,
//! concorrência, vetores SHA-256 e scan estático de APIs proibidas.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::thread;

use second_sight_core::{
    normalize_app_key, sha256_hex, ActivityState, AllowedDurationMinutes, ConsentManager,
    ConsentMode, ConsentService, DefaultPolicyEngine, DomainError, ErrorCode, FakeClock,
    HardDenyCategory, HardDenyList, MinimumActivityEvent, MonotonicClock, ObservationQuality,
    OpaqueAppId, Opportunity, OpportunityConfidence, OpportunityEvidence, OpportunityStatus,
    OsFlags, OsLifecycleEvent, OsState, PolicyConfig, PolicyDecision, PolicyEngine,
    SessionSnapshot, SessionState, StopReason, DEFAULT_PREVIEW_TTL_MS, POLICY_VERSION,
    SCHEMA_VERSION,
};
use uuid::Uuid;

fn default_allowed_keys() -> BTreeSet<String> {
    ["editor", "explorer", "terminal_fixture"]
        .into_iter()
        .map(str::to_owned)
        .collect()
}

fn default_policy() -> PolicyConfig {
    PolicyConfig::new(default_allowed_keys())
}

fn start_active_session(
    mgr: &ConsentManager<FakeClock>,
    apps: Vec<&str>,
    duration: AllowedDurationMinutes,
) -> SessionSnapshot {
    let req_id = Uuid::new_v4();
    let preview = mgr
        .request_session(
            req_id,
            ConsentMode::Metadata,
            apps.into_iter().map(str::to_owned).collect(),
            duration,
        )
        .expect("request_session deve aprovar apps permitidos");
    mgr.confirm(Uuid::new_v4(), preview.preview_id)
        .expect("confirm deve ativar sessão")
}

#[test]
fn sha256_vectors_and_opaque_app_id_determinism() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    let a1 = OpaqueAppId::from_normalized_key("editor");
    let a2 = OpaqueAppId::from_normalized_key("editor");
    let b = OpaqueAppId::from_normalized_key("explorer");

    assert_eq!(a1, a2);
    assert_ne!(a1, b);

    // Verifica bits RFC 4122 (versão 5 e variante 10xx).
    let bytes = a1.as_uuid().into_bytes();
    assert_eq!(bytes[6] >> 4, 5);
    assert_eq!(bytes[8] >> 6, 2);
}

#[test]
fn ac01_starts_off_and_denies_observation_without_consent() {
    let mgr = ConsentManager::new(FakeClock::new(0), default_policy());
    let service: &dyn ConsentService = &mgr;
    let snap = service.snapshot();
    assert_eq!(snap.state, SessionState::Off);
    assert_eq!(snap.mode, ConsentMode::Off);
    assert!(snap.session_id.is_none());

    let decision = mgr.can_observe(&snap, "editor", ConsentMode::Metadata, OsState::Active, 10);
    assert_eq!(
        decision,
        PolicyDecision::Deny {
            reason: ErrorCode::ConsentRequired
        }
    );
}

#[test]
fn valid_lifecycle_transitions_off_pending_active_paused_active_off() {
    let clock = FakeClock::new(1_000);
    let mgr = ConsentManager::new(clock, default_policy());

    let preview = mgr
        .request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec!["editor".into(), "explorer".into()],
            AllowedDurationMinutes::M30,
        )
        .unwrap();
    assert_eq!(mgr.snapshot().state, SessionState::ConsentPending);

    // Não pode observar enquanto ConsentPending.
    assert_eq!(
        mgr.can_observe(
            &mgr.snapshot(),
            "editor",
            ConsentMode::Metadata,
            OsState::Active,
            1_000
        ),
        PolicyDecision::Deny {
            reason: ErrorCode::ConsentRequired
        }
    );

    let active = mgr.confirm(Uuid::new_v4(), preview.preview_id).unwrap();
    assert_eq!(active.state, SessionState::ActiveMetadata);
    assert_eq!(active.mode, ConsentMode::Metadata);
    assert_eq!(active.started_at_ms, Some(1_000));
    assert_eq!(active.expires_at_ms, 1_000 + 30 * 60_000);
    let session_id = active.session_id.unwrap();

    // Observação permitida para app na allowlist.
    assert_eq!(
        mgr.can_observe(
            &active,
            "EDITOR.EXE",
            ConsentMode::Metadata,
            OsState::Active,
            2_000
        ),
        PolicyDecision::Allow {
            app_id: OpaqueAppId::from_normalized_key("editor")
        }
    );

    // Pause.
    let paused = mgr.pause(Uuid::new_v4(), session_id).unwrap();
    assert_eq!(paused.state, SessionState::Paused);
    assert_eq!(
        mgr.can_observe(
            &paused,
            "editor",
            ConsentMode::Metadata,
            OsState::Active,
            2_500
        ),
        PolicyDecision::Deny {
            reason: ErrorCode::ConsentRequired
        }
    );

    // Resume válido enquanto não expirado e SO ativo.
    let resumed = mgr.resume(Uuid::new_v4(), session_id).unwrap();
    assert_eq!(resumed.state, SessionState::ActiveMetadata);

    // Stop.
    let stopped = mgr
        .stop(Uuid::new_v4(), session_id, StopReason::UserStopped)
        .unwrap();
    assert_eq!(stopped.state, SessionState::Off);
    assert_eq!(stopped.stop_reason, Some(StopReason::UserStopped));
}

#[test]
fn invalid_state_transitions_are_rejected() {
    let mgr = ConsentManager::new(FakeClock::new(0), default_policy());
    let random_id = Uuid::new_v4();

    // Em OFF: não pode confirm, pause, resume, stop.
    assert_eq!(
        mgr.confirm(Uuid::new_v4(), random_id).unwrap_err().code,
        ErrorCode::ConsentRequired
    );
    assert_eq!(
        mgr.pause(Uuid::new_v4(), random_id).unwrap_err().code,
        ErrorCode::ConsentRequired
    );
    assert_eq!(
        mgr.resume(Uuid::new_v4(), random_id).unwrap_err().code,
        ErrorCode::ConsentRequired
    );
    assert_eq!(
        mgr.stop(Uuid::new_v4(), random_id, StopReason::UserStopped)
            .unwrap_err()
            .code,
        ErrorCode::ConsentRequired
    );

    // Modos não permitidos e lista vazia.
    assert_eq!(
        mgr.request_session(
            Uuid::new_v4(),
            ConsentMode::OnDemand,
            vec!["editor".into()],
            AllowedDurationMinutes::M15,
        )
        .unwrap_err()
        .code,
        ErrorCode::Unsupported
    );
    assert_eq!(
        mgr.request_session(
            Uuid::new_v4(),
            ConsentMode::Off,
            vec!["editor".into()],
            AllowedDurationMinutes::M15,
        )
        .unwrap_err()
        .code,
        ErrorCode::DeniedScope
    );
    assert_eq!(
        mgr.request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec![],
            AllowedDurationMinutes::M15,
        )
        .unwrap_err()
        .code,
        ErrorCode::InvalidInput
    );

    // Preview divergente e sessão ativa não aceita novo request.
    let preview = mgr
        .request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec!["editor".into()],
            AllowedDurationMinutes::M15,
        )
        .unwrap();
    assert_eq!(
        mgr.confirm(Uuid::new_v4(), Uuid::new_v4())
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );
    let active = mgr.confirm(Uuid::new_v4(), preview.preview_id).unwrap();
    let sid = active.session_id.unwrap();

    assert_eq!(
        mgr.request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec!["editor".into()],
            AllowedDurationMinutes::M15,
        )
        .unwrap_err()
        .code,
        ErrorCode::InvalidInput
    );
    // Resume a partir de ACTIVE_METADATA é inválido.
    assert_eq!(
        mgr.resume(Uuid::new_v4(), sid).unwrap_err().code,
        ErrorCode::ConsentRequired
    );
    // Pause com session_id incorreto é inválido.
    assert_eq!(
        mgr.pause(Uuid::new_v4(), Uuid::new_v4()).unwrap_err().code,
        ErrorCode::InvalidInput
    );
}

#[test]
fn idempotency_by_request_id_and_concurrency() {
    let mgr = Arc::new(ConsentManager::new(FakeClock::new(0), default_policy()));

    let req_id = Uuid::new_v4();
    let p1 = mgr
        .request_session(
            req_id,
            ConsentMode::Metadata,
            vec!["editor".into()],
            AllowedDurationMinutes::M30,
        )
        .unwrap();
    let p2 = mgr
        .request_session(
            req_id,
            ConsentMode::Metadata,
            vec!["editor".into()],
            AllowedDurationMinutes::M30,
        )
        .unwrap();
    assert_eq!(p1, p2);

    let confirm_id = Uuid::new_v4();
    let s1 = mgr.confirm(confirm_id, p1.preview_id).unwrap();
    let s2 = mgr.confirm(confirm_id, p1.preview_id).unwrap();
    assert_eq!(s1, s2);
    let sid = s1.session_id.unwrap();

    let pause_id = Uuid::new_v4();
    let pa1 = mgr.pause(pause_id, sid).unwrap();
    let pa2 = mgr.pause(pause_id, sid).unwrap();
    assert_eq!(pa1, pa2);

    let resume_id = Uuid::new_v4();
    let r1 = mgr.resume(resume_id, sid).unwrap();
    let r2 = mgr.resume(resume_id, sid).unwrap();
    assert_eq!(r1, r2);

    // Concorrência multi-thread com o mesmo request_id de stop.
    let stop_id = Uuid::new_v4();
    let mut handles = Vec::new();
    for _ in 0..8 {
        let mgr_cloned = Arc::clone(&mgr);
        handles.push(thread::spawn(move || {
            mgr_cloned.stop(stop_id, sid, StopReason::UserStopped)
        }));
    }
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    for res in &results {
        assert_eq!(res.as_ref().unwrap().state, SessionState::Off);
    }
    assert!(results
        .windows(2)
        .all(|w| w[0].as_ref().unwrap() == w[1].as_ref().unwrap()));
}

#[test]
fn monotonic_expiration_closes_session_and_denies_observation() {
    let clock = Arc::new(FakeClock::new(100));
    let mgr = ConsentManager::new(SharedFakeClock(Arc::clone(&clock)), default_policy());

    let preview = mgr
        .request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec!["editor".into()],
            AllowedDurationMinutes::M15,
        )
        .unwrap();
    let active = mgr.confirm(Uuid::new_v4(), preview.preview_id).unwrap();
    let sid = active.session_id.unwrap();

    assert!(mgr.tick_expiration().is_none());

    // Avança exatamente até a expiração.
    clock.advance_ms(AllowedDurationMinutes::M15.as_ms());
    assert_eq!(
        mgr.can_observe(
            &active,
            "editor",
            ConsentMode::Metadata,
            OsState::Active,
            clock.now_ms(),
        ),
        PolicyDecision::Deny {
            reason: ErrorCode::SessionExpired
        }
    );

    let expired = mgr.tick_expiration().expect("deve encerrar por expiração");
    assert_eq!(expired.state, SessionState::Off);
    assert_eq!(expired.stop_reason, Some(StopReason::Expired));

    // Não pode retomar após expiração.
    assert_eq!(
        mgr.resume(Uuid::new_v4(), sid).unwrap_err().code,
        ErrorCode::ConsentRequired
    );
}

#[test]
fn preview_expiration_returns_session_expired() {
    let clock = Arc::new(FakeClock::new(0));
    let mgr = ConsentManager::new(SharedFakeClock(Arc::clone(&clock)), default_policy());

    let preview = mgr
        .request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec!["editor".into()],
            AllowedDurationMinutes::M15,
        )
        .unwrap();

    clock.advance_ms(DEFAULT_PREVIEW_TTL_MS);
    let err = mgr.confirm(Uuid::new_v4(), preview.preview_id).unwrap_err();
    assert_eq!(err.code, ErrorCode::SessionExpired);
    assert_eq!(mgr.snapshot().state, SessionState::Off);
}

#[test]
fn ac28_hard_deny_blocks_all_nine_categories_even_when_allowlisted() {
    let samples: Vec<(&str, HardDenyCategory)> = vec![
        ("chrome", HardDenyCategory::Browser),
        (
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            HardDenyCategory::Browser,
        ),
        ("MSEDGE.EXE", HardDenyCategory::Browser),
        ("browser_bank_fixture", HardDenyCategory::Browser),
        ("outlook", HardDenyCategory::Email),
        ("thunderbird.exe", HardDenyCategory::Email),
        ("email_fixture", HardDenyCategory::Email),
        ("slack", HardDenyCategory::Messaging),
        ("teams.exe", HardDenyCategory::Messaging),
        ("whatsapp", HardDenyCategory::Messaging),
        ("1password", HardDenyCategory::PasswordManager),
        ("bitwarden.exe", HardDenyCategory::PasswordManager),
        ("keepassxc", HardDenyCategory::PasswordManager),
        ("password_mgr_fixture", HardDenyCategory::PasswordManager),
        ("itau", HardDenyCategory::Finance),
        ("nubank", HardDenyCategory::Finance),
        ("bank_portal", HardDenyCategory::Finance),
        ("ssh", HardDenyCategory::SensitiveTerminal),
        ("putty.exe", HardDenyCategory::SensitiveTerminal),
        ("vault", HardDenyCategory::SensitiveTerminal),
        ("kubectl", HardDenyCategory::SensitiveTerminal),
        ("vpn", HardDenyCategory::VpnCorporate),
        ("wireguard.exe", HardDenyCategory::VpnCorporate),
        ("forticlient", HardDenyCategory::VpnCorporate),
        ("mstsc", HardDenyCategory::RemoteDesktop),
        ("anydesk.exe", HardDenyCategory::RemoteDesktop),
        ("teamviewer", HardDenyCategory::RemoteDesktop),
        ("regedit", HardDenyCategory::AdminTool),
        ("taskmgr.exe", HardDenyCategory::AdminTool),
        ("powershell_ise", HardDenyCategory::AdminTool),
        ("cmd_admin", HardDenyCategory::AdminTool),
    ];

    // Coloca propositalmente TODOS os apps bloqueados na allowlist.
    let mut poisoned_keys = default_allowed_keys();
    for (raw, _) in &samples {
        poisoned_keys.insert((*raw).to_owned());
    }
    let policy = PolicyConfig::new(poisoned_keys);
    let engine = DefaultPolicyEngine::new(policy.clone());
    let mgr = ConsentManager::new(FakeClock::new(0), policy);

    let active = start_active_session(
        &mgr,
        vec!["editor", "explorer"],
        AllowedDurationMinutes::M30,
    );

    for (raw, expected_category) in &samples {
        let normalized = normalize_app_key(raw).expect("sample deve normalizar");
        assert_eq!(
            HardDenyList::classify(&normalized),
            Some(*expected_category),
            "categoria divergente para amostra {normalized}"
        );
        assert!(HardDenyList::is_denied(&normalized));

        // Mesmo que alguém injete o OpaqueAppId no snapshot, PolicyEngine ainda nega.
        let mut forged = active.clone();
        forged
            .allowed_app_ids
            .insert(OpaqueAppId::from_normalized_key(&normalized));
        assert_eq!(
            engine.can_observe(&forged, raw, ConsentMode::Metadata, OsState::Active, 100),
            PolicyDecision::Deny {
                reason: ErrorCode::DeniedScope
            }
        );

        // ConsentManager também nega request_session com mensagem redigida.
        let err = mgr
            .request_session(
                Uuid::new_v4(),
                ConsentMode::Metadata,
                vec![(*raw).to_owned()],
                AllowedDurationMinutes::M15,
            )
            .unwrap_err();
        // Como já existe sessão ativa, encerramos em teste separado abaixo; aqui
        // validamos o bloqueio em um manager limpo.
        assert!(matches!(
            err.code,
            ErrorCode::InvalidInput | ErrorCode::DeniedScope
        ));
    }

    // Testa request_session limpo para cada amostra bloqueada e verifica redação.
    for (raw, _) in &samples {
        let fresh = ConsentManager::new(FakeClock::new(0), default_policy());
        let err = fresh
            .request_session(
                Uuid::new_v4(),
                ConsentMode::Metadata,
                vec![(*raw).to_owned()],
                AllowedDurationMinutes::M15,
            )
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::DeniedScope);
        assert!(
            !err.message.to_lowercase().contains(&raw.to_lowercase()),
            "mensagem de erro não deve vazar nome do app bloqueado"
        );
    }

    // Apps benignos NÃO são bloqueados pela HardDenyList.
    for benign in [
        "editor",
        "explorer",
        "terminal_fixture",
        "code",
        "notepad",
        "windowsterminal",
    ] {
        assert!(
            !HardDenyList::is_denied(benign),
            "{benign} não deve ser bloqueado"
        );
    }
}

#[test]
fn normalize_app_key_rejects_invalid_and_ambiguous_inputs() {
    assert_eq!(normalize_app_key(""), None);
    assert_eq!(normalize_app_key("   "), None);
    assert_eq!(normalize_app_key(" editor"), None);
    assert_eq!(normalize_app_key("editor "), None);
    assert_eq!(normalize_app_key("ed\nitor"), None);
    assert_eq!(normalize_app_key("../editor.exe"), None);
    assert_eq!(normalize_app_key(".exe"), None);
    assert_eq!(normalize_app_key("."), None);
    assert_eq!(
        normalize_app_key(r"C:\Apps\MyEditor\Editor.EXE"),
        Some("editor".to_owned())
    );
    assert_eq!(
        normalize_app_key("/opt/apps/terminal_fixture.exe"),
        Some("terminal_fixture".to_owned())
    );
}

#[test]
fn ac05_lock_suspend_resume_keeps_locked_and_forbids_auto_resume() {
    let mgr = ConsentManager::new(FakeClock::new(0), default_policy());
    let active = start_active_session(&mgr, vec!["editor"], AllowedDurationMinutes::M30);
    let sid = active.session_id.unwrap();

    // Lock + Suspend.
    let s1 = mgr.handle_os_event(OsLifecycleEvent::SessionLock);
    assert_eq!(s1.state, SessionState::SafeOff);
    assert_eq!(s1.stop_reason, Some(StopReason::SessionLocked));
    assert!(s1.os_flags.locked);
    assert!(!s1.os_flags.suspended);

    let s2 = mgr.handle_os_event(OsLifecycleEvent::SystemSuspend);
    assert_eq!(s2.state, SessionState::SafeOff);
    assert!(s2.os_flags.locked);
    assert!(s2.os_flags.suspended);
    assert_eq!(mgr.effective_os_state(), OsState::Locked);

    // Resume limpa APENAS suspended; locked permanece true!
    let s3 = mgr.handle_os_event(OsLifecycleEvent::SystemResume);
    assert_eq!(s3.state, SessionState::SafeOff);
    assert!(
        s3.os_flags.locked,
        "locked deve permanecer true após resume"
    );
    assert!(!s3.os_flags.suspended, "suspended deve ser limpo no resume");
    assert_eq!(mgr.effective_os_state(), OsState::Locked);

    // Proibido retomar enquanto locked / SAFE_OFF.
    assert_eq!(
        mgr.resume(Uuid::new_v4(), sid).unwrap_err().code,
        ErrorCode::Locked
    );

    // Unlock limpa locked, mas NÃO retoma automaticamente.
    let s4 = mgr.handle_os_event(OsLifecycleEvent::SessionUnlock);
    assert!(!s4.os_flags.locked);
    assert_eq!(s4.state, SessionState::SafeOff);
    assert_eq!(mgr.effective_os_state(), OsState::Active);

    // Resume continua proibido a partir de SAFE_OFF.
    assert_eq!(
        mgr.resume(Uuid::new_v4(), sid).unwrap_err().code,
        ErrorCode::ConsentRequired
    );

    // Reset só volta para OFF, nunca ACTIVE_METADATA.
    let reset = mgr.reset_safe_off_to_off().unwrap();
    assert_eq!(reset.state, SessionState::Off);
}

#[test]
fn os_flags_precedence_is_fail_closed() {
    let flags = OsFlags {
        locked: true,
        suspended: true,
        logged_off: false,
        disconnected: false,
        indicator_healthy: false,
    };
    assert_eq!(flags.to_effective_os_state(), OsState::Unavailable);

    let flags = OsFlags {
        indicator_healthy: true,
        logged_off: true,
        locked: true,
        ..OsFlags::default()
    };
    assert_eq!(flags.to_effective_os_state(), OsState::LoggedOff);
}

#[test]
fn ac20_corrupted_policy_and_indicator_failure_force_safe_off() {
    let mgr = ConsentManager::new(FakeClock::new(0), default_policy());
    let active = start_active_session(&mgr, vec!["editor"], AllowedDurationMinutes::M30);
    let sid = active.session_id.unwrap();

    // Falha de indicador força SAFE_OFF.
    let s = mgr.handle_os_event(OsLifecycleEvent::IndicatorFailed);
    assert_eq!(s.state, SessionState::SafeOff);
    assert_eq!(s.stop_reason, Some(StopReason::IndicatorFailure));
    assert_eq!(mgr.effective_os_state(), OsState::Unavailable);
    assert_eq!(
        mgr.reset_safe_off_to_off().unwrap_err().code,
        ErrorCode::PolicyUnavailable
    );

    // Recuperação do indicador não retoma sessão.
    let s = mgr.handle_os_event(OsLifecycleEvent::IndicatorRecovered);
    assert_eq!(s.state, SessionState::SafeOff);
    assert_eq!(
        mgr.reset_safe_off_to_off().unwrap().state,
        SessionState::Off
    );

    // Corrupção de política via update_policy força SAFE_OFF.
    let _active2 = start_active_session(&mgr, vec!["editor"], AllowedDurationMinutes::M15);
    let err = mgr.update_policy(PolicyConfig::corrupted()).unwrap_err();
    assert_eq!(err.code, ErrorCode::PolicyUnavailable);
    assert_eq!(mgr.snapshot().state, SessionState::SafeOff);
    assert!(!mgr.is_policy_healthy());
    assert_eq!(
        mgr.resume(Uuid::new_v4(), sid).unwrap_err().code,
        ErrorCode::PolicyUnavailable
    );

    // Política válida restaura saúde e permite reset para OFF (nunca ACTIVE).
    mgr.update_policy(default_policy()).unwrap();
    assert!(mgr.is_policy_healthy());
    assert_eq!(
        mgr.reset_safe_off_to_off().unwrap().state,
        SessionState::Off
    );
}

#[test]
fn ac03_policy_scope_change_stops_live_session() {
    let mgr = ConsentManager::new(FakeClock::new(0), default_policy());
    let active = start_active_session(&mgr, vec!["editor"], AllowedDurationMinutes::M30);
    let sid = active.session_id.unwrap();

    let mut new_keys = default_allowed_keys();
    new_keys.insert("notepad".to_owned());
    mgr.update_policy(PolicyConfig::new(new_keys)).unwrap();

    let snap = mgr.snapshot();
    assert_eq!(snap.state, SessionState::Off);
    assert_eq!(snap.stop_reason, Some(StopReason::ScopeChanged));
    assert_eq!(
        mgr.resume(Uuid::new_v4(), sid).unwrap_err().code,
        ErrorCode::ConsentRequired
    );
}

#[test]
fn domain_dtos_round_trip_json() {
    let event = MinimumActivityEvent {
        schema_version: SCHEMA_VERSION,
        session_id: Uuid::new_v4(),
        consent_id: Uuid::new_v4(),
        app_id: Some(OpaqueAppId::from_normalized_key("editor")),
        state: ActivityState::Active,
        start_ms: 12_000,
        end_ms: 38_000,
        quality: ObservationQuality::Observed,
    };
    let json = serde_json::to_string(&event).unwrap();
    let decoded: MinimumActivityEvent = serde_json::from_str(&json).unwrap();
    assert_eq!(event, decoded);

    let opp = Opportunity {
        schema_version: SCHEMA_VERSION,
        id: Uuid::new_v4(),
        session_id: Uuid::new_v4(),
        rule_key: "R01".to_owned(),
        rule_version: 1,
        kind: "transition_pair".to_owned(),
        hypothesis: "Talvez seja possível reduzir alternâncias.".to_owned(),
        confidence: OpportunityConfidence::Low,
        status: OpportunityStatus::NeedsConfirmation,
        evidence: OpportunityEvidence {
            id: Uuid::new_v4(),
            observation_kind: "authorized_app_transitions".to_owned(),
            interval_ids: vec![Uuid::new_v4()],
            count: 6,
            window_ms: 600_000,
            coverage_bps: 8_500,
            bounded_range: "0..600000".to_owned(),
        },
        limitation: "Trocas de aplicativo não comprovam desperdício.".to_owned(),
        next_action: "Confirmar se ambas as janelas são necessárias.".to_owned(),
        created_at: "2026-12-25T00:00:00Z".to_owned(),
    };
    assert!((opp.evidence.coverage_ratio() - 0.85).abs() < f64::EPSILON);
    let opp_json = serde_json::to_string(&opp).unwrap();
    let opp_decoded: Opportunity = serde_json::from_str(&opp_json).unwrap();
    assert_eq!(opp, opp_decoded);

    let err = DomainError::new(ErrorCode::DeniedScope, "escopo negado");
    let err_json = serde_json::to_string(&err).unwrap();
    assert!(err_json.contains("DENIED_SCOPE"));
    assert_eq!(serde_json::from_str::<DomainError>(&err_json).unwrap(), err);
    assert_eq!(POLICY_VERSION, "1.0.0");
}

#[test]
fn static_scan_core_src_has_no_forbidden_apis() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let forbidden = [
        "std::net",
        "std::process::Command",
        "std::fs",
        "reqwest",
        "tokio::net",
        "windows::",
    ];

    let mut scanned = 0usize;
    for entry in fs::read_dir(&src_dir).expect("ler diretório src/") {
        let entry = entry.expect("entrada válida");
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        scanned += 1;
        let content = fs::read_to_string(&path).expect("ler arquivo .rs");
        let normalized = content.replace("\r\n", "\n");
        let prod_code = normalized
            .split("\n#[cfg(test)]\nmod tests")
            .next()
            .unwrap_or(&normalized);

        for token in forbidden {
            assert!(
                !prod_code.contains(token),
                "token proibido `{token}` encontrado em {}",
                path.display()
            );
        }
    }
    assert!(scanned >= 6, "esperava ao menos 6 arquivos .rs em src/");
}

/// Helper para compartilhar `FakeClock` entre o teste e o `ConsentManager`.
struct SharedFakeClock(Arc<FakeClock>);

impl second_sight_core::MonotonicClock for SharedFakeClock {
    fn now_ms(&self) -> u64 {
        self.0.now_ms()
    }
}
