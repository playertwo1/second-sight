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
    ConsentMode, ConsentService, DefaultPolicyEngine, DomainError, ErrorCode, ExportFormat,
    ExportPreview, ExportReceipt, ExportSelection, ExportService, FakeClock, HardDenyCategory,
    HardDenyList, MinimumActivityEvent, MonotonicClock, ObservationQuality, OpaqueAppId,
    Opportunity, OpportunityConfidence, OpportunityEvidence, OpportunityStatus, OsFlags,
    OsLifecycleEvent, OsState, PolicyConfig, PolicyDecision, PolicyEngine, SessionSnapshot,
    SessionState, StopReason, TrialRecord, TrialService, TrialSummary, DEFAULT_PREVIEW_TTL_MS,
    MAX_IDEMPOTENCY_ENTRIES, POLICY_VERSION, SCHEMA_VERSION,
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

fn start_active_session<C: MonotonicClock>(
    mgr: &ConsentManager<C>,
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
    for benign in ["editor", "explorer", "terminal_fixture", "code", "notepad"] {
        assert!(
            !HardDenyList::is_denied(benign),
            "{benign} não deve ser bloqueado"
        );
    }
}

#[test]
fn b3_strict_hard_deny_and_normalization_cases() {
    let denied_cases: &[(&str, HardDenyCategory)] = &[
        // Terminal/SSH (decisão estrita §3.1)
        ("powershell", HardDenyCategory::SensitiveTerminal),
        ("pwsh", HardDenyCategory::SensitiveTerminal),
        ("cmd", HardDenyCategory::SensitiveTerminal),
        ("wsl", HardDenyCategory::SensitiveTerminal),
        ("bash", HardDenyCategory::SensitiveTerminal),
        ("git-bash", HardDenyCategory::SensitiveTerminal),
        ("wt", HardDenyCategory::SensitiveTerminal),
        ("windowsterminal", HardDenyCategory::SensitiveTerminal),
        ("conhost", HardDenyCategory::SensitiveTerminal),
        ("ssh-agent", HardDenyCategory::SensitiveTerminal),
        ("puttygen", HardDenyCategory::SensitiveTerminal),
        ("plink", HardDenyCategory::SensitiveTerminal),
        ("mobaxterm", HardDenyCategory::SensitiveTerminal),
        ("Docker Desktop.exe", HardDenyCategory::SensitiveTerminal),
        // VPN/corporativo
        ("vpnui", HardDenyCategory::VpnCorporate),
        ("PanGPA", HardDenyCategory::VpnCorporate),
        ("tailscale-ipn", HardDenyCategory::VpnCorporate),
        ("vmware-view", HardDenyCategory::VpnCorporate),
        ("wfica32", HardDenyCategory::VpnCorporate),
        // Administração
        ("procexp64", HardDenyCategory::AdminTool),
        ("procmon64", HardDenyCategory::AdminTool),
        ("regedt32", HardDenyCategory::AdminTool),
        // RDP
        ("msrdc", HardDenyCategory::RemoteDesktop),
        // Navegador
        ("iexplore", HardDenyCategory::Browser),
        ("opera_gx", HardDenyCategory::Browser),
        // Mensageria
        ("msteams", HardDenyCategory::Messaging),
        ("WhatsApp.Root.exe", HardDenyCategory::Messaging),
        // Banco/Finanças com diacríticos e múltiplos segmentos
        ("Itaú.exe", HardDenyCategory::Finance),
        ("Banco do Brasil.exe", HardDenyCategory::Finance),
    ];

    for (raw, expected) in denied_cases {
        assert_eq!(
            HardDenyList::classify(raw),
            Some(*expected),
            "esperava {expected:?} para {raw}"
        );
        assert!(HardDenyList::is_denied(raw), "{raw} deve ser negado");

        let fresh = ConsentManager::new(FakeClock::new(0), default_policy());
        let err = fresh
            .request_session(
                Uuid::new_v4(),
                ConsentMode::Metadata,
                vec![(*raw).to_owned()],
                AllowedDurationMinutes::M15,
            )
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::DeniedScope, "erro esperado para {raw}");
    }

    // Entradas ambíguas, residuais ou não-ASCII rejeitadas por normalize_app_key.
    for invalid in [
        "chrome.exe.exe",
        "chrome.",
        "chrome.exe.",
        "C:chrome.exe",
        "chrome.exe:x",
        "chrome\u{200B}",
        "chrome\u{202E}",
        "\u{0441}hrome", // 'с' cirílico
        "Itaú.exe",
    ] {
        assert_eq!(
            normalize_app_key(invalid),
            None,
            "normalize_app_key deveria rejeitar {invalid:?}"
        );
        let fresh = ConsentManager::new(FakeClock::new(0), default_policy());
        let err = fresh
            .request_session(
                Uuid::new_v4(),
                ConsentMode::Metadata,
                vec![invalid.to_owned()],
                AllowedDurationMinutes::M15,
            )
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::DeniedScope);
    }

    // Benignos continuam permitidos.
    for benign in ["editor", "explorer", "terminal_fixture", "code", "notepad"] {
        assert!(!HardDenyList::is_denied(benign));
        assert_eq!(normalize_app_key(benign), Some(benign.to_owned()));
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
fn b1_can_observe_denies_stale_snapshot_after_all_state_changes() {
    // 1. stop
    {
        let mgr = ConsentManager::new(FakeClock::new(0), default_policy());
        let confirm_snap = start_active_session(&mgr, vec!["editor"], AllowedDurationMinutes::M30);
        let sid = confirm_snap.session_id.unwrap();
        mgr.stop(Uuid::new_v4(), sid, StopReason::UserStopped)
            .unwrap();
        assert!(matches!(
            mgr.can_observe(
                &confirm_snap,
                "editor",
                ConsentMode::Metadata,
                OsState::Active,
                10
            ),
            PolicyDecision::Deny { .. }
        ));
    }
    // 2. pause
    {
        let mgr = ConsentManager::new(FakeClock::new(0), default_policy());
        let confirm_snap = start_active_session(&mgr, vec!["editor"], AllowedDurationMinutes::M30);
        let sid = confirm_snap.session_id.unwrap();
        mgr.pause(Uuid::new_v4(), sid).unwrap();
        assert!(matches!(
            mgr.can_observe(
                &confirm_snap,
                "editor",
                ConsentMode::Metadata,
                OsState::Active,
                10
            ),
            PolicyDecision::Deny { .. }
        ));
    }
    // 3. lock + unlock
    {
        let mgr = ConsentManager::new(FakeClock::new(0), default_policy());
        let confirm_snap = start_active_session(&mgr, vec!["editor"], AllowedDurationMinutes::M30);
        let _ = mgr.handle_os_event(OsLifecycleEvent::SessionLock);
        let _ = mgr.handle_os_event(OsLifecycleEvent::SessionUnlock);
        assert!(matches!(
            mgr.can_observe(
                &confirm_snap,
                "editor",
                ConsentMode::Metadata,
                OsState::Active,
                10
            ),
            PolicyDecision::Deny { .. }
        ));
    }
    // 4. suspend
    {
        let mgr = ConsentManager::new(FakeClock::new(0), default_policy());
        let confirm_snap = start_active_session(&mgr, vec!["editor"], AllowedDurationMinutes::M30);
        let _ = mgr.handle_os_event(OsLifecycleEvent::SystemSuspend);
        assert!(matches!(
            mgr.can_observe(
                &confirm_snap,
                "editor",
                ConsentMode::Metadata,
                OsState::Active,
                10
            ),
            PolicyDecision::Deny { .. }
        ));
    }
    // 5. indicator
    {
        let mgr = ConsentManager::new(FakeClock::new(0), default_policy());
        let confirm_snap = start_active_session(&mgr, vec!["editor"], AllowedDurationMinutes::M30);
        let _ = mgr.handle_os_event(OsLifecycleEvent::IndicatorFailed);
        assert!(matches!(
            mgr.can_observe(
                &confirm_snap,
                "editor",
                ConsentMode::Metadata,
                OsState::Active,
                10
            ),
            PolicyDecision::Deny { .. }
        ));
    }
    // 6. scope change
    {
        let mgr = ConsentManager::new(FakeClock::new(0), default_policy());
        let confirm_snap = start_active_session(&mgr, vec!["editor"], AllowedDurationMinutes::M30);
        let mut new_keys = default_allowed_keys();
        new_keys.insert("notepad".to_owned());
        mgr.update_policy(PolicyConfig::new(new_keys)).unwrap();
        assert!(matches!(
            mgr.can_observe(
                &confirm_snap,
                "editor",
                ConsentMode::Metadata,
                OsState::Active,
                10
            ),
            PolicyDecision::Deny { .. }
        ));
    }
    // Snapshot forjado com app extra não pode driblar o allowed_app_ids interno.
    {
        let mgr = ConsentManager::new(FakeClock::new(0), default_policy());
        let confirm_snap = start_active_session(&mgr, vec!["editor"], AllowedDurationMinutes::M30);
        let mut forged = confirm_snap.clone();
        forged
            .allowed_app_ids
            .insert(OpaqueAppId::from_normalized_key("explorer"));
        assert_eq!(
            mgr.can_observe(
                &forged,
                "explorer",
                ConsentMode::Metadata,
                OsState::Active,
                10
            ),
            PolicyDecision::Deny {
                reason: ErrorCode::DeniedScope
            }
        );
    }
    // Relógio interno adiantado vence now_ms passado pelo chamador.
    {
        let clock = Arc::new(FakeClock::new(0));
        let mgr = ConsentManager::new(SharedFakeClock(Arc::clone(&clock)), default_policy());
        let confirm_snap = start_active_session(&mgr, vec!["editor"], AllowedDurationMinutes::M15);
        clock.advance_ms(AllowedDurationMinutes::M15.as_ms());
        assert_eq!(
            mgr.can_observe(
                &confirm_snap,
                "editor",
                ConsentMode::Metadata,
                OsState::Active,
                5
            ),
            PolicyDecision::Deny {
                reason: ErrorCode::SessionExpired
            }
        );
    }
    // os_state mais restritivo vindo do chamador é respeitado.
    {
        let mgr = ConsentManager::new(FakeClock::new(0), default_policy());
        let confirm_snap = start_active_session(&mgr, vec!["editor"], AllowedDurationMinutes::M30);
        assert_eq!(
            mgr.can_observe(
                &confirm_snap,
                "editor",
                ConsentMode::Metadata,
                OsState::Unavailable,
                10
            ),
            PolicyDecision::Deny {
                reason: ErrorCode::PolicyUnavailable
            }
        );
        assert_eq!(
            mgr.can_observe(
                &confirm_snap,
                "editor",
                ConsentMode::Metadata,
                OsState::Locked,
                10
            ),
            PolicyDecision::Deny {
                reason: ErrorCode::Locked
            }
        );
    }
}

#[test]
fn b2_idempotency_replay_checks_state_params_and_fifo_limit() {
    // Replay após stop, lock, suspend, indicator e expiração deve retornar o erro real.
    let clock = Arc::new(FakeClock::new(0));
    let mgr = ConsentManager::new(SharedFakeClock(Arc::clone(&clock)), default_policy());

    let req_id = Uuid::new_v4();
    let p = mgr
        .request_session(
            req_id,
            ConsentMode::Metadata,
            vec!["editor".into()],
            AllowedDurationMinutes::M15,
        )
        .unwrap();
    // Parâmetros divergentes no mesmo request_id.
    assert_eq!(
        mgr.request_session(
            req_id,
            ConsentMode::Metadata,
            vec!["explorer".into()],
            AllowedDurationMinutes::M15,
        )
        .unwrap_err()
        .code,
        ErrorCode::InvalidInput
    );

    let confirm_id = Uuid::new_v4();
    let s = mgr.confirm(confirm_id, p.preview_id).unwrap();
    let sid = s.session_id.unwrap();
    // confirm com preview divergente.
    assert_eq!(
        mgr.confirm(confirm_id, Uuid::new_v4()).unwrap_err().code,
        ErrorCode::InvalidInput
    );
    // Replay de request_session após confirmação não está mais ConsentPending.
    assert_eq!(
        mgr.request_session(
            req_id,
            ConsentMode::Metadata,
            vec!["editor".into()],
            AllowedDurationMinutes::M15,
        )
        .unwrap_err()
        .code,
        ErrorCode::ConsentRequired
    );

    let pause_id = Uuid::new_v4();
    mgr.pause(pause_id, sid).unwrap();
    assert_eq!(
        mgr.pause(pause_id, Uuid::new_v4()).unwrap_err().code,
        ErrorCode::InvalidInput
    );

    let resume_id = Uuid::new_v4();
    mgr.resume(resume_id, sid).unwrap();
    assert_eq!(
        mgr.resume(resume_id, Uuid::new_v4()).unwrap_err().code,
        ErrorCode::InvalidInput
    );

    // Após stop: confirm e resume não devolvem snapshot ativo do cache.
    let stop_id = Uuid::new_v4();
    mgr.stop(stop_id, sid, StopReason::UserStopped).unwrap();
    assert_eq!(
        mgr.stop(stop_id, sid, StopReason::Expired)
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );
    assert_eq!(
        mgr.confirm(confirm_id, p.preview_id).unwrap_err().code,
        ErrorCode::ConsentRequired
    );
    assert_eq!(
        mgr.resume(resume_id, sid).unwrap_err().code,
        ErrorCode::ConsentRequired
    );

    // Após lock.
    let lock_mgr = ConsentManager::new(FakeClock::new(0), default_policy());
    let lp = lock_mgr
        .request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec!["editor".into()],
            AllowedDurationMinutes::M15,
        )
        .unwrap();
    let lc_id = Uuid::new_v4();
    let ls = lock_mgr.confirm(lc_id, lp.preview_id).unwrap();
    let _ = lock_mgr.handle_os_event(OsLifecycleEvent::SessionLock);
    assert_eq!(
        lock_mgr.confirm(lc_id, lp.preview_id).unwrap_err().code,
        ErrorCode::Locked
    );
    let _ = ls;

    // Após suspend.
    let sus_mgr = ConsentManager::new(FakeClock::new(0), default_policy());
    let sr_id = Uuid::new_v4();
    let _ = sus_mgr
        .request_session(
            sr_id,
            ConsentMode::Metadata,
            vec!["editor".into()],
            AllowedDurationMinutes::M15,
        )
        .unwrap();
    let _ = sus_mgr.handle_os_event(OsLifecycleEvent::SystemSuspend);
    assert_eq!(
        sus_mgr
            .request_session(
                sr_id,
                ConsentMode::Metadata,
                vec!["editor".into()],
                AllowedDurationMinutes::M15,
            )
            .unwrap_err()
            .code,
        ErrorCode::Locked
    );

    // Após indicator failure.
    let ind_mgr = ConsentManager::new(FakeClock::new(0), default_policy());
    let ip = ind_mgr
        .request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec!["editor".into()],
            AllowedDurationMinutes::M15,
        )
        .unwrap();
    let ic_id = Uuid::new_v4();
    ind_mgr.confirm(ic_id, ip.preview_id).unwrap();
    let _ = ind_mgr.handle_os_event(OsLifecycleEvent::IndicatorFailed);
    assert_eq!(
        ind_mgr.confirm(ic_id, ip.preview_id).unwrap_err().code,
        ErrorCode::PolicyUnavailable
    );

    // Após expiração.
    let exp_clock = Arc::new(FakeClock::new(0));
    let exp_mgr = ConsentManager::new(SharedFakeClock(Arc::clone(&exp_clock)), default_policy());
    let er_id = Uuid::new_v4();
    let ep = exp_mgr
        .request_session(
            er_id,
            ConsentMode::Metadata,
            vec!["editor".into()],
            AllowedDurationMinutes::M15,
        )
        .unwrap();
    exp_clock.advance_ms(DEFAULT_PREVIEW_TTL_MS);
    assert_eq!(
        exp_mgr
            .request_session(
                er_id,
                ConsentMode::Metadata,
                vec!["editor".into()],
                AllowedDurationMinutes::M15,
            )
            .unwrap_err()
            .code,
        ErrorCode::SessionExpired
    );
    let _ = ep;

    // Poda FIFO acima de MAX_IDEMPOTENCY_ENTRIES (64).
    let fifo_mgr = ConsentManager::new(FakeClock::new(0), default_policy());
    let first_id = Uuid::new_v4();
    fifo_mgr
        .request_session(
            first_id,
            ConsentMode::Metadata,
            vec!["editor".into()],
            AllowedDurationMinutes::M15,
        )
        .unwrap();
    for _ in 0..MAX_IDEMPOTENCY_ENTRIES {
        fifo_mgr
            .request_session(
                Uuid::new_v4(),
                ConsentMode::Metadata,
                vec!["editor".into()],
                AllowedDurationMinutes::M15,
            )
            .unwrap();
    }
    // `first_id` foi removido pela poda FIFO; reutilizá-lo com outros parâmetros NÃO
    // gera mais colisão de cache.
    let new_preview = fifo_mgr
        .request_session(
            first_id,
            ConsentMode::Metadata,
            vec!["explorer".into()],
            AllowedDurationMinutes::M30,
        )
        .expect("first_id já deve ter sido podado pelo FIFO");
    assert_eq!(new_preview.duration, AllowedDurationMinutes::M30);
}

#[test]
fn b4_session_reconnect_clears_only_disconnected_without_auto_resume() {
    // SessionDisconnect -> SessionReconnect permite reset + novo request.
    let mgr = ConsentManager::new(FakeClock::new(0), default_policy());
    let _ = start_active_session(&mgr, vec!["editor"], AllowedDurationMinutes::M30);
    let s1 = mgr.handle_os_event(OsLifecycleEvent::SessionDisconnect);
    assert_eq!(s1.state, SessionState::SafeOff);
    assert!(s1.os_flags.disconnected);

    let s2 = mgr.handle_os_event(OsLifecycleEvent::SessionReconnect);
    assert_eq!(s2.state, SessionState::SafeOff);
    assert!(!s2.os_flags.disconnected);
    assert_eq!(mgr.effective_os_state(), OsState::Active);
    assert_eq!(
        mgr.reset_safe_off_to_off().unwrap().state,
        SessionState::Off
    );
    let p = mgr
        .request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec!["editor".into()],
            AllowedDurationMinutes::M15,
        )
        .unwrap();
    assert_eq!(mgr.snapshot().state, SessionState::ConsentPending);
    let _ = p;

    // SessionLock + SessionDisconnect -> SessionReconnect mantém locked = true.
    let mgr2 = ConsentManager::new(FakeClock::new(0), default_policy());
    let _ = start_active_session(&mgr2, vec!["editor"], AllowedDurationMinutes::M30);
    let _ = mgr2.handle_os_event(OsLifecycleEvent::SessionLock);
    let _ = mgr2.handle_os_event(OsLifecycleEvent::SessionDisconnect);
    let after_reconnect = mgr2.handle_os_event(OsLifecycleEvent::SessionReconnect);
    assert!(!after_reconnect.os_flags.disconnected);
    assert!(after_reconnect.os_flags.locked);
    assert_eq!(after_reconnect.state, SessionState::SafeOff);
    assert_eq!(mgr2.effective_os_state(), OsState::Locked);
}

#[test]
fn obs1_poisoned_mutex_fails_closed() {
    struct PanickingClock(bool);
    impl MonotonicClock for PanickingClock {
        fn now_ms(&self) -> u64 {
            if self.0 {
                panic!("falha simulada para envenenar mutex");
            }
            0
        }
    }

    let mgr = ConsentManager::new(PanickingClock(true), default_policy());
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = mgr.request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec!["editor".into()],
            AllowedDurationMinutes::M15,
        );
    }));
    assert!(result.is_err(), "esperava panic controlado");

    let snap = mgr.snapshot();
    assert_eq!(snap.state, SessionState::SafeOff);
    assert!(!snap.os_flags.indicator_healthy);
    assert_eq!(snap.stop_reason, Some(StopReason::PolicyFailure));
    assert!(!mgr.is_policy_healthy());
    assert!(mgr.tick_expiration().is_none());
    assert_eq!(
        mgr.can_observe(&snap, "editor", ConsentMode::Metadata, OsState::Active, 10),
        PolicyDecision::Deny {
            reason: ErrorCode::PolicyUnavailable
        }
    );
}

#[test]
fn obs2_and_obs3_policy_checksum_collision_free_and_version_check() {
    let set_a: BTreeSet<String> = ["a,b"].into_iter().map(str::to_owned).collect();
    let set_b: BTreeSet<String> = ["a", "b"].into_iter().map(str::to_owned).collect();
    let cfg_a = PolicyConfig::new(set_a);
    let cfg_b = PolicyConfig::new(set_b);
    assert_ne!(cfg_a.scope_hash(), cfg_b.scope_hash());
    assert_ne!(cfg_a.integrity_sha256, cfg_b.integrity_sha256);

    let bad_schema = PolicyConfig::new_versioned(POLICY_VERSION, 999, default_allowed_keys());
    assert_eq!(
        bad_schema.verify_integrity().unwrap_err().code,
        ErrorCode::PolicyUnavailable
    );

    let bad_policy = PolicyConfig::new_versioned("0.0.1", SCHEMA_VERSION, default_allowed_keys());
    assert_eq!(
        bad_policy.verify_integrity().unwrap_err().code,
        ErrorCode::PolicyUnavailable
    );
}

#[test]
fn obs4_request_session_rejects_benign_app_outside_policy() {
    let mgr = ConsentManager::new(FakeClock::new(0), default_policy());
    let err = mgr
        .request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec!["notepad".into()],
            AllowedDurationMinutes::M15,
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::DeniedScope);
}

#[test]
fn obs6_and_obs7_preserve_end_metadata_clear_pending_and_expire_pending() {
    let clock = Arc::new(FakeClock::new(500));
    let mgr = ConsentManager::new(SharedFakeClock(Arc::clone(&clock)), default_policy());
    let active = start_active_session(&mgr, vec!["editor"], AllowedDurationMinutes::M30);
    let sid = active.session_id.unwrap();

    clock.advance_ms(200);
    let stopped = mgr
        .stop(Uuid::new_v4(), sid, StopReason::UserStopped)
        .unwrap();
    assert_eq!(stopped.ended_at_ms, Some(700));
    assert_eq!(stopped.stop_reason, Some(StopReason::UserStopped));

    // `ended_at_ms` da sessão encerrada é preservado; transição Off -> SafeOff registra o motivo real de SAFE_OFF (Obs 5).
    clock.advance_ms(300);
    let after_ind = mgr.handle_os_event(OsLifecycleEvent::IndicatorFailed);
    assert_eq!(after_ind.state, SessionState::SafeOff);
    assert_eq!(after_ind.ended_at_ms, Some(700));
    assert_eq!(after_ind.stop_reason, Some(StopReason::IndicatorFailure));

    let _ = mgr.handle_os_event(OsLifecycleEvent::IndicatorRecovered);
    mgr.reset_safe_off_to_off().unwrap();

    // Ao entrar em ConsentPending, limpa campos da sessão anterior.
    let _preview = mgr
        .request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec!["editor".into()],
            AllowedDurationMinutes::M15,
        )
        .unwrap();
    let pending = mgr.snapshot();
    assert_eq!(pending.state, SessionState::ConsentPending);
    assert!(pending.session_id.is_none());
    assert!(pending.consent_id.is_none());
    assert!(pending.started_at_ms.is_none());
    assert_eq!(pending.expires_at_ms, 0);
    assert!(pending.ended_at_ms.is_none());
    assert!(pending.stop_reason.is_none());

    // tick_expiration() expira ConsentPending vencido para Off(Expired).
    assert!(mgr.tick_expiration().is_none());
    clock.advance_ms(DEFAULT_PREVIEW_TTL_MS);
    let expired = mgr
        .tick_expiration()
        .expect("preview vencido deve expirar em tick_expiration");
    assert_eq!(expired.state, SessionState::Off);
    assert_eq!(expired.stop_reason, Some(StopReason::Expired));
}

#[test]
fn obs8_export_selection_and_s06_trait_signatures() {
    let sel_sessions = ExportSelection::Sessions(vec![Uuid::new_v4()]);
    let sel_plans = ExportSelection::Plans(vec![Uuid::new_v4()]);
    let sel_range = ExportSelection::ReportRange {
        from_utc: "2026-12-01T00:00:00Z".to_owned(),
        to_utc: "2026-12-25T00:00:00Z".to_owned(),
    };
    for sel in [sel_sessions, sel_plans, sel_range] {
        let json = serde_json::to_string(&sel).unwrap();
        let decoded: ExportSelection = serde_json::from_str(&json).unwrap();
        assert_eq!(sel, decoded);
    }

    struct DummyExport;
    impl ExportService for DummyExport {
        fn preview(
            &self,
            _selection: ExportSelection,
            format: ExportFormat,
            _destination: &str,
        ) -> Result<ExportPreview, DomainError> {
            Ok(ExportPreview {
                preview_id: Uuid::new_v4(),
                format,
                payload_minimal: String::new(),
                payload_hash_sha256: sha256_hex(b""),
                record_count: 0,
            })
        }
        fn confirm(
            &self,
            _preview_id: Uuid,
            _request_id: Uuid,
        ) -> Result<ExportReceipt, DomainError> {
            Err(DomainError::unsupported("dummy"))
        }
    }

    struct DummyTrial;
    impl TrialService for DummyTrial {
        fn record(
            &self,
            task_id: Uuid,
            opportunity_id: Option<Uuid>,
            baseline_ms: u64,
            alternative_ms: u64,
            comparable: bool,
            _declared_weekly_frequency: Option<u32>,
        ) -> Result<(TrialRecord, TrialSummary), DomainError> {
            Ok((
                TrialRecord {
                    id: Uuid::new_v4(),
                    task_id,
                    opportunity_id,
                    baseline_ms,
                    alternative_ms,
                    comparable,
                    result: "ok".to_owned(),
                    created_at: "2026-12-25T00:00:00Z".to_owned(),
                },
                TrialSummary {
                    task_id,
                    sample_count: 1,
                    median_diff_ms: Some(0),
                    total_measured_gain_ms: 0,
                    potential_gain_ms: None,
                    comparable_only: comparable,
                },
            ))
        }
    }

    let _exp: &dyn ExportService = &DummyExport;
    let _tri: &dyn TrialService = &DummyTrial;
}

const FORBIDDEN_CORE_TOKENS: &[&str] = &[
    "std::net",
    "std::fs",
    "std::process",
    "std::{",
    "::net::",
    "::fs::",
    "::process::",
    "Command::",
    "windows::",
    "reqwest",
    "tokio::net",
];

fn extract_non_test_code(content: &str) -> String {
    let normalized = content.replace("\r\n", "\n");
    let Some(start) = normalized.find("#[cfg(test)]") else {
        return normalized;
    };
    let rest = &normalized[start..];
    let Some(mod_pos) = rest.find("mod tests") else {
        return normalized;
    };
    let Some(open_rel) = rest[mod_pos..].find('{') else {
        return normalized;
    };
    let body_start = start + mod_pos + open_rel;
    let bytes = normalized.as_bytes();
    let mut depth = 0usize;
    let mut i = body_start;
    let mut in_string = false;
    let mut in_line_comment = false;
    let mut in_block_comment = false;
    while i < bytes.len() {
        let b = bytes[i];
        let next = bytes.get(i + 1).copied();
        if in_line_comment {
            if b == b'\n' {
                in_line_comment = false;
            }
            i += 1;
            continue;
        }
        if in_block_comment {
            if b == b'*' && next == Some(b'/') {
                in_block_comment = false;
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        if in_string {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'/' && next == Some(b'/') {
            in_line_comment = true;
            i += 2;
            continue;
        }
        if b == b'/' && next == Some(b'*') {
            in_block_comment = true;
            i += 2;
            continue;
        }
        if b == b'"' {
            in_string = true;
            i += 1;
            continue;
        }
        if b == b'{' {
            depth += 1;
        } else if b == b'}' {
            depth -= 1;
            if depth == 0 {
                let mut out = String::with_capacity(start + normalized.len() - (i + 1));
                out.push_str(&normalized[..start]);
                out.push_str(&normalized[i + 1..]);
                return out;
            }
        }
        i += 1;
    }
    normalized
}

fn find_forbidden_tokens(source: &str) -> Vec<&'static str> {
    FORBIDDEN_CORE_TOKENS
        .iter()
        .copied()
        .filter(|token| source.contains(token))
        .collect()
}

fn scan_core_src_recursive(dir: &Path, scanned: &mut usize) {
    for entry in fs::read_dir(dir).expect("ler diretório src/") {
        let entry = entry.expect("entrada válida");
        let path = entry.path();
        if path.is_dir() {
            scan_core_src_recursive(&path, scanned);
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        *scanned += 1;
        let content = fs::read_to_string(&path).expect("ler arquivo .rs");
        let normalized = content.replace("\r\n", "\n");
        if let Some(pos) = normalized.find("#[cfg(test)]") {
            let after = extract_non_test_code(&normalized[pos..]);
            assert!(
                after.trim().is_empty(),
                "código inesperado após bloco `mod tests` em {}",
                path.display()
            );
        }
        let prod_code = extract_non_test_code(&normalized);
        let hits = find_forbidden_tokens(&prod_code);
        assert!(
            hits.is_empty(),
            "tokens proibidos {hits:?} encontrados em {}",
            path.display()
        );
    }
}

#[test]
fn static_scan_core_src_has_no_forbidden_apis() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut scanned = 0usize;
    scan_core_src_recursive(&src_dir, &mut scanned);
    assert!(scanned >= 7, "esperava ao menos 7 arquivos .rs em src/");
}

#[test]
fn obs5_static_scanner_mutation_detects_grouped_std_imports() {
    let mutated = "pub fn x() {}\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn ok() {}\n}\nuse std::{net::TcpStream, fs, process};\n";
    let outside = extract_non_test_code(mutated);
    let hits = find_forbidden_tokens(&outside);
    assert!(
        hits.contains(&"std::{"),
        "scanner deve detectar `use std::{{net::TcpStream, fs, process}};`, obteve {hits:?}"
    );
    let mutated_top = "use std::{net::TcpStream, fs, process};\npub fn x() {}\n";
    let hits_top = find_forbidden_tokens(&extract_non_test_code(mutated_top));
    assert!(hits_top.contains(&"std::{"));
}

#[test]
fn b2r_pause_and_stop_replay_check_live_state_and_pending_preview() {
    let clock = Arc::new(FakeClock::new(1_000));
    let mgr = ConsentManager::new(SharedFakeClock(Arc::clone(&clock)), default_policy());

    // 1. pause(r1) -> resume(r2) -> pause(r1) deve falhar (nao devolver Ok(Paused) com coleta ativa)
    let p1 = mgr
        .request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec!["editor".to_owned()],
            AllowedDurationMinutes::M30,
        )
        .unwrap();
    let s1 = mgr.confirm(Uuid::new_v4(), p1.preview_id).unwrap();
    let sid1 = s1.session_id.unwrap();
    let r_pause = Uuid::new_v4();
    assert_eq!(
        mgr.pause(r_pause, sid1).unwrap().state,
        SessionState::Paused
    );
    assert_eq!(
        mgr.resume(Uuid::new_v4(), sid1).unwrap().state,
        SessionState::ActiveMetadata
    );
    assert_eq!(
        mgr.pause(r_pause, sid1).unwrap_err().code,
        ErrorCode::InvalidInput
    );
    assert_eq!(mgr.snapshot().state, SessionState::ActiveMetadata);

    // 2. pause(r2) -> SessionLock -> pause(r2) deve falhar com Locked (nao devolver Ok(Paused) em SafeOff)
    let r_pause2 = Uuid::new_v4();
    assert_eq!(
        mgr.pause(r_pause2, sid1).unwrap().state,
        SessionState::Paused
    );
    let _ = mgr.handle_os_event(OsLifecycleEvent::SessionLock);
    assert_eq!(mgr.snapshot().state, SessionState::SafeOff);
    assert_eq!(
        mgr.pause(r_pause2, sid1).unwrap_err().code,
        ErrorCode::Locked
    );
    let _ = mgr.handle_os_event(OsLifecycleEvent::SessionUnlock);
    let _ = mgr.reset_safe_off_to_off().unwrap();

    // 3. preview -> stop(r, nil) -> novo preview -> stop(r, nil) -> confirm -> stop(r, nil)
    let _p2 = mgr
        .request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec!["editor".to_owned()],
            AllowedDurationMinutes::M30,
        )
        .unwrap();
    let r_stop = Uuid::new_v4();
    // UUID arbitrario divergente em ConsentPending deve ser rejeitado
    assert_eq!(
        mgr.stop(r_stop, Uuid::new_v4(), StopReason::UserStopped)
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );
    assert_eq!(
        mgr.stop(r_stop, Uuid::nil(), StopReason::UserStopped)
            .unwrap()
            .state,
        SessionState::Off
    );

    let p3 = mgr
        .request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec!["editor".to_owned()],
            AllowedDurationMinutes::M30,
        )
        .unwrap();
    assert_eq!(
        mgr.stop(r_stop, Uuid::nil(), StopReason::UserStopped)
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );
    assert_eq!(mgr.snapshot().state, SessionState::ConsentPending);

    let s3 = mgr.confirm(Uuid::new_v4(), p3.preview_id).unwrap();
    assert_eq!(
        mgr.stop(r_stop, Uuid::nil(), StopReason::UserStopped)
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );
    assert_eq!(mgr.snapshot().state, SessionState::ActiveMetadata);

    // stop em preview pendente aceita preview_id explicito
    let _ = mgr
        .stop(
            Uuid::new_v4(),
            s3.session_id.unwrap(),
            StopReason::UserStopped,
        )
        .unwrap();
    let p4 = mgr
        .request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec!["editor".to_owned()],
            AllowedDurationMinutes::M15,
        )
        .unwrap();
    assert_eq!(
        mgr.stop(Uuid::new_v4(), p4.preview_id, StopReason::UserStopped)
            .unwrap()
            .state,
        SessionState::Off
    );
}

#[test]
fn b3r_known_safe_catalog_and_all_residual_executables_denied_even_when_allowlisted() {
    use second_sight_core::{classify_app, AppClassification};

    let blocked_or_uncertain = [
        // Terminal / shells
        "mintty",
        "OpenConsole",
        "alacritty",
        "wezterm-gui",
        "ConEmu64",
        "Hyper",
        "Tabby",
        "ubuntu",
        "wslhost",
        "sh",
        "zsh",
        "nu",
        "SecureCRT",
        // RDP
        "msrdcw",
        "quickassist",
        "mRemoteNG",
        "RDCMan",
        "tvnviewer",
        "strwinclt",
        // VPN / corporativo
        "csc_ui",
        "vpnagent",
        "PanGPS",
        "ZSATray",
        "CDViewer",
        "SelfService",
        // Mensageria
        "CiscoCollabHost",
        "DiscordPTB",
        "DiscordCanary",
        "lync",
        "WeChat",
        "Viber",
        "Messenger",
        // Senhas / e-mail
        "Proton Pass",
        "KeeperPasswordManager",
        "Proton Mail",
        // Financas
        "itauaplicativo",
        "BancodoBrasil",
        "terminal64",
        "profitchart",
        "qw",
        // Navegador
        "browser",
        "palemoon",
        "seamonkey",
        "msedgewebview2",
        "chrome64",
        "firefoxportable",
        "chrome~1",
        "chrome(1)",
        // Admin
        "procexp64a",
        "Procmon64a",
        "SystemInformer",
        "ProcessHacker",
        "autoruns64",
        "psexec",
        "msconfig",
        "resmon",
        // Apps desconhecidos (ADR-003 item 4: classificacao incerta = bloqueado)
        "unknown_custom_app",
        "new_bank_2027",
    ];

    // Coloca TODAS as chaves proibidas/incertas na propria allowlist (Obs 7)
    let mut keys: BTreeSet<String> = blocked_or_uncertain
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    for safe in ["editor", "explorer", "terminal_fixture", "code", "notepad"] {
        keys.insert(safe.to_owned());
    }
    let policy = PolicyConfig::new(keys);
    let clock = Arc::new(FakeClock::new(1_000));
    let mgr = ConsentManager::new(SharedFakeClock(Arc::clone(&clock)), policy);

    let preview = mgr
        .request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec![
                "editor".to_owned(),
                "explorer".to_owned(),
                "terminal_fixture".to_owned(),
                "code".to_owned(),
                "notepad".to_owned(),
            ],
            AllowedDurationMinutes::M30,
        )
        .unwrap();
    let active = mgr.confirm(Uuid::new_v4(), preview.preview_id).unwrap();

    for safe in ["editor", "explorer", "terminal_fixture", "code", "notepad"] {
        assert_eq!(classify_app(safe), AppClassification::KnownSafe);
        assert!(matches!(
            mgr.can_observe(&active, safe, ConsentMode::Metadata, OsState::Active, 1_000),
            PolicyDecision::Allow { .. }
        ));
    }

    for candidate in blocked_or_uncertain {
        assert_ne!(
            classify_app(candidate),
            AppClassification::KnownSafe,
            "candidato {candidate} nunca deve ser KnownSafe"
        );
        assert_eq!(
            mgr.can_observe(
                &active,
                candidate,
                ConsentMode::Metadata,
                OsState::Active,
                1_000
            ),
            PolicyDecision::Deny {
                reason: ErrorCode::DeniedScope
            },
            "candidato {candidate} deveria ser negado em can_observe"
        );
    }

    // Encerra a sessão ativa para testar a rejeição imediata em `request_session`.
    let _ = mgr
        .stop(
            Uuid::new_v4(),
            active.session_id.unwrap(),
            StopReason::UserStopped,
        )
        .unwrap();

    for candidate in blocked_or_uncertain {
        let err = mgr
            .request_session(
                Uuid::new_v4(),
                ConsentMode::Metadata,
                vec![candidate.to_owned()],
                AllowedDurationMinutes::M15,
            )
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::DeniedScope, "candidato {candidate}");
    }
}

#[test]
fn obs5_indicator_failure_after_stop_records_safe_off_reason() {
    let clock = Arc::new(FakeClock::new(1_000));
    let mgr = ConsentManager::new(SharedFakeClock(Arc::clone(&clock)), default_policy());
    let p = mgr
        .request_session(
            Uuid::new_v4(),
            ConsentMode::Metadata,
            vec!["editor".to_owned()],
            AllowedDurationMinutes::M30,
        )
        .unwrap();
    let s = mgr.confirm(Uuid::new_v4(), p.preview_id).unwrap();
    let _ = mgr
        .stop(
            Uuid::new_v4(),
            s.session_id.unwrap(),
            StopReason::UserStopped,
        )
        .unwrap();
    let after = mgr.handle_os_event(OsLifecycleEvent::IndicatorFailed);
    assert_eq!(after.state, SessionState::SafeOff);
    assert_eq!(after.stop_reason, Some(StopReason::IndicatorFailure));
    assert!(!after.os_flags.indicator_healthy);
}

/// Helper para compartilhar `FakeClock` entre o teste e o `ConsentManager`.
struct SharedFakeClock(Arc<FakeClock>);

impl second_sight_core::MonotonicClock for SharedFakeClock {
    fn now_ms(&self) -> u64 {
        self.0.now_ms()
    }
}
