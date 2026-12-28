//! Suíte de integração S04 (`PR-03` / `CP4`):
//! - Migrações idempotentes e contagem exata das 18 tabelas normativas (`SPEC.md` §9)
//! - Ausência de tabelas/colunas proibidas via `PRAGMA table_info(...)`
//! - ACL real em diretório temporário Windows sem admin
//! - `Intervalizer` (debounce, merge, lacunas `unobserved`, não sobreposição e crash recovery — `AC09`)
//! - Agregados e `transition_pairs` estritamente adjacentes (`AC10`)
//! - Retenção e exclusão transacional em cascata (`AC17`)
//! - Backup/restore verificado e rejeição de arquivo corrompido (`AC18`)
//! - Varredura binária de canários e apps bloqueados em `.db`, `-wal` e `-shm` (`AC07`, `AC08`)
//! - Erro read-only mapeado para `ErrorCode::StorageFull` redigido
//! - Scanner estático recursivo em `src/` proibindo `Command::new`, `std::process`, `std::net`, `reqwest`, `SendInput`

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use second_sight_core::{
    ActivityInterval, ActivityState, AppProfile, ConsentMode, ConsentRecord, DeleteScope,
    ErrorCode, Intervalizer, MinimumActivityEvent, ObservationQuality, OpaqueAppId, PrivacyService,
    ReportService, RetentionPolicy, SessionState, StopReason, POLICY_VERSION, SCHEMA_VERSION,
};
use second_sight_storage::{
    apply_user_only_acl, current_utc_iso, epoch_secs_to_utc_iso, parse_utc_iso_to_epoch_secs,
    SessionIntervalizer, Storage, StoredSession, CURRENT_SCHEMA_VERSION,
    DELETION_LIMITATIONS_NOTICE, DOMAIN_TABLES, INITIAL_SCHEMA_SQL,
};
use synthetic_fixture::apps::blocked_apps;
use synthetic_fixture::canaries::ALL_CANARIES;
use synthetic_fixture::dataset::{generate, Activity, DatasetConfig};
use uuid::Uuid;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("second-sight-s04-{label}-{}", Uuid::new_v4()));
    fs::create_dir_all(&dir).expect("criar diretório temporário");
    dir
}

struct TempDirGuard(PathBuf);
impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn make_profile(app_key: &str, label: &str) -> AppProfile {
    AppProfile {
        id: OpaqueAppId::from_normalized_key(app_key),
        app_key: app_key.to_owned(),
        label: label.to_owned(),
        consent_scope: ConsentMode::Metadata,
        enabled: true,
        created_at: current_utc_iso(),
    }
}

fn make_consent(allowed: &[OpaqueAppId]) -> ConsentRecord {
    let now = current_utc_iso();
    let mut set = BTreeSet::new();
    for id in allowed {
        set.insert(*id);
    }
    ConsentRecord {
        id: Uuid::new_v4(),
        scope_version: SCHEMA_VERSION,
        mode: ConsentMode::Metadata,
        approved_at: now.clone(),
        expires_at: now,
        revoked_at: None,
        policy_version: POLICY_VERSION.to_owned(),
        allowed_app_ids: set,
    }
}

fn make_session(consent_id: Uuid, started_at: String) -> StoredSession {
    StoredSession {
        id: Uuid::new_v4(),
        consent_id,
        state: SessionState::ActiveMetadata,
        started_at,
        ended_at: None,
        planned_ms: 1_800_000,
        last_heartbeat_ms: 0,
        stop_reason: None,
    }
}

fn make_event(
    session_id: Uuid,
    consent_id: Uuid,
    app_id: Option<OpaqueAppId>,
    state: ActivityState,
    start_ms: u64,
    end_ms: u64,
    quality: ObservationQuality,
) -> MinimumActivityEvent {
    MinimumActivityEvent {
        schema_version: SCHEMA_VERSION,
        session_id,
        consent_id,
        app_id,
        state,
        start_ms,
        end_ms,
        quality,
    }
}

// -----------------------------------------------------------------------------
// 1. Schema, migrações idempotentes e ausência de colunas proibidas
// -----------------------------------------------------------------------------

#[test]
fn migrations_create_exact_18_domain_tables_and_reopen_idempotently() {
    let guard = TempDirGuard(temp_dir("migrations"));
    let db_path = guard.0.join("second_sight.db");

    {
        let storage = Storage::open(&db_path).expect("abrir banco");
        assert!(storage.integrity_check().expect("integrity check"));
    }

    // Reabertura idempotente.
    {
        let _storage = Storage::open(&db_path).expect("reabrir banco");
    }

    let conn = Connection::open(&db_path).expect("abrir conexão crua");
    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
        .expect("prepare");
    let tables: BTreeSet<String> = stmt
        .query_map([], |r| r.get(0))
        .expect("query")
        .map(|r| r.expect("row"))
        .collect();

    assert!(tables.contains("schema_migrations"));
    let expected: BTreeSet<String> = DOMAIN_TABLES.iter().map(|s| (*s).to_owned()).collect();
    let domain_only: BTreeSet<String> = tables
        .into_iter()
        .filter(|t| t != "schema_migrations")
        .collect();
    assert_eq!(
        domain_only, expected,
        "o banco deve conter exatamente as 18 tabelas normativas da §9"
    );

    // Verifica que todas as migrações até a versão atual estão aplicadas (sem duplicar na reabertura).
    let mig_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM schema_migrations", [], |r| r.get(0))
        .expect("contar migrações");
    assert_eq!(mig_count, CURRENT_SCHEMA_VERSION);

    // Verifica ausência de nomes proibidos em tabelas e colunas (exceto docs_url curado em shortcuts).
    let forbidden = [
        "screenshot",
        "frame",
        "image",
        "window_title",
        "title_bar",
        "url",
        "clipboard",
        "keystroke",
        "keylog",
        "file_path",
        "command_line",
        "screen_text",
    ];
    for table in &domain_only {
        for pat in forbidden {
            assert!(
                !table.to_ascii_lowercase().contains(pat),
                "tabela proibida detectada: {table}"
            );
        }
        let mut col_stmt = conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .expect("table_info");
        let cols: Vec<String> = col_stmt
            .query_map([], |r| r.get(1))
            .expect("query cols")
            .map(|r| r.expect("col"))
            .collect();
        for col in cols {
            let lower = col.to_ascii_lowercase();
            // docs_url em shortcuts é campo normativo explícito da SPEC.md §9.
            if table == "shortcuts" && lower == "docs_url" {
                continue;
            }
            for pat in forbidden {
                assert!(
                    !lower.contains(pat),
                    "coluna proibida detectada em {table}.{col}"
                );
            }
        }
    }
}

// -----------------------------------------------------------------------------
// 2. ACL Win32 sem admin
// -----------------------------------------------------------------------------

#[test]
fn apply_user_only_acl_succeeds_without_admin() {
    let guard = TempDirGuard(temp_dir("acl"));
    apply_user_only_acl(&guard.0).expect("aplicar ACL restrita ao usuário corrente");
}

// -----------------------------------------------------------------------------
// 3. Intervalizer + constraints SQLite + crash recovery (AC09)
// -----------------------------------------------------------------------------

#[test]
fn intervalizer_handles_merge_debounce_gaps_overlap_and_validation() {
    let session_id = Uuid::new_v4();
    let consent_id = Uuid::new_v4();
    let app_a = OpaqueAppId::from_normalized_key("editor.exe");
    let app_b = OpaqueAppId::from_normalized_key("explorer.exe");

    let mut iv = SessionIntervalizer::new(1_000);

    // Rejeita end_ms <= start_ms.
    assert!(iv
        .accept(make_event(
            session_id,
            consent_id,
            Some(app_a),
            ActivityState::Active,
            1_000,
            1_000,
            ObservationQuality::Observed
        ))
        .is_err());

    // Rejeita unobserved com app_id.
    assert!(iv
        .accept(make_event(
            session_id,
            consent_id,
            Some(app_a),
            ActivityState::Unobserved,
            0,
            1_000,
            ObservationQuality::Gap
        ))
        .is_err());

    // Dois eventos contíguos do mesmo app devem ser fundidos.
    assert!(iv
        .accept(make_event(
            session_id,
            consent_id,
            Some(app_a),
            ActivityState::Active,
            0,
            5_000,
            ObservationQuality::Observed
        ))
        .expect("ev1")
        .is_empty());
    assert!(iv
        .accept(make_event(
            session_id,
            consent_id,
            Some(app_a),
            ActivityState::Active,
            5_000,
            10_000,
            ObservationQuality::Observed
        ))
        .expect("ev2")
        .is_empty());

    // Oscilação curta (< 1_000 ms) para app_b e volta para app_a -> descartada como lacuna, sem transição falsa.
    assert!(iv
        .accept(make_event(
            session_id,
            consent_id,
            Some(app_b),
            ActivityState::Active,
            10_000,
            10_500,
            ObservationQuality::Observed
        ))
        .expect("oscilação")
        .is_empty());

    let emitted = iv
        .accept(make_event(
            session_id,
            consent_id,
            Some(app_a),
            ActivityState::Active,
            10_500,
            15_000,
            ObservationQuality::Observed,
        ))
        .expect("retorno");
    assert_eq!(emitted.len(), 2);
    assert_eq!(emitted[0].app_id, Some(app_a));
    assert_eq!((emitted[0].start_ms, emitted[0].end_ms), (0, 10_000));
    assert_eq!(emitted[1].state, ActivityState::Unobserved);
    assert_eq!(emitted[1].app_id, None);
    assert_eq!((emitted[1].start_ms, emitted[1].end_ms), (10_000, 10_500));

    // Evento totalmente retroativo deve ser rejeitado.
    assert!(iv
        .accept(make_event(
            session_id,
            consent_id,
            Some(app_b),
            ActivityState::Active,
            11_000,
            12_000,
            ObservationQuality::Observed
        ))
        .is_err());

    // Evento com lacuna explícita -> emite unobserved gap sem estender app_a.
    let after_gap = iv
        .accept(make_event(
            session_id,
            consent_id,
            Some(app_b),
            ActivityState::Active,
            20_000,
            25_000,
            ObservationQuality::Observed,
        ))
        .expect("após lacuna");
    assert_eq!(after_gap.len(), 2);
    assert_eq!(after_gap[0].app_id, Some(app_a));
    assert_eq!(
        (after_gap[0].start_ms, after_gap[0].end_ms),
        (10_500, 15_000)
    );
    assert_eq!(after_gap[1].state, ActivityState::Unobserved);
    assert_eq!(after_gap[1].app_id, None);
    assert_eq!(after_gap[1].quality, ObservationQuality::Gap);
    assert_eq!(
        (after_gap[1].start_ms, after_gap[1].end_ms),
        (15_000, 20_000)
    );

    let flushed = iv.flush(session_id, 25_000);
    assert_eq!(flushed.len(), 1);
    assert_eq!(flushed[0].app_id, Some(app_b));
    assert_eq!((flushed[0].start_ms, flushed[0].end_ms), (20_000, 25_000));
}

#[test]
fn sqlite_enforces_non_overlap_and_crash_recovery() {
    let storage = Storage::open_in_memory().expect("mem db");
    let p_a = make_profile("editor.exe", "Editor");
    storage.upsert_app_profile(&p_a).expect("profile");
    let consent = make_consent(&[p_a.id]);
    storage.insert_consent_record(&consent).expect("consent");
    let session = make_session(consent.id, current_utc_iso());
    storage.create_session(&session).expect("session");

    storage
        .insert_intervals(&[ActivityInterval {
            id: Uuid::new_v4(),
            session_id: session.id,
            app_id: Some(p_a.id),
            start_ms: 0,
            end_ms: 10_000,
            state: ActivityState::Active,
            quality: ObservationQuality::Observed,
        }])
        .expect("insert valid");

    // Sobreposição direta no SQLite deve falhar via trigger.
    let overlap = storage.insert_intervals(&[ActivityInterval {
        id: Uuid::new_v4(),
        session_id: session.id,
        app_id: Some(p_a.id),
        start_ms: 9_000,
        end_ms: 15_000,
        state: ActivityState::Active,
        quality: ObservationQuality::Observed,
    }]);
    assert!(overlap.is_err(), "trigger deve impedir sobreposição");

    // Intervalo além do heartbeat é truncado na recuperação de crash.
    let started_secs = parse_utc_iso_to_epoch_secs(&session.started_at).expect("parse started_at");
    let recovered = storage
        .recover_open_session(session.id, 7_000)
        .expect("recover");
    assert_eq!(recovered.state, SessionState::Off);
    assert_eq!(recovered.stop_reason, Some(StopReason::CrashRecovered));
    assert_eq!(recovered.last_heartbeat_ms, 7_000);
    assert_eq!(
        recovered.ended_at.as_deref(),
        Some(epoch_secs_to_utc_iso(started_secs + 7).as_str())
    );

    let intervals = storage.list_intervals(session.id).expect("list");
    assert_eq!(intervals.len(), 1);
    assert_eq!(intervals[0].end_ms, 7_000);
}

// -----------------------------------------------------------------------------
// 4. Agregados e transições estritamente adjacentes (AC10)
// -----------------------------------------------------------------------------

#[test]
fn transition_pairs_require_strict_adjacency_without_idle_gap_or_unobserved() {
    let storage = Storage::open_in_memory().expect("mem db");
    let p_a = make_profile("editor.exe", "Editor");
    let p_b = make_profile("explorer.exe", "Explorer");
    storage.upsert_app_profile(&p_a).expect("p_a");
    storage.upsert_app_profile(&p_b).expect("p_b");

    let consent = make_consent(&[p_a.id, p_b.id]);
    storage.insert_consent_record(&consent).expect("consent");

    // Sessão 1: A -> Idle -> B (0 transições)
    let s1 = make_session(consent.id, current_utc_iso());
    storage.create_session(&s1).expect("s1");
    storage
        .insert_intervals(&[
            ActivityInterval {
                id: Uuid::new_v4(),
                session_id: s1.id,
                app_id: Some(p_a.id),
                start_ms: 0,
                end_ms: 5_000,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            },
            ActivityInterval {
                id: Uuid::new_v4(),
                session_id: s1.id,
                app_id: None,
                start_ms: 5_000,
                end_ms: 10_000,
                state: ActivityState::Idle,
                quality: ObservationQuality::EstimatedIdle,
            },
            ActivityInterval {
                id: Uuid::new_v4(),
                session_id: s1.id,
                app_id: Some(p_b.id),
                start_ms: 10_000,
                end_ms: 15_000,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            },
        ])
        .expect("intervals s1");
    storage.rebuild_session_aggregates(s1.id).expect("agg s1");
    assert!(storage
        .list_transition_pairs(s1.id)
        .expect("pairs s1")
        .is_empty());

    // Sessão 2: A -> Unobserved -> B (0 transições)
    let s2 = make_session(consent.id, current_utc_iso());
    storage.create_session(&s2).expect("s2");
    storage
        .insert_intervals(&[
            ActivityInterval {
                id: Uuid::new_v4(),
                session_id: s2.id,
                app_id: Some(p_a.id),
                start_ms: 0,
                end_ms: 5_000,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            },
            ActivityInterval {
                id: Uuid::new_v4(),
                session_id: s2.id,
                app_id: None,
                start_ms: 5_000,
                end_ms: 10_000,
                state: ActivityState::Unobserved,
                quality: ObservationQuality::Gap,
            },
            ActivityInterval {
                id: Uuid::new_v4(),
                session_id: s2.id,
                app_id: Some(p_b.id),
                start_ms: 10_000,
                end_ms: 15_000,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            },
        ])
        .expect("intervals s2");
    storage.rebuild_session_aggregates(s2.id).expect("agg s2");
    assert!(storage
        .list_transition_pairs(s2.id)
        .expect("pairs s2")
        .is_empty());

    // Sessão 3: A -> gap implícito (5_000..6_000) -> B (0 transições)
    let s3 = make_session(consent.id, current_utc_iso());
    storage.create_session(&s3).expect("s3");
    storage
        .insert_intervals(&[
            ActivityInterval {
                id: Uuid::new_v4(),
                session_id: s3.id,
                app_id: Some(p_a.id),
                start_ms: 0,
                end_ms: 5_000,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            },
            ActivityInterval {
                id: Uuid::new_v4(),
                session_id: s3.id,
                app_id: Some(p_b.id),
                start_ms: 6_000,
                end_ms: 10_000,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            },
        ])
        .expect("intervals s3");
    storage.rebuild_session_aggregates(s3.id).expect("agg s3");
    assert!(storage
        .list_transition_pairs(s3.id)
        .expect("pairs s3")
        .is_empty());

    // Sessão 4: A -> B estritamente adjacentes (1 transição)
    let s4 = make_session(consent.id, current_utc_iso());
    storage.create_session(&s4).expect("s4");
    storage
        .insert_intervals(&[
            ActivityInterval {
                id: Uuid::new_v4(),
                session_id: s4.id,
                app_id: Some(p_a.id),
                start_ms: 0,
                end_ms: 5_000,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            },
            ActivityInterval {
                id: Uuid::new_v4(),
                session_id: s4.id,
                app_id: Some(p_b.id),
                start_ms: 5_000,
                end_ms: 10_000,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            },
        ])
        .expect("intervals s4");
    storage.rebuild_session_aggregates(s4.id).expect("agg s4");
    let pairs = storage.list_transition_pairs(s4.id).expect("pairs s4");
    assert_eq!(pairs.len(), 1);
    assert_eq!(pairs[0].from_app_id, p_a.id);
    assert_eq!(pairs[0].to_app_id, p_b.id);
    assert_eq!(pairs[0].count, 1);
}

// -----------------------------------------------------------------------------
// 5. Retenção e exclusão em cascata (AC17)
// -----------------------------------------------------------------------------

#[test]
fn retention_policies_and_cascade_deletion_work() {
    let storage = Storage::open_in_memory().expect("mem db");
    let p_a = make_profile("editor.exe", "Editor");
    storage.upsert_app_profile(&p_a).expect("p_a");
    let consent = make_consent(&[p_a.id]);
    storage.insert_consent_record(&consent).expect("consent");

    let now_str = current_utc_iso();
    let now_secs = parse_utc_iso_to_epoch_secs(&now_str).expect("parse now");
    let old_10d = epoch_secs_to_utc_iso(now_secs - 10 * 86_400);

    let s_old = make_session(consent.id, old_10d.clone());
    storage.create_session(&s_old).expect("s_old");
    storage
        .insert_intervals(&[ActivityInterval {
            id: Uuid::new_v4(),
            session_id: s_old.id,
            app_id: Some(p_a.id),
            start_ms: 0,
            end_ms: 5_000,
            state: ActivityState::Active,
            quality: ObservationQuality::Observed,
        }])
        .expect("iv old");
    storage
        .rebuild_session_aggregates(s_old.id)
        .expect("agg old");

    let s_new = make_session(consent.id, now_str.clone());
    storage.create_session(&s_new).expect("s_new");
    storage
        .insert_intervals(&[ActivityInterval {
            id: Uuid::new_v4(),
            session_id: s_new.id,
            app_id: Some(p_a.id),
            start_ms: 0,
            end_ms: 5_000,
            state: ActivityState::Active,
            quality: ObservationQuality::Observed,
        }])
        .expect("iv new");
    storage
        .rebuild_session_aggregates(s_new.id)
        .expect("agg new");

    // Days7 apaga intervalos e agregados de s_old (10d atrás), preserva s_new.
    let rep = storage
        .apply_retention(RetentionPolicy::Days7, &now_str, None)
        .expect("retention 7d");
    assert_eq!(rep.deleted_intervals, 1);
    assert_eq!(rep.deleted_aggregates, 1);
    assert!(storage
        .list_intervals(s_old.id)
        .expect("old ivs")
        .is_empty());
    assert_eq!(storage.list_intervals(s_new.id).expect("new ivs").len(), 1);

    // confirmed == false deve cancelar sem apagar nada.
    let err = storage
        .delete(
            DeleteScope::Session {
                session_id: s_new.id,
            },
            false,
        )
        .expect_err("deve cancelar sem confirmação");
    assert_eq!(err.code, ErrorCode::Canceled);
    assert_eq!(
        storage.list_intervals(s_new.id).expect("still there").len(),
        1
    );

    // confirmed == true apaga tudo em cascata e relatório pós-exclusão vem vazio.
    let (del_rep, notice) = storage
        .delete_with_notice(
            DeleteScope::Session {
                session_id: s_new.id,
            },
            true,
        )
        .expect("delete confirmed");
    assert_eq!(del_rep.deleted_sessions, 1);
    assert_eq!(del_rep.deleted_intervals, 1);
    assert_eq!(del_rep.deleted_aggregates, 1);
    assert!(del_rep.wal_checkpointed);
    assert_eq!(notice, DELETION_LIMITATIONS_NOTICE);
    assert!(notice.contains("WAL") && notice.contains("SSD") && notice.contains("backups"));

    let aggs = storage
        .get_aggregates("2000-01-01T00:00:00Z", "2999-12-31T23:59:59Z", None)
        .expect("get aggregates");
    assert!(aggs.is_empty(), "relatório pós-exclusão deve estar vazio");
}

// -----------------------------------------------------------------------------
// 6. Backup / Restore e rejeição de arquivo corrompido (AC18)
// -----------------------------------------------------------------------------

#[test]
fn backup_and_restore_verify_integrity_and_reject_corrupt_file() {
    let guard = TempDirGuard(temp_dir("backup"));
    let src_path = guard.0.join("src.db");
    let bak_path = guard.0.join("backup.db");
    let corrupt_path = guard.0.join("corrupt.db");

    let src = Storage::open(&src_path).expect("open src");
    src.set_setting("idle_threshold_ms", "120000")
        .expect("set setting");
    src.backup_to(&bak_path).expect("backup_to");

    let dst = Storage::open_in_memory().expect("open dst");
    dst.restore_from(&bak_path).expect("restore_from");
    assert_eq!(
        dst.get_setting("idle_threshold_ms").expect("get"),
        Some("120000".to_owned())
    );

    fs::write(&corrupt_path, b"not a valid sqlite database file!").expect("write corrupt");
    assert!(
        dst.restore_from(&corrupt_path).is_err(),
        "deve rejeitar arquivo corrompido"
    );
}

// -----------------------------------------------------------------------------
// 7. Teste canário binário em .db, -wal e -shm (AC07, AC08)
// -----------------------------------------------------------------------------

#[test]
fn binary_scan_finds_zero_canaries_or_blocked_apps_in_db_wal_shm() {
    let guard = TempDirGuard(temp_dir("canary"));
    let db_path = guard.0.join("second_sight.db");

    let storage = Storage::open(&db_path).expect("open db");
    let ds = generate(DatasetConfig {
        seed: 42,
        segments: 60,
    });

    let editor = make_profile("editor.exe", "Editor");
    let explorer = make_profile("explorer.exe", "Explorer");
    let term = make_profile("terminal_fixture.exe", "Terminal");
    for p in [&editor, &explorer, &term] {
        storage.upsert_app_profile(p).expect("upsert");
    }

    let consent = make_consent(&[editor.id, explorer.id, term.id]);
    storage.insert_consent_record(&consent).expect("consent");
    let session = make_session(consent.id, current_utc_iso());
    storage.create_session(&session).expect("session");

    let mut iv = SessionIntervalizer::new(0);
    let mut to_store = Vec::new();
    for seg in &ds.segments {
        let (app_id, state, quality) = match &seg.activity {
            Activity::App { process } => {
                let id = match process.as_str() {
                    "editor.exe" => editor.id,
                    "explorer.exe" => explorer.id,
                    _ => term.id,
                };
                (
                    Some(id),
                    ActivityState::Active,
                    ObservationQuality::Observed,
                )
            }
            Activity::Idle => (None, ActivityState::Idle, ObservationQuality::EstimatedIdle),
            Activity::Locked | Activity::Unobserved => {
                (None, ActivityState::Unobserved, ObservationQuality::Gap)
            }
        };
        to_store.extend(
            iv.accept(make_event(
                session.id,
                consent.id,
                app_id,
                state,
                seg.start_ms,
                seg.end_ms,
                quality,
            ))
            .expect("accept"),
        );
    }
    to_store.extend(iv.flush(session.id, ds.summary.total_ms));
    storage
        .insert_intervals(&to_store)
        .expect("insert intervals");
    storage
        .rebuild_session_aggregates(session.id)
        .expect("aggregates");
    // Tenta inserir apps bloqueados e caminhos com canário antes da varredura.
    for blocked in blocked_apps() {
        let mut p = make_profile(blocked.process_name, "Blocked");
        p.id = OpaqueAppId::from_uuid(Uuid::new_v4());
        assert_eq!(
            storage
                .upsert_app_profile(&p)
                .expect_err("app bloqueado")
                .code,
            ErrorCode::DeniedScope
        );
    }
    for canary in ALL_CANARIES {
        let mut p = make_profile(&format!("C:\\temp\\{canary}\\editor.exe"), "Canary");
        p.id = OpaqueAppId::from_uuid(Uuid::new_v4());
        assert_eq!(
            storage
                .upsert_app_profile(&p)
                .expect_err("caminho com canário")
                .code,
            ErrorCode::DeniedScope
        );
    }

    // Varredura com o banco AINDA ABERTO (cobrindo .db, -wal e -shm ativos).
    scan_sqlite_artifacts(&db_path);

    storage
        .wal_checkpoint_truncate()
        .expect("wal_checkpoint_truncate");
    drop(storage);

    scan_sqlite_artifacts(&db_path);
}

fn scan_sqlite_artifacts(db_path: &Path) {
    for suffix in ["", "-wal", "-shm"] {
        let file = PathBuf::from(format!("{}{suffix}", db_path.display()));
        if !file.exists() {
            continue;
        }
        let bytes = fs::read(&file).expect("ler bytes do arquivo");
        let lossy = String::from_utf8_lossy(&bytes);
        for canary in ALL_CANARIES {
            assert!(
                !lossy.contains(canary),
                "canário {canary} encontrado em {}",
                file.display()
            );
        }
        for blocked in blocked_apps() {
            assert!(
                !lossy.contains(blocked.process_name),
                "app bloqueado {} encontrado em {}",
                blocked.process_name,
                file.display()
            );
        }
    }
}

// -----------------------------------------------------------------------------
// 8. Erro read-only mapeado para StorageFull redigido
// -----------------------------------------------------------------------------

#[test]
fn readonly_error_maps_to_redacted_storage_full() {
    let err = second_sight_storage::map_sqlite_err(&rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_READONLY),
        Some("attempt to write C:\\Users\\secret\\path\\second_sight.db".to_owned()),
    ));
    assert_eq!(err.code, ErrorCode::StorageFull);
    assert!(
        !err.message.contains("secret") && !err.message.contains("C:\\"),
        "mensagem de erro deve ser redigida: {}",
        err.message
    );
}

// -----------------------------------------------------------------------------
// 10. Regressões B4, B5 e endurecimentos P2 (auditoria Onda 1B)
// -----------------------------------------------------------------------------

#[test]
fn b4_wal_checkpoint_reports_busy_with_reader_and_truncates_after_release() {
    let guard = TempDirGuard(temp_dir("b4-wal"));
    let db_path = guard.0.join("second_sight.db");
    let storage = Storage::open(&db_path).expect("abrir db");

    let p_a = make_profile("editor.exe", "Editor");
    storage.upsert_app_profile(&p_a).expect("p_a");
    let consent = make_consent(&[p_a.id]);
    storage.insert_consent_record(&consent).expect("consent");

    let s1 = make_session(consent.id, current_utc_iso());
    let s1_id_str = s1.id.as_hyphenated().to_string();
    storage.create_session(&s1).expect("s1");
    storage
        .insert_intervals(&[ActivityInterval {
            id: Uuid::new_v4(),
            session_id: s1.id,
            app_id: Some(p_a.id),
            start_ms: 0,
            end_ms: 5_000,
            state: ActivityState::Active,
            quality: ObservationQuality::Observed,
        }])
        .expect("iv1");
    storage.rebuild_session_aggregates(s1.id).expect("agg1");

    // Leitor concorrente segura snapshot de leitura no WAL.
    let reader = Connection::open(&db_path).expect("abrir leitor concorrente");
    reader
        .execute_batch("BEGIN; SELECT COUNT(*) FROM sessions;")
        .expect("iniciar leitura concorrente");

    let blocked_rep = storage
        .delete(DeleteScope::Session { session_id: s1.id }, true)
        .expect("delete com leitor aberto");
    assert_eq!(blocked_rep.deleted_sessions, 1);
    assert!(
        !blocked_rep.wal_checkpointed,
        "com leitor concorrente aberto wal_checkpointed deve ser false"
    );
    assert_eq!(
        storage
            .wal_checkpoint_truncate()
            .expect_err("checkpoint bloqueado deve falhar")
            .code,
        ErrorCode::StorageFull
    );

    // Libera leitor concorrente e confirma checkpoint + truncamento real do -wal.
    reader.execute_batch("COMMIT;").expect("encerrar leitura");
    drop(reader);

    let s2 = make_session(consent.id, current_utc_iso());
    storage.create_session(&s2).expect("s2");
    let clean_rep = storage
        .delete(DeleteScope::Session { session_id: s2.id }, true)
        .expect("delete sem leitor");
    assert!(
        clean_rep.wal_checkpointed,
        "sem leitor concorrente wal_checkpointed deve ser true"
    );

    let wal_path = PathBuf::from(format!("{}-wal", db_path.display()));
    if wal_path.exists() {
        let wal_bytes = fs::read(&wal_path).expect("ler -wal");
        assert_eq!(wal_bytes.len(), 0, "-wal deve ser truncado para 0 bytes");
        assert!(!String::from_utf8_lossy(&wal_bytes).contains(&s1_id_str));
    }
    let db_bytes = fs::read(&db_path).expect("ler .db");
    assert!(
        !String::from_utf8_lossy(&db_bytes).contains(&s1_id_str),
        "ID da sessão apagada não deve permanecer no .db após secure_delete + VACUUM"
    );
}

#[test]
fn b5_delete_scope_app_cascades_and_recalculates_transitions() {
    let guard = TempDirGuard(temp_dir("b5-app"));
    let db_path = guard.0.join("second_sight.db");
    let storage = Storage::open(&db_path).expect("abrir db");

    let app_a = make_profile("editor.exe", "Editor");
    let app_b = make_profile("explorer.exe", "Explorer");
    storage.upsert_app_profile(&app_a).expect("app_a");
    storage.upsert_app_profile(&app_b).expect("app_b");

    let consent = make_consent(&[app_a.id, app_b.id]);
    storage.insert_consent_record(&consent).expect("consent");

    let session = make_session(consent.id, current_utc_iso());
    storage.create_session(&session).expect("session");

    let iv_a_id = Uuid::new_v4();
    let iv_b_id = Uuid::new_v4();
    storage
        .insert_intervals(&[
            ActivityInterval {
                id: iv_a_id,
                session_id: session.id,
                app_id: Some(app_a.id),
                start_ms: 0,
                end_ms: 5_000,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            },
            ActivityInterval {
                id: iv_b_id,
                session_id: session.id,
                app_id: Some(app_b.id),
                start_ms: 5_000,
                end_ms: 10_000,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            },
        ])
        .expect("intervals");
    storage
        .rebuild_session_aggregates(session.id)
        .expect("aggs");

    // Cria rule_version, opportunity, opportunity_evidence (referenciando iv_a_id) e feedback.
    let raw = Connection::open(&db_path).expect("raw conn");
    let rule_id = Uuid::new_v4().as_hyphenated().to_string();
    let opp_id = Uuid::new_v4().as_hyphenated().to_string();
    let ev_id = Uuid::new_v4().as_hyphenated().to_string();
    let iv_json = serde_json::to_string(&[iv_a_id.as_hyphenated().to_string()]).expect("json");
    let now = current_utc_iso();
    raw.execute(
        "INSERT INTO rule_versions (id, rule_key, version, parameters_json, enabled)
         VALUES (?1, 'switch_rate', 1, '{}', 1)",
        [&rule_id],
    )
    .expect("rule");
    raw.execute(
        "INSERT INTO opportunities (id, rule_version_id, session_id, kind, hypothesis, confidence, status, created_at)
         VALUES (?1, ?2, ?3, 'high_switching', 'hipotese sintetica', 'low', 'candidate', ?4)",
        rusqlite::params![opp_id, rule_id, session.id.as_hyphenated().to_string(), now],
    )
    .expect("opp");
    raw.execute(
        "INSERT INTO opportunity_evidence (id, opportunity_id, observation_kind, interval_ids_json, count, coverage_bps, bounded_range)
         VALUES (?1, ?2, 'transitions', ?3, 1, 10000, '0..10000')",
        rusqlite::params![ev_id, opp_id, iv_json],
    )
    .expect("ev");
    raw.execute(
        "INSERT INTO feedback (opportunity_id, verdict, note, updated_at)
         VALUES (?1, 'useful', NULL, ?2)",
        rusqlite::params![opp_id, now],
    )
    .expect("feedback");
    drop(raw);

    let rep = storage
        .delete(DeleteScope::App { app_id: app_a.id }, true)
        .expect("delete app_a");
    assert_eq!(rep.deleted_intervals, 1);
    assert_eq!(rep.deleted_aggregates, 1);
    assert_eq!(rep.deleted_opportunities, 1);

    let verify = Connection::open(&db_path).expect("verify conn");
    let count_for = |sql: &str, param: &str| -> i64 {
        verify
            .query_row(sql, [param], |r| r.get(0))
            .expect("count query")
    };
    let aid = app_a.id.as_hyphenated();
    assert_eq!(
        count_for(
            "SELECT COUNT(*) FROM activity_intervals WHERE app_id = ?1",
            &aid
        ),
        0
    );
    assert_eq!(
        count_for(
            "SELECT COUNT(*) FROM session_aggregates WHERE app_id = ?1",
            &aid
        ),
        0
    );
    assert_eq!(
        count_for(
            "SELECT COUNT(*) FROM transition_pairs WHERE from_app_id = ?1 OR to_app_id = ?1",
            &aid
        ),
        0
    );
    assert_eq!(
        count_for("SELECT COUNT(*) FROM consent_apps WHERE app_id = ?1", &aid),
        0
    );
    assert_eq!(
        count_for("SELECT COUNT(*) FROM app_profiles WHERE id = ?1", &aid),
        0
    );
    assert_eq!(
        count_for(
            "SELECT COUNT(*) FROM opportunity_evidence WHERE id = ?1",
            &ev_id
        ),
        0
    );
    assert_eq!(
        count_for("SELECT COUNT(*) FROM opportunities WHERE id = ?1", &opp_id),
        0
    );
    assert_eq!(
        count_for(
            "SELECT COUNT(*) FROM feedback WHERE opportunity_id = ?1",
            &opp_id
        ),
        0
    );

    // Transições do app_b restantes devem ter sido zeradas.
    let app_b_transitions: i64 = verify
        .query_row(
            "SELECT transitions FROM session_aggregates WHERE session_id = ?1 AND app_id = ?2",
            rusqlite::params![
                session.id.as_hyphenated().to_string(),
                app_b.id.as_hyphenated()
            ],
            |r| r.get(0),
        )
        .expect("app_b transitions");
    assert_eq!(app_b_transitions, 0);
}

#[test]
fn retention_end_of_session_removes_opportunities() {
    let guard = TempDirGuard(temp_dir("ret-eos"));
    let db_path = guard.0.join("second_sight.db");
    let storage = Storage::open(&db_path).expect("open db");

    let app_a = make_profile("editor.exe", "Editor");
    storage.upsert_app_profile(&app_a).expect("app_a");
    let consent = make_consent(&[app_a.id]);
    storage.insert_consent_record(&consent).expect("consent");
    let now = current_utc_iso();
    let session = make_session(consent.id, now.clone());
    storage.create_session(&session).expect("session");
    storage
        .insert_intervals(&[ActivityInterval {
            id: Uuid::new_v4(),
            session_id: session.id,
            app_id: Some(app_a.id),
            start_ms: 0,
            end_ms: 2_000,
            state: ActivityState::Active,
            quality: ObservationQuality::Observed,
        }])
        .expect("iv");
    storage
        .rebuild_session_aggregates(session.id)
        .expect("aggs");

    let raw = Connection::open(&db_path).expect("raw");
    let rule_id = Uuid::new_v4().as_hyphenated().to_string();
    let opp_id = Uuid::new_v4().as_hyphenated().to_string();
    raw.execute(
        "INSERT INTO rule_versions (id, rule_key, version, parameters_json, enabled)
         VALUES (?1, 'eos_rule', 1, '{}', 1)",
        [&rule_id],
    )
    .expect("rule");
    raw.execute(
        "INSERT INTO opportunities (id, rule_version_id, session_id, kind, hypothesis, confidence, status, created_at)
         VALUES (?1, ?2, ?3, 'eos', 'hipotese', 'low', 'candidate', ?4)",
        rusqlite::params![opp_id, rule_id, session.id.as_hyphenated().to_string(), now],
    )
    .expect("opp");
    drop(raw);

    let rep = storage
        .apply_retention(RetentionPolicy::EndOfSession, &now, Some(session.id))
        .expect("retention eos");
    assert_eq!(rep.deleted_intervals, 1);
    assert_eq!(rep.deleted_aggregates, 1);
    assert_eq!(rep.deleted_opportunities, 1);
}

#[test]
fn backup_times_out_when_destination_is_exclusively_locked() {
    let guard = TempDirGuard(temp_dir("backup-timeout"));
    let src_path = guard.0.join("src.db");
    let dst_path = guard.0.join("locked_dst.db");

    let src = Storage::open(&src_path).expect("open src");
    src.set_setting("k", "v").expect("set");

    let locker = Connection::open(&dst_path).expect("open locker");
    locker
        .execute_batch("CREATE TABLE t(x INTEGER); BEGIN EXCLUSIVE; INSERT INTO t VALUES (1);")
        .expect("lock dst");

    let start = std::time::Instant::now();
    let err = src
        .backup_to(&dst_path)
        .expect_err("backup com destino bloqueado deve falhar por timeout");
    let elapsed = start.elapsed();

    assert_eq!(err.code, ErrorCode::StorageFull);
    assert!(
        elapsed < std::time::Duration::from_secs(15),
        "backup não deve travar indefinidamente: {:?}",
        elapsed
    );

    let _ = locker.execute_batch("ROLLBACK;");
}

#[test]
fn restore_rejects_malicious_or_incompatible_backups() {
    let guard = TempDirGuard(temp_dir("restore-malicious"));
    let base_path = guard.0.join("base.db");
    let base = Storage::open(&base_path).expect("open base");
    base.set_setting("k", "ok").expect("set");
    let target = Storage::open_in_memory().expect("target");

    // 1. Backup sem trigger obrigatório.
    let no_trigger_path = guard.0.join("no_trigger.db");
    base.backup_to(&no_trigger_path).expect("bak 1");
    {
        let conn = Connection::open(&no_trigger_path).expect("open 1");
        conn.execute_batch("DROP TRIGGER trg_activity_intervals_no_overlap_insert;")
            .expect("drop trigger");
    }
    assert!(
        target.restore_from(&no_trigger_path).is_err(),
        "deve rejeitar backup sem trigger obrigatório"
    );

    // 2. Backup com chave estrangeira violada.
    let bad_fk_path = guard.0.join("bad_fk.db");
    base.backup_to(&bad_fk_path).expect("bak 2");
    {
        let conn = Connection::open(&bad_fk_path).expect("open 2");
        conn.execute_batch(
            "PRAGMA foreign_keys = OFF;
             INSERT INTO sessions (id, consent_id, state, started_at, ended_at, planned_ms, last_heartbeat_ms, stop_reason)
             VALUES ('00000000-0000-0000-0000-000000000001', '00000000-0000-0000-0000-000000000099', 'OFF', '2026-01-01T00:00:00Z', NULL, 0, 0, NULL);",
        )
        .expect("insert bad fk");
    }
    assert!(
        target.restore_from(&bad_fk_path).is_err(),
        "deve rejeitar backup com FK violada"
    );

    // 3. Backup com versão 99 em schema_migrations.
    let bad_ver_path = guard.0.join("bad_ver.db");
    base.backup_to(&bad_ver_path).expect("bak 3");
    {
        let conn = Connection::open(&bad_ver_path).expect("open 3");
        conn.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (99, '2026-01-01T00:00:00Z')",
            [],
        )
        .expect("insert v99");
    }
    assert!(
        target.restore_from(&bad_ver_path).is_err(),
        "deve rejeitar backup com versão 99"
    );

    // 4. Backup com tabela extra proibida `screenshots`.
    let extra_tbl_path = guard.0.join("extra_tbl.db");
    base.backup_to(&extra_tbl_path).expect("bak 4");
    {
        let conn = Connection::open(&extra_tbl_path).expect("open 4");
        conn.execute_batch("CREATE TABLE screenshots (id TEXT PRIMARY KEY);")
            .expect("create extra table");
    }
    assert!(
        target.restore_from(&extra_tbl_path).is_err(),
        "deve rejeitar backup com tabela extra screenshots"
    );
}

#[test]
fn storage_self_defense_rejects_denied_apps_paths_and_free_text_audit() {
    let storage = Storage::open_in_memory().expect("mem db");

    for bad_key in [
        "chrome.exe",
        "1password.exe",
        "C:\\Users\\alice\\CANARY_SECRET\\editor.exe",
        "https://example.com/app",
        "editor with spaces.exe",
        "",
    ] {
        let profile = AppProfile {
            id: OpaqueAppId::from_uuid(Uuid::new_v4()),
            app_key: bad_key.to_owned(),
            label: "Bad".to_owned(),
            consent_scope: ConsentMode::Metadata,
            enabled: true,
            created_at: current_utc_iso(),
        };
        let err = storage
            .upsert_app_profile(&profile)
            .expect_err("chave inválida ou bloqueada deve ser rejeitada");
        assert_eq!(err.code, ErrorCode::DeniedScope, "chave: {bad_key}");
    }

    for (action, result) in [
        ("texto livre com espacos", "ok"),
        ("privacy_delete", "CANARY_SECRET"),
        ("UpperCase", "ok"),
        ("", "ok"),
    ] {
        let err = storage
            .append_privacy_audit(action, result, POLICY_VERSION)
            .expect_err("audit com texto livre deve ser rejeitado");
        assert_eq!(err.code, ErrorCode::InvalidInput);
    }

    // Token curto válido deve passar.
    storage
        .append_privacy_audit("privacy_delete", "ok", POLICY_VERSION)
        .expect("token válido deve passar");
}

#[test]
fn intervalizer_handles_consecutive_short_switches_gap_merge_and_flush_clamp() {
    let session_id = Uuid::new_v4();
    let consent_id = Uuid::new_v4();
    let app_a = OpaqueAppId::from_normalized_key("editor.exe");
    let app_b = OpaqueAppId::from_normalized_key("explorer.exe");
    let app_c = OpaqueAppId::from_normalized_key("calculator.exe");
    let app_d = OpaqueAppId::from_normalized_key("notepad.exe");

    let mut iv = SessionIntervalizer::new(1_000);
    let mut all = Vec::new();
    all.extend(
        iv.accept(make_event(
            session_id,
            consent_id,
            Some(app_a),
            ActivityState::Active,
            0,
            5_000,
            ObservationQuality::Observed,
        ))
        .expect("A"),
    );
    all.extend(
        iv.accept(make_event(
            session_id,
            consent_id,
            Some(app_b),
            ActivityState::Active,
            5_000,
            5_200,
            ObservationQuality::Observed,
        ))
        .expect("B 200ms"),
    );
    all.extend(
        iv.accept(make_event(
            session_id,
            consent_id,
            Some(app_c),
            ActivityState::Active,
            5_200,
            5_400,
            ObservationQuality::Observed,
        ))
        .expect("C 200ms"),
    );
    all.extend(
        iv.accept(make_event(
            session_id,
            consent_id,
            Some(app_d),
            ActivityState::Active,
            5_400,
            5_600,
            ObservationQuality::Observed,
        ))
        .expect("D 200ms"),
    );
    all.extend(iv.flush(session_id, 5_600));

    // Apenas A deve ser Active; B/C/D devem virar uma única lacuna fundida 5_000..5_600.
    assert_eq!(
        all.len(),
        2,
        "esperava [Active A, Gap fundido], obteve {all:?}"
    );
    assert_eq!(all[0].state, ActivityState::Active);
    assert_eq!(all[0].app_id, Some(app_a));
    assert_eq!((all[0].start_ms, all[0].end_ms), (0, 5_000));
    assert_eq!(all[1].state, ActivityState::Unobserved);
    assert_eq!(all[1].app_id, None);
    assert_eq!(all[1].quality, ObservationQuality::Gap);
    assert_eq!((all[1].start_ms, all[1].end_ms), (5_000, 5_600));

    // Testa flush truncando p.end_ms > end_ms e descartando quando end_ms <= p.start_ms.
    let mut iv2 = SessionIntervalizer::new(1_000);
    iv2.accept(make_event(
        session_id,
        consent_id,
        Some(app_a),
        ActivityState::Active,
        1_000,
        5_000,
        ObservationQuality::Observed,
    ))
    .expect("iv2 A");
    let clamped = iv2.flush(session_id, 3_000);
    assert_eq!(clamped.len(), 1);
    assert_eq!((clamped[0].start_ms, clamped[0].end_ms), (1_000, 3_000));

    let mut iv3 = SessionIntervalizer::new(1_000);
    iv3.accept(make_event(
        session_id,
        consent_id,
        Some(app_a),
        ActivityState::Active,
        1_000,
        5_000,
        ObservationQuality::Observed,
    ))
    .expect("iv3 A");
    assert!(iv3.flush(session_id, 1_000).is_empty());
}

#[cfg(windows)]
#[test]
fn apply_user_only_acl_sets_protected_dacl_for_sy_and_current_user_only() {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
    use windows::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
        GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT,
    };
    use windows::Win32::Security::{
        GetTokenInformation, TokenUser, DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
        TOKEN_QUERY, TOKEN_USER,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let guard = TempDirGuard(temp_dir("acl-verify"));
    apply_user_only_acl(&guard.0).expect("aplicar ACL");

    // Descobre SID do usuário corrente.
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.expect("token");
    let mut needed = 0u32;
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut needed) };
    let mut buf = vec![0u8; needed as usize];
    unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast::<c_void>()),
            needed,
            &mut needed,
        )
    }
    .expect("TokenUser");
    let user = unsafe { &*(buf.as_ptr().cast::<TOKEN_USER>()) };
    let mut sid_pwstr = PWSTR::null();
    unsafe { ConvertSidToStringSidW(user.User.Sid, &mut sid_pwstr) }.expect("sid string");
    let user_sid = unsafe { sid_pwstr.to_string() }.expect("utf8 sid");
    unsafe {
        let _ = LocalFree(Some(HLOCAL(sid_pwstr.0.cast::<c_void>())));
        let _ = CloseHandle(token);
    }

    // Lê a DACL real do diretório via GetNamedSecurityInfoW.
    let path_wide: Vec<u16> = guard
        .0
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut sd = PSECURITY_DESCRIPTOR::default();
    let status = unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(path_wide.as_ptr()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            None,
            None,
            &mut sd,
        )
    };
    assert_eq!(status.0, 0, "GetNamedSecurityInfoW falhou");

    let mut sddl_pwstr = PWSTR::null();
    let mut sddl_len = 0u32;
    unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut sddl_pwstr,
            Some(&mut sddl_len),
        )
    }
    .expect("ConvertSecurityDescriptorToStringSecurityDescriptorW");
    let sddl = unsafe { sddl_pwstr.to_string() }.expect("utf8 sddl");
    unsafe {
        let _ = LocalFree(Some(HLOCAL(sddl_pwstr.0.cast::<c_void>())));
        let _ = LocalFree(Some(HLOCAL(sd.0)));
    }

    assert!(
        sddl.starts_with("D:P"),
        "DACL deve ser protegida (D:P): {sddl}"
    );
    let aces: Vec<&str> = sddl
        .split('(')
        .skip(1)
        .map(|s| s.trim_end_matches(')'))
        .collect();
    assert_eq!(
        aces.len(),
        2,
        "esperava exatamente 2 ACEs (SY e usuário): {sddl}"
    );
    assert!(
        aces.iter().any(|ace| ace.ends_with(";;;SY")),
        "faltou ACE SY: {sddl}"
    );
    assert!(
        aces.iter()
            .any(|ace| ace_matches_current_user(ace, &user_sid)),
        "faltou ACE do usuário corrente ({user_sid}): {sddl}"
    );
}

fn ace_matches_current_user(ace: &str, user_sid: &str) -> bool {
    let user_suffix = format!(";;;{user_sid}");
    ace.ends_with(&user_suffix) || (user_sid.ends_with("-500") && ace.ends_with(";;;LA"))
}

#[test]
fn ace_matches_current_user_accepts_la_alias_only_for_rid_500() {
    let admin_sid = "S-1-5-21-1326781838-1725453237-3268527573-500";
    let regular_sid = "S-1-5-21-1326781838-1725453237-3268527573-1001";

    assert!(ace_matches_current_user("A;OICI;FA;;;LA", admin_sid));
    assert!(ace_matches_current_user(
        &format!("A;OICI;FA;;;{admin_sid}"),
        admin_sid
    ));
    assert!(!ace_matches_current_user("A;OICI;FA;;;SY", admin_sid));

    assert!(ace_matches_current_user(
        &format!("A;OICI;FA;;;{regular_sid}"),
        regular_sid
    ));
    assert!(!ace_matches_current_user("A;OICI;FA;;;LA", regular_sid));
}

// -----------------------------------------------------------------------------
// 9. Scanner estático recursivo em src/
// -----------------------------------------------------------------------------

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read_dir") {
        let entry = entry.expect("entry");
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

#[test]
fn static_scan_forbids_process_network_and_input_injection() {
    let src_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_rs_files(&src_dir, &mut files);
    assert!(!files.is_empty());

    let forbidden = [
        "Command::new",
        "std::process",
        "std::net",
        "reqwest",
        "SendInput",
    ];
    for file in files {
        let content = fs::read_to_string(&file).expect("read rs");
        for pat in forbidden {
            assert!(
                !content.contains(pat),
                "padrão proibido '{pat}' encontrado em {}",
                file.display()
            );
        }
    }
}

#[test]
fn n2_delete_app_after_interval_retention_and_strict_schema_defenses() {
    let dir_path = temp_dir("n2-retention-schema");
    let _guard = TempDirGuard(dir_path.clone());
    let db_path = dir_path.join("second_sight.db");
    let storage = Storage::open(&db_path).expect("open storage");

    let editor = make_profile("editor", "Editor");
    let explorer = make_profile("explorer", "Explorer");
    storage.upsert_app_profile(&editor).expect("upsert editor");
    storage
        .upsert_app_profile(&explorer)
        .expect("upsert explorer");

    // Sessão de 10 dias atrás: retenção Days30 apaga intervalos (>7d), mas mantém agregados/oportunidades.
    let consent = make_consent(&[editor.id, explorer.id]);
    let consent_id = consent.id;
    let session_id = Uuid::new_v4();
    let old_start = "2026-12-10T10:00:00Z";
    let now_utc = "2026-12-20T10:00:00Z";
    storage
        .insert_consent_record(&consent)
        .expect("insert consent");
    storage
        .create_session(&StoredSession {
            id: session_id,
            consent_id,
            state: SessionState::Off,
            started_at: old_start.to_owned(),
            ended_at: Some("2026-12-10T10:30:00Z".to_owned()),
            planned_ms: 1_800_000,
            last_heartbeat_ms: 10_000,
            stop_reason: Some(StopReason::UserStopped),
        })
        .expect("create session");

    let iv1 = Uuid::new_v4();
    let iv2 = Uuid::new_v4();
    storage
        .insert_intervals(&[
            ActivityInterval {
                id: iv1,
                session_id,
                app_id: Some(editor.id),
                start_ms: 0,
                end_ms: 5_000,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            },
            ActivityInterval {
                id: iv2,
                session_id,
                app_id: Some(explorer.id),
                start_ms: 5_000,
                end_ms: 10_000,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            },
        ])
        .expect("insert intervals");
    storage
        .rebuild_session_aggregates(session_id)
        .expect("rebuild aggregates");

    // Insere regra, oportunidade e evidência ligadas à sessão.
    let rule_id = Uuid::new_v4().as_hyphenated().to_string();
    let opp_id = Uuid::new_v4().as_hyphenated().to_string();
    let ev_id = Uuid::new_v4().as_hyphenated().to_string();
    {
        let raw = Connection::open(&db_path).expect("raw conn");
        raw.execute(
            "INSERT INTO rule_versions (id, rule_key, version, parameters_json, enabled)
             VALUES (?1, 'switch_pair', 1, '{}', 1)",
            [&rule_id],
        )
        .expect("rule");
        raw.execute(
            "INSERT INTO opportunities (id, rule_version_id, session_id, kind, hypothesis, confidence, status, created_at)
             VALUES (?1, ?2, ?3, 'switch_pair', 'editor <-> explorer', 'medium', 'candidate', ?4)",
            rusqlite::params![&opp_id, &rule_id, session_id.as_hyphenated().to_string(), old_start],
        )
        .expect("opp");
        raw.execute(
            "INSERT INTO opportunity_evidence (id, opportunity_id, observation_kind, interval_ids_json, count, coverage_bps, bounded_range)
             VALUES (?1, ?2, 'transition', ?3, 1, 10000, '0..10000')",
            rusqlite::params![&ev_id, &opp_id, format!("[\"{}\",\"{}\"]", iv1.as_hyphenated(), iv2.as_hyphenated())],
        )
        .expect("evidence");
    }

    // 1. Retenção Days30 remove intervalos (>7d), mantendo agregados e oportunidades (<30d).
    let ret = storage
        .apply_retention(RetentionPolicy::Days30, now_utc, None)
        .expect("retention 30d");
    assert_eq!(ret.deleted_intervals, 2);
    assert_eq!(ret.deleted_aggregates, 0);
    assert_eq!(ret.deleted_opportunities, 0);

    // 2. DeleteScope::App após retenção de intervalos DEVE propagar para oportunidades e evidências (B5/N2).
    let del = storage
        .delete(DeleteScope::App { app_id: editor.id }, true)
        .expect("delete editor");
    assert_eq!(del.deleted_opportunities, 1);
    {
        let raw = Connection::open(&db_path).expect("raw conn");
        let opp_cnt: i64 = raw
            .query_row("SELECT COUNT(*) FROM opportunities", [], |r| r.get(0))
            .expect("opp cnt");
        let ev_cnt: i64 = raw
            .query_row("SELECT COUNT(*) FROM opportunity_evidence", [], |r| {
                r.get(0)
            })
            .expect("ev cnt");
        assert_eq!(opp_cnt, 0);
        assert_eq!(ev_cnt, 0);
    }

    // 3. Defesa própria em upsert_app_profile (app incerto e label com caminho) e privacy_audit (policy_version livre).
    let uncertain = make_profile("CANARY_TITLE_SECRET_991", "SafeLabel");
    assert_eq!(
        storage.upsert_app_profile(&uncertain).unwrap_err().code,
        ErrorCode::DeniedScope
    );
    let bad_label = make_profile("editor", r"C:\Secret\CANARY_PATH_C_SECRET_664");
    assert_eq!(
        storage.upsert_app_profile(&bad_label).unwrap_err().code,
        ErrorCode::DeniedScope
    );
    assert_eq!(
        storage
            .append_privacy_audit("privacy_delete", "ok", "texto livre proibido")
            .unwrap_err()
            .code,
        ErrorCode::InvalidInput
    );

    // 4. Restore estrito rejeita trigger adulterado para SELECT 1 e coluna extra window_title.
    let tampered_trigger_path = dir_path.join("tampered_trigger.db");
    storage
        .backup_to(&tampered_trigger_path)
        .expect("backup for trigger tamper");
    {
        let raw = Connection::open(&tampered_trigger_path).expect("open tampered trigger");
        raw.execute_batch(
            "DROP TRIGGER trg_activity_intervals_no_overlap_insert;
             CREATE TRIGGER trg_activity_intervals_no_overlap_insert
             BEFORE INSERT ON activity_intervals BEGIN SELECT 1; END;",
        )
        .expect("tamper trigger");
    }
    assert!(storage.restore_from(&tampered_trigger_path).is_err());

    let tampered_col_path = dir_path.join("tampered_col.db");
    storage
        .backup_to(&tampered_col_path)
        .expect("backup for col tamper");
    {
        let raw = Connection::open(&tampered_col_path).expect("open tampered col");
        raw.execute_batch("ALTER TABLE activity_intervals ADD COLUMN window_title TEXT;")
            .expect("add forbidden col");
    }
    assert!(storage.restore_from(&tampered_col_path).is_err());

    // 5. Rejeita tabela disfarçada `sqliteXscreenshots` (GLOB vs LIKE) e label com controle/excesso.
    let fake_sqlite_path = dir_path.join("fake_sqlite.db");
    storage
        .backup_to(&fake_sqlite_path)
        .expect("backup for fake sqlite table");
    {
        let raw = Connection::open(&fake_sqlite_path).expect("open fake sqlite");
        raw.execute_batch("CREATE TABLE sqliteXscreenshots (id TEXT, img BLOB);")
            .expect("create sqliteXscreenshots");
    }
    assert!(storage.restore_from(&fake_sqlite_path).is_err());

    let control_label = make_profile("editor", "\nEditor\t");
    assert_eq!(
        storage.upsert_app_profile(&control_label).unwrap_err().code,
        ErrorCode::DeniedScope
    );
    let huge_label = make_profile("editor", &format!("{}Editor", " ".repeat(100)));
    assert_eq!(
        storage.upsert_app_profile(&huge_label).unwrap_err().code,
        ErrorCode::DeniedScope
    );
}

#[test]
fn r1_retention_preserves_confirmed_trial_measured_and_noted_opportunities_and_delete_app_still_removes_them(
) {
    let dir_path = temp_dir("r1-retention-confirmed");
    let _guard = TempDirGuard(dir_path.clone());
    let db_path = dir_path.join("second_sight.db");
    let storage = Storage::open(&db_path).expect("open storage");

    let editor = make_profile("editor", "Editor");
    storage.upsert_app_profile(&editor).expect("upsert editor");
    let consent = make_consent(&[editor.id]);
    storage
        .insert_consent_record(&consent)
        .expect("insert consent");

    let session_id = Uuid::new_v4();
    let old_start = "2026-11-10T10:00:00Z";
    let now_utc = "2026-12-20T10:00:00Z";
    storage
        .create_session(&StoredSession {
            id: session_id,
            consent_id: consent.id,
            state: SessionState::Off,
            started_at: old_start.to_owned(),
            ended_at: Some("2026-11-10T10:30:00Z".to_owned()),
            planned_ms: 1_800_000,
            last_heartbeat_ms: 5_000,
            stop_reason: Some(StopReason::UserStopped),
        })
        .expect("create session");

    let rule_id = Uuid::new_v4().as_hyphenated().to_string();
    let opp_candidate = Uuid::new_v4().as_hyphenated().to_string();
    let opp_confirmed = Uuid::new_v4().as_hyphenated().to_string();
    let opp_noted = Uuid::new_v4().as_hyphenated().to_string();
    let opp_measured = Uuid::new_v4().as_hyphenated().to_string();
    {
        let raw = Connection::open(&db_path).expect("raw conn");
        raw.execute(
            "INSERT INTO rule_versions (id, rule_key, version, parameters_json, enabled)
             VALUES (?1, 'r1_rule', 1, '{}', 1)",
            [&rule_id],
        )
        .expect("rule");
        let sid = session_id.as_hyphenated().to_string();
        raw.execute(
            "INSERT INTO opportunities (id, rule_version_id, session_id, kind, hypothesis, confidence, status, created_at)
             VALUES (?1, ?2, ?3, 'k', 'cand', 'low', 'candidate', ?4)",
            rusqlite::params![&opp_candidate, &rule_id, &sid, old_start],
        )
        .expect("opp_candidate");
        raw.execute(
            "INSERT INTO opportunities (id, rule_version_id, session_id, kind, hypothesis, confidence, status, created_at)
             VALUES (?1, ?2, ?3, 'k', 'conf', 'confirmed', 'actionable', ?4)",
            rusqlite::params![&opp_confirmed, &rule_id, &sid, old_start],
        )
        .expect("opp_confirmed");
        raw.execute(
            "INSERT INTO opportunities (id, rule_version_id, session_id, kind, hypothesis, confidence, status, created_at)
             VALUES (?1, ?2, ?3, 'k', 'noted', 'medium', 'candidate', ?4)",
            rusqlite::params![&opp_noted, &rule_id, &sid, old_start],
        )
        .expect("opp_noted");
        raw.execute(
            "INSERT INTO feedback (opportunity_id, verdict, note, updated_at)
             VALUES (?1, 'useful', 'nota voluntaria do usuario', ?2)",
            rusqlite::params![&opp_noted, old_start],
        )
        .expect("feedback note");
        raw.execute(
            "INSERT INTO opportunities (id, rule_version_id, session_id, kind, hypothesis, confidence, status, created_at)
             VALUES (?1, ?2, ?3, 'k', 'meas', 'medium', 'measured', ?4)",
            rusqlite::params![&opp_measured, &rule_id, &sid, old_start],
        )
        .expect("opp_measured");
    }

    // Retenção Days1 (e EndOfSession) deve apagar SOMENTE a candidata sem nota e preservar as outras 3.
    let ret = storage
        .apply_retention(RetentionPolicy::Days1, now_utc, None)
        .expect("retention Days1");
    assert_eq!(ret.deleted_opportunities, 1);

    let ret_eos = storage
        .apply_retention(RetentionPolicy::EndOfSession, now_utc, Some(session_id))
        .expect("retention EndOfSession");
    assert_eq!(ret_eos.deleted_opportunities, 0);

    {
        let raw = Connection::open(&db_path).expect("raw conn");
        let opp_cnt: i64 = raw
            .query_row("SELECT COUNT(*) FROM opportunities", [], |r| r.get(0))
            .expect("opp cnt");
        let fb_cnt: i64 = raw
            .query_row("SELECT COUNT(*) FROM feedback", [], |r| r.get(0))
            .expect("fb cnt");
        assert_eq!(
            opp_cnt, 3,
            "confirmada, com nota e measured devem sobreviver"
        );
        assert_eq!(fb_cnt, 1, "nota voluntária do usuário deve sobreviver");
    }

    // Exclusão explícita DeleteScope::App deve localizar a sessão via consent_apps e apagar as 3 restantes!
    let del = storage
        .delete(DeleteScope::App { app_id: editor.id }, true)
        .expect("delete editor");
    assert_eq!(del.deleted_opportunities, 3);
    {
        let raw = Connection::open(&db_path).expect("raw conn");
        let opp_cnt: i64 = raw
            .query_row("SELECT COUNT(*) FROM opportunities", [], |r| r.get(0))
            .expect("opp cnt");
        let fb_cnt: i64 = raw
            .query_row("SELECT COUNT(*) FROM feedback", [], |r| r.get(0))
            .expect("fb cnt");
        assert_eq!(opp_cnt, 0);
        assert_eq!(fb_cnt, 0);
    }
}

#[test]
fn r2_delete_unused_app_preserves_other_app_opportunities_and_notes() {
    let dir_path = temp_dir("r2-unused-app-isolation");
    let _guard = TempDirGuard(dir_path.clone());
    let db_path = dir_path.join("second_sight.db");
    let storage = Storage::open(&db_path).expect("open storage");

    let editor = make_profile("editor", "Editor");
    let explorer = make_profile("explorer", "Explorer");
    storage.upsert_app_profile(&editor).expect("upsert editor");
    storage
        .upsert_app_profile(&explorer)
        .expect("upsert explorer");

    // Consentimento autoriza ambos, mas apenas `explorer` é usado nas sessões.
    let consent = make_consent(&[editor.id, explorer.id]);
    storage
        .insert_consent_record(&consent)
        .expect("insert consent");

    let recent_session_id = Uuid::new_v4();
    let old_session_id = Uuid::new_v4();
    let recent_start = "2026-12-20T09:00:00Z";
    let old_start = "2026-12-10T10:00:00Z";
    let now_utc = "2026-12-20T10:00:00Z";

    storage
        .create_session(&StoredSession {
            id: recent_session_id,
            consent_id: consent.id,
            state: SessionState::Off,
            started_at: recent_start.to_owned(),
            ended_at: Some("2026-12-20T09:30:00Z".to_owned()),
            planned_ms: 1_800_000,
            last_heartbeat_ms: 5_000,
            stop_reason: Some(StopReason::UserStopped),
        })
        .expect("recent session");
    storage
        .create_session(&StoredSession {
            id: old_session_id,
            consent_id: consent.id,
            state: SessionState::Off,
            started_at: old_start.to_owned(),
            ended_at: Some("2026-12-10T10:30:00Z".to_owned()),
            planned_ms: 1_800_000,
            last_heartbeat_ms: 5_000,
            stop_reason: Some(StopReason::UserStopped),
        })
        .expect("old session");

    let iv_recent = Uuid::new_v4();
    let iv_old = Uuid::new_v4();
    storage
        .insert_intervals(&[
            ActivityInterval {
                id: iv_recent,
                session_id: recent_session_id,
                app_id: Some(explorer.id),
                start_ms: 0,
                end_ms: 5_000,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            },
            ActivityInterval {
                id: iv_old,
                session_id: old_session_id,
                app_id: Some(explorer.id),
                start_ms: 0,
                end_ms: 5_000,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            },
        ])
        .expect("insert explorer intervals");
    storage
        .rebuild_session_aggregates(recent_session_id)
        .expect("agg recent");
    storage
        .rebuild_session_aggregates(old_session_id)
        .expect("agg old");

    let rule_id = Uuid::new_v4().as_hyphenated().to_string();
    let opp_recent = Uuid::new_v4().as_hyphenated().to_string();
    let opp_old = Uuid::new_v4().as_hyphenated().to_string();
    {
        let raw = Connection::open(&db_path).expect("raw conn");
        raw.execute(
            "INSERT INTO rule_versions (id, rule_key, version, parameters_json, enabled)
             VALUES (?1, 'r2_rule', 1, '{}', 1)",
            [&rule_id],
        )
        .expect("rule");
        for (opp_id, sid, iv, ts) in [
            (
                &opp_recent,
                recent_session_id.as_hyphenated().to_string(),
                iv_recent,
                recent_start,
            ),
            (
                &opp_old,
                old_session_id.as_hyphenated().to_string(),
                iv_old,
                old_start,
            ),
        ] {
            raw.execute(
                "INSERT INTO opportunities (id, rule_version_id, session_id, kind, hypothesis, confidence, status, created_at)
                 VALUES (?1, ?2, ?3, 'k', 'explorer only', 'confirmed', 'measured', ?4)",
                rusqlite::params![opp_id, &rule_id, &sid, ts],
            )
            .expect("opp");
            raw.execute(
                "INSERT INTO opportunity_evidence (id, opportunity_id, observation_kind, interval_ids_json, count, coverage_bps, bounded_range)
                 VALUES (?1, ?2, 'focus', ?3, 1, 10000, '0..5000')",
                rusqlite::params![
                    Uuid::new_v4().as_hyphenated().to_string(),
                    opp_id,
                    format!("[\"{}\"]", iv.as_hyphenated())
                ],
            )
            .expect("evidence");
            raw.execute(
                "INSERT INTO feedback (opportunity_id, verdict, note, updated_at)
                 VALUES (?1, 'useful', 'nota do explorer', ?2)",
                rusqlite::params![opp_id, ts],
            )
            .expect("feedback");
        }
    }

    // Retenção Days30 apaga intervalos da sessão de 10 dias, mas preserva agregados só de `explorer`.
    storage
        .apply_retention(RetentionPolicy::Days30, now_utc, None)
        .expect("retention 30d");

    // Excluir `editor` (autorizado mas nunca usado) NÃO pode apagar nenhuma oportunidade/nota de `explorer`.
    let del = storage
        .delete(DeleteScope::App { app_id: editor.id }, true)
        .expect("delete unused editor");
    assert_eq!(del.deleted_opportunities, 0);

    {
        let raw = Connection::open(&db_path).expect("raw conn");
        let opp_cnt: i64 = raw
            .query_row("SELECT COUNT(*) FROM opportunities", [], |r| r.get(0))
            .expect("opp cnt");
        let ev_cnt: i64 = raw
            .query_row("SELECT COUNT(*) FROM opportunity_evidence", [], |r| {
                r.get(0)
            })
            .expect("ev cnt");
        let fb_cnt: i64 = raw
            .query_row("SELECT COUNT(*) FROM feedback", [], |r| r.get(0))
            .expect("fb cnt");
        assert_eq!(opp_cnt, 2);
        assert_eq!(ev_cnt, 2);
        assert_eq!(fb_cnt, 2);
    }
}

#[test]
fn migration_v2_upgrades_existing_v1_database_idempotently() {
    let guard = TempDirGuard(temp_dir("v1-upgrade"));
    let db_path = guard.0.join("second_sight.db");

    // Cria um banco v1 legado manualmente (apenas 0001_initial_schema.sql).
    {
        let raw = Connection::open(&db_path).expect("criar banco v1");
        raw.execute_batch(
            "CREATE TABLE schema_migrations (
                 version    INTEGER PRIMARY KEY,
                 applied_at TEXT NOT NULL
             );",
        )
        .expect("criar schema_migrations");
        raw.execute_batch(INITIAL_SCHEMA_SQL).expect("aplicar v1");
        raw.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (1, '2026-01-01T00:00:00Z')",
            [],
        )
        .expect("registrar v1");
    }

    // Abrir via Storage::open deve aplicar v2 automaticamente e passar nas verificações.
    {
        let storage = Storage::open(&db_path).expect("abrir e migrar v1 -> v2");
        assert!(storage.integrity_check().expect("integrity check"));
    }

    // Reabertura deve ser idempotente.
    {
        let _storage = Storage::open(&db_path).expect("reabrir banco migrado");
    }

    let raw = Connection::open(&db_path).expect("abrir conexão crua");
    let versions: Vec<i64> = {
        let mut stmt = raw
            .prepare("SELECT version FROM schema_migrations ORDER BY version ASC")
            .expect("prepare");
        stmt.query_map([], |r| r.get(0))
            .expect("query")
            .map(|r| r.expect("row"))
            .collect()
    };
    let expected_versions: Vec<i64> =
        (1..=second_sight_storage::migrations::CURRENT_SCHEMA_VERSION).collect();
    assert_eq!(versions, expected_versions);

    let has_index: bool = raw
        .query_row(
            "SELECT EXISTS(
                 SELECT 1 FROM sqlite_master
                 WHERE type = 'index' AND name = 'idx_activity_session_start_end'
             )",
            [],
            |r| r.get(0),
        )
        .expect("verificar índice composto");
    assert!(
        has_index,
        "migração v2 deve criar o índice idx_activity_session_start_end"
    );
}

#[test]
fn overlap_triggers_enforce_boundaries_on_insert_and_update() {
    let guard = TempDirGuard(temp_dir("overlap-boundaries"));
    let db_path = guard.0.join("second_sight.db");
    let storage = Storage::open(&db_path).expect("abrir banco");

    let editor = make_profile("editor.exe", "Editor");
    storage.upsert_app_profile(&editor).expect("upsert editor");
    let consent = make_consent(&[editor.id]);
    storage
        .insert_consent_record(&consent)
        .expect("insert consent");

    let session_a = make_session(consent.id, current_utc_iso());
    let session_b = make_session(consent.id, current_utc_iso());
    storage
        .create_session(&session_a)
        .expect("create session_a");
    storage
        .create_session(&session_b)
        .expect("create session_b");

    let iv_1 = ActivityInterval {
        id: Uuid::new_v4(),
        session_id: session_a.id,
        app_id: Some(editor.id),
        start_ms: 100,
        end_ms: 200,
        state: ActivityState::Active,
        quality: ObservationQuality::Observed,
    };
    let iv_2 = ActivityInterval {
        id: Uuid::new_v4(),
        session_id: session_a.id,
        app_id: Some(editor.id),
        start_ms: 300,
        end_ms: 400,
        state: ActivityState::Active,
        quality: ObservationQuality::Observed,
    };
    storage
        .insert_intervals(&[iv_1.clone(), iv_2.clone()])
        .expect("inserir intervalos base");

    let raw = Connection::open(&db_path).expect("conexão crua");
    let sid_a = session_a.id.as_hyphenated().to_string();
    let sid_b = session_b.id.as_hyphenated().to_string();
    let app_id = editor.id.as_hyphenated();

    let assert_overlapping_insert = |start_ms: i64, end_ms: i64, label: &str| {
        let err = raw
            .execute(
                "INSERT INTO activity_intervals (id, session_id, app_id, start_ms, end_ms, state, quality)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'active', 'observed')",
                rusqlite::params![
                    Uuid::new_v4().as_hyphenated().to_string(),
                    &sid_a,
                    &app_id,
                    start_ms,
                    end_ms,
                ],
            )
            .expect_err(&format!("insert sobreposto deve falhar: {label}"));
        let msg = err.to_string();
        assert!(
            msg.contains("overlapping_interval"),
            "esperado 'overlapping_interval' em {label}, obtido: {msg}"
        );
    };

    // Casos de sobreposição em INSERT: leading, trailing, interior, enclosing, duplicata e bordas de lacuna.
    assert_overlapping_insert(50, 150, "leading");
    assert_overlapping_insert(150, 250, "trailing");
    assert_overlapping_insert(120, 180, "interior");
    assert_overlapping_insert(50, 250, "enclosing");
    assert_overlapping_insert(100, 200, "exact duplicate");
    assert_overlapping_insert(199, 300, "gap boundary -1ms left");
    assert_overlapping_insert(200, 301, "gap boundary +1ms right");
    assert_overlapping_insert(50, 450, "spanning multiple intervals");

    // Mesma faixa em outra sessão deve ser permitida.
    let iv_other_session = ActivityInterval {
        id: Uuid::new_v4(),
        session_id: session_b.id,
        app_id: Some(editor.id),
        start_ms: 100,
        end_ms: 200,
        state: ActivityState::Active,
        quality: ObservationQuality::Observed,
    };
    storage
        .insert_intervals(&[iv_other_session])
        .expect("mesma faixa em outra sessão deve ser aceita");

    // Casos limítrofes não sobrepostos em INSERT: antes, lacuna exata e depois.
    let iv_before = ActivityInterval {
        id: Uuid::new_v4(),
        session_id: session_a.id,
        app_id: Some(editor.id),
        start_ms: 0,
        end_ms: 100,
        state: ActivityState::Active,
        quality: ObservationQuality::Observed,
    };
    let iv_gap = ActivityInterval {
        id: Uuid::new_v4(),
        session_id: session_a.id,
        app_id: Some(editor.id),
        start_ms: 200,
        end_ms: 300,
        state: ActivityState::Active,
        quality: ObservationQuality::Observed,
    };
    let iv_after = ActivityInterval {
        id: Uuid::new_v4(),
        session_id: session_a.id,
        app_id: Some(editor.id),
        start_ms: 400,
        end_ms: 500,
        state: ActivityState::Active,
        quality: ObservationQuality::Observed,
    };
    storage
        .insert_intervals(&[iv_before, iv_gap.clone(), iv_after])
        .expect("bordas adjacentes sem sobreposição devem ser aceitas");

    let listed = storage.list_intervals(session_a.id).expect("list");
    let ranges: Vec<(u64, u64)> = listed.iter().map(|iv| (iv.start_ms, iv.end_ms)).collect();
    assert_eq!(
        ranges,
        vec![(0, 100), (100, 200), (200, 300), (300, 400), (400, 500)]
    );

    // Casos de UPDATE: encolher e expandir o próprio intervalo sem conflitar consigo mesmo (id <> NEW.id).
    let gap_id = iv_gap.id.as_hyphenated().to_string();
    raw.execute(
        "UPDATE activity_intervals SET start_ms = 220, end_ms = 280 WHERE id = ?1",
        [&gap_id],
    )
    .expect("encolher próprio intervalo deve ser permitido");
    raw.execute(
        "UPDATE activity_intervals SET start_ms = 200, end_ms = 300 WHERE id = ?1",
        [&gap_id],
    )
    .expect("expandir próprio intervalo até as bordas livres deve ser permitido");

    let assert_overlapping_update = |target_sid: &str, start_ms: i64, end_ms: i64, label: &str| {
        let err = raw
            .execute(
                "UPDATE activity_intervals SET session_id = ?1, start_ms = ?2, end_ms = ?3 WHERE id = ?4",
                rusqlite::params![target_sid, start_ms, end_ms, &gap_id],
            )
            .expect_err(&format!("update sobreposto deve falhar: {label}"));
        let msg = err.to_string();
        assert!(
            msg.contains("overlapping_interval"),
            "esperado 'overlapping_interval' em update ({label}), obtido: {msg}"
        );
    };

    assert_overlapping_update(&sid_a, 199, 250, "leading overlap into iv_1");
    assert_overlapping_update(&sid_a, 250, 301, "trailing overlap into iv_2");
    assert_overlapping_update(&sid_a, 120, 180, "interior overlap inside iv_1");
    assert_overlapping_update(&sid_a, 50, 450, "enclosing multiple intervals");
    assert_overlapping_update(&sid_b, 150, 250, "cross-session overlap into session_b");

    // Mover o intervalo para faixa livre em session_b deve funcionar.
    raw.execute(
        "UPDATE activity_intervals SET session_id = ?1, start_ms = 200, end_ms = 300 WHERE id = ?2",
        rusqlite::params![&sid_b, &gap_id],
    )
    .expect("mover para faixa livre em outra sessão deve ser permitido");
}

#[test]
fn activity_intervals_queries_use_composite_index_without_temp_btree() {
    let guard = TempDirGuard(temp_dir("query-plan"));
    let db_path = guard.0.join("second_sight.db");
    let _storage = Storage::open(&db_path).expect("abrir banco");

    let raw = Connection::open(&db_path).expect("conexão crua");

    let explain = |sql: &str| -> Vec<String> {
        let mut stmt = raw
            .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
            .expect("prepare explain");
        stmt.query_map([], |r| r.get::<_, String>(3))
            .expect("query explain")
            .map(|r| r.expect("row"))
            .collect()
    };

    // 1. Storage::list_intervals não deve usar TEMP B-TREE para ORDER BY.
    let list_plan = explain(
        "SELECT id, session_id, app_id, start_ms, end_ms, state, quality
         FROM activity_intervals
         WHERE session_id = 's1'
         ORDER BY start_ms ASC",
    );
    let list_joined = list_plan.join(" | ");
    assert!(
        list_joined.contains("idx_activity_session_start_end"),
        "list_intervals deve usar idx_activity_session_start_end, plano: {list_joined}"
    );
    assert!(
        !list_joined.to_ascii_uppercase().contains("TEMP B-TREE"),
        "list_intervals não deve usar TEMP B-TREE, plano: {list_joined}"
    );

    // 2. Subquery do trigger de INSERT deve usar COVERING INDEX sem TEMP B-TREE.
    let insert_trigger_plan = explain(
        "SELECT end_ms
         FROM activity_intervals
         WHERE session_id = 's1'
           AND start_ms < 200
         ORDER BY start_ms DESC
         LIMIT 1",
    );
    let insert_joined = insert_trigger_plan.join(" | ");
    assert!(
        insert_joined.contains("COVERING INDEX idx_activity_session_start_end"),
        "trigger de INSERT deve usar COVERING INDEX idx_activity_session_start_end, plano: {insert_joined}"
    );
    assert!(
        !insert_joined.to_ascii_uppercase().contains("TEMP B-TREE"),
        "trigger de INSERT não deve usar TEMP B-TREE, plano: {insert_joined}"
    );

    // 3. Subquery do trigger de UPDATE deve usar idx_activity_session_start_end sem TEMP B-TREE.
    let update_trigger_plan = explain(
        "SELECT end_ms
         FROM activity_intervals
         WHERE session_id = 's1'
           AND id <> 'iv-1'
           AND start_ms < 200
         ORDER BY start_ms DESC
         LIMIT 1",
    );
    let update_joined = update_trigger_plan.join(" | ");
    assert!(
        update_joined.contains("idx_activity_session_start_end"),
        "trigger de UPDATE deve usar idx_activity_session_start_end, plano: {update_joined}"
    );
    assert!(
        !update_joined.to_ascii_uppercase().contains("TEMP B-TREE"),
        "trigger de UPDATE não deve usar TEMP B-TREE, plano: {update_joined}"
    );
}

fn create_v1_backup_fixture(path: &Path) -> (Uuid, Uuid) {
    let conn = Connection::open(path).expect("criar banco v1");
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         CREATE TABLE schema_migrations (
             version    INTEGER PRIMARY KEY,
             applied_at TEXT NOT NULL
         );",
    )
    .expect("setup schema_migrations");
    conn.execute_batch(INITIAL_SCHEMA_SQL)
        .expect("aplicar schema v1");
    conn.execute(
        "INSERT INTO schema_migrations (version, applied_at) VALUES (1, ?1)",
        [current_utc_iso()],
    )
    .expect("registrar v1");

    let profile = make_profile("editor.exe", "Editor");
    conn.execute(
        "INSERT INTO app_profiles (id, app_key, label, consent_scope, enabled, created_at)
         VALUES (?1, ?2, ?3, 'METADATA', 1, ?4)",
        rusqlite::params![
            profile.id.as_hyphenated(),
            profile.app_key,
            profile.label,
            profile.created_at,
        ],
    )
    .expect("inserir profile v1");

    let consent = make_consent(&[profile.id]);
    conn.execute(
        "INSERT INTO consent_records (id, scope_version, mode, approved_at, expires_at, revoked_at, policy_version)
         VALUES (?1, 1, 'METADATA', ?2, ?3, NULL, ?4)",
        rusqlite::params![
            consent.id.as_hyphenated().to_string(),
            consent.approved_at,
            consent.expires_at,
            consent.policy_version,
        ],
    )
    .expect("inserir consent v1");

    let session = make_session(consent.id, current_utc_iso());
    conn.execute(
        "INSERT INTO sessions (id, consent_id, state, started_at, ended_at, planned_ms, last_heartbeat_ms, stop_reason)
         VALUES (?1, ?2, 'OFF', ?3, NULL, 900000, 10000, NULL)",
        rusqlite::params![
            session.id.as_hyphenated().to_string(),
            consent.id.as_hyphenated().to_string(),
            session.started_at,
        ],
    )
    .expect("inserir session v1");

    let iv_id = Uuid::new_v4();
    conn.execute(
        "INSERT INTO activity_intervals (id, session_id, app_id, start_ms, end_ms, state, quality)
         VALUES (?1, ?2, ?3, 0, 10000, 'active', 'observed')",
        rusqlite::params![
            iv_id.as_hyphenated().to_string(),
            session.id.as_hyphenated().to_string(),
            profile.id.as_hyphenated(),
        ],
    )
    .expect("inserir interval v1");

    conn.execute(
        "INSERT INTO settings (key, typed_value, updated_at) VALUES ('idle_threshold_ms', '180000', ?1)",
        [current_utc_iso()],
    )
    .expect("inserir setting v1");

    (session.id, iv_id)
}

#[test]
fn restore_from_valid_v1_backup_migrates_in_memory_and_preserves_source_file() {
    let guard = TempDirGuard(temp_dir("v1-restore"));
    let v1_path = guard.0.join("backup_v1.db");
    let dst_path = guard.0.join("restored.db");

    let (session_id, iv_id) = create_v1_backup_fixture(&v1_path);
    let before_bytes = fs::read(&v1_path).expect("ler bytes originais v1");

    let dst = Storage::open(&dst_path).expect("abrir destino");
    dst.restore_from(&v1_path)
        .expect("restauração de backup v1 legítimo deve suceder");

    // Arquivo de backup original permanece intocado e sem sidecars WAL/SHM.
    let after_bytes = fs::read(&v1_path).expect("ler bytes após restore");
    assert_eq!(
        before_bytes, after_bytes,
        "backup v1 em disco não pode ser modificado durante restore"
    );
    assert!(
        !PathBuf::from(format!("{}-wal", v1_path.display())).exists(),
        "restore read-only não deve criar arquivo -wal ao lado do backup"
    );
    assert!(
        !PathBuf::from(format!("{}-shm", v1_path.display())).exists(),
        "restore read-only não deve criar arquivo -shm ao lado do backup"
    );

    // Dados preservados no destino.
    assert_eq!(
        dst.get_setting("idle_threshold_ms")
            .expect("get idle_threshold_ms"),
        Some("180000".to_owned())
    );
    let restored_intervals = dst
        .list_intervals(session_id)
        .expect("listar intervalos restaurados");
    assert_eq!(restored_intervals.len(), 1);
    assert_eq!(restored_intervals[0].id, iv_id);
    assert_eq!(restored_intervals[0].start_ms, 0);
    assert_eq!(restored_intervals[0].end_ms, 10_000);

    // Destino atualizado para schema v2 com índice composto e triggers v2.
    drop(dst);
    let raw_dst = Connection::open(&dst_path).expect("abrir destino cru");
    let max_version: i64 = raw_dst
        .query_row("SELECT MAX(version) FROM schema_migrations", [], |r| {
            r.get(0)
        })
        .expect("ler max version");
    assert_eq!(max_version, CURRENT_SCHEMA_VERSION);

    let has_composite_index: bool = raw_dst
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'index' AND name = 'idx_activity_session_start_end')",
            [],
            |r| r.get(0),
        )
        .expect("checar índice composto");
    assert!(
        has_composite_index,
        "backup v1 restaurado deve receber índice composto v2"
    );
    second_sight_storage::verify_required_triggers(&raw_dst)
        .expect("destino deve possuir triggers v2 válidos");
}

#[test]
fn restore_from_v1_backup_rejects_missing_or_tampered_trigger() {
    let guard = TempDirGuard(temp_dir("v1-tampered"));
    let missing_trigger_path = guard.0.join("v1_missing_trigger.db");
    let tampered_trigger_path = guard.0.join("v1_tampered_trigger.db");

    create_v1_backup_fixture(&missing_trigger_path);
    {
        let conn = Connection::open(&missing_trigger_path).expect("abrir v1");
        conn.execute_batch("DROP TRIGGER trg_activity_intervals_no_overlap_insert;")
            .expect("remover trigger v1");
    }

    create_v1_backup_fixture(&tampered_trigger_path);
    {
        let conn = Connection::open(&tampered_trigger_path).expect("abrir v1 adulterado");
        conn.execute_batch(
            "DROP TRIGGER trg_activity_intervals_no_overlap_insert;
             CREATE TRIGGER trg_activity_intervals_no_overlap_insert
             BEFORE INSERT ON activity_intervals
             BEGIN
                 SELECT 1;
             END;",
        )
        .expect("adulterar trigger v1");
    }

    let dst = Storage::open_in_memory().expect("abrir destino em memória");
    let err_missing = dst
        .restore_from(&missing_trigger_path)
        .expect_err("backup v1 sem trigger obrigatório deve ser rejeitado");
    assert_eq!(err_missing.code, ErrorCode::PolicyUnavailable);

    let err_tampered = dst
        .restore_from(&tampered_trigger_path)
        .expect_err("backup v1 com trigger adulterado deve ser rejeitado");
    assert_eq!(err_tampered.code, ErrorCode::PolicyUnavailable);
}

#[test]
fn sql_overview_helpers_return_exact_counts_missing_aggregates_and_recent_audit() {
    let storage = Storage::open_in_memory().expect("mem db");
    let p_a = make_profile("editor.exe", "Editor");
    storage.upsert_app_profile(&p_a).expect("p_a");
    let consent = make_consent(&[p_a.id]);
    storage.insert_consent_record(&consent).expect("consent");

    let s1 = make_session(consent.id, current_utc_iso());
    let s2 = make_session(consent.id, current_utc_iso());
    storage.create_session(&s1).expect("s1");
    storage.create_session(&s2).expect("s2");

    storage
        .insert_intervals(&[
            ActivityInterval {
                id: Uuid::new_v4(),
                session_id: s1.id,
                app_id: Some(p_a.id),
                start_ms: 0,
                end_ms: 5_000,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            },
            ActivityInterval {
                id: Uuid::new_v4(),
                session_id: s2.id,
                app_id: Some(p_a.id),
                start_ms: 0,
                end_ms: 4_000,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            },
        ])
        .expect("intervals");

    // Apenas s1 tem agregados reconstruídos; s2 deve aparecer em missing_aggregates.
    storage.rebuild_session_aggregates(s1.id).expect("agg s1");
    let missing = storage
        .list_sessions_missing_aggregates()
        .expect("missing aggs");
    assert_eq!(missing, vec![s2.id]);

    let (iv_count, agg_count) = storage
        .count_activity_intervals_and_aggregates()
        .expect("counts before backfill");
    assert_eq!(iv_count, 2);
    assert_eq!(agg_count, 1);

    // Após backfill de s2, nenhuma sessão fica pendente e contagem sobe para 2.
    storage.rebuild_session_aggregates(s2.id).expect("agg s2");
    assert!(storage
        .list_sessions_missing_aggregates()
        .expect("missing after backfill")
        .is_empty());
    let (iv_count_after, agg_count_after) = storage
        .count_activity_intervals_and_aggregates()
        .expect("counts after backfill");
    assert_eq!(iv_count_after, 2);
    assert_eq!(agg_count_after, 2);

    // Auditoria limitada respeita limite pedido.
    for i in 0..30 {
        storage
            .append_privacy_audit(&format!("action_{i}"), "ok", POLICY_VERSION)
            .expect("audit");
    }
    let recent_25 = storage.list_privacy_audit_recent(25).expect("recent 25");
    assert_eq!(recent_25.len(), 25);
    assert!(storage
        .list_privacy_audit_recent(0)
        .expect("recent 0")
        .is_empty());
}

fn explain_query_plan_lines(conn: &Connection, sql: &str) -> Vec<String> {
    let explain_sql = format!("EXPLAIN QUERY PLAN {sql}");
    let mut stmt = conn.prepare(&explain_sql).expect("prepare EXPLAIN");
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(3))
        .expect("query EXPLAIN");
    rows.collect::<Result<Vec<_>, _>>()
        .expect("collect EXPLAIN")
}

#[test]
fn missing_aggregates_drives_from_sessions_excludes_empty_and_audit_uses_timestamp_index() {
    let guard = TempDirGuard(temp_dir("v3-query-plans"));
    let db_path = guard.0.join("second_sight.db");
    let storage = Storage::open(&db_path).expect("abrir db");

    let p_a = make_profile("editor.exe", "Editor");
    storage.upsert_app_profile(&p_a).expect("p_a");
    let consent = make_consent(&[p_a.id]);
    storage.insert_consent_record(&consent).expect("consent");

    let s_aggregated = make_session(consent.id, current_utc_iso());
    let s_missing = make_session(consent.id, current_utc_iso());
    let s_empty = make_session(consent.id, current_utc_iso());
    storage.create_session(&s_aggregated).expect("s_aggregated");
    storage.create_session(&s_missing).expect("s_missing");
    storage.create_session(&s_empty).expect("s_empty");

    storage
        .insert_intervals(&[
            ActivityInterval {
                id: Uuid::new_v4(),
                session_id: s_aggregated.id,
                app_id: Some(p_a.id),
                start_ms: 0,
                end_ms: 5_000,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            },
            ActivityInterval {
                id: Uuid::new_v4(),
                session_id: s_missing.id,
                app_id: Some(p_a.id),
                start_ms: 0,
                end_ms: 4_000,
                state: ActivityState::Active,
                quality: ObservationQuality::Observed,
            },
        ])
        .expect("intervals");
    storage
        .rebuild_session_aggregates(s_aggregated.id)
        .expect("agg s_aggregated");

    // Sessão vazia (0 intervalos) e sessão já agregada não devem aparecer.
    let missing = storage
        .list_sessions_missing_aggregates()
        .expect("list_sessions_missing_aggregates");
    assert_eq!(missing, vec![s_missing.id]);

    for i in 0..10 {
        storage
            .append_privacy_audit(&format!("plan_check_{i}"), "ok", POLICY_VERSION)
            .expect("audit");
    }

    drop(storage);

    let raw = Connection::open(&db_path).expect("abrir conexão crua");
    let missing_plan = explain_query_plan_lines(
        &raw,
        "SELECT s.id
         FROM sessions s
         WHERE NOT EXISTS (
             SELECT 1
             FROM session_aggregates sa
             WHERE sa.session_id = s.id
         )
         AND EXISTS (
             SELECT 1
             FROM activity_intervals ai
             WHERE ai.session_id = s.id
         )",
    );
    let missing_plan_joined = missing_plan.join("\n").to_ascii_uppercase();
    assert!(
        missing_plan_joined.contains("SCAN S USING COVERING INDEX")
            || missing_plan_joined.contains("SCAN S"),
        "list_sessions_missing_aggregates deve dirigir a busca a partir de sessions: {missing_plan_joined}"
    );
    assert!(
        !missing_plan_joined.contains("SCAN ACTIVITY_INTERVALS")
            && !missing_plan_joined.contains("SCAN AI"),
        "list_sessions_missing_aggregates não deve fazer scan em activity_intervals: {missing_plan_joined}"
    );

    let audit_plan = explain_query_plan_lines(
        &raw,
        "SELECT id, action, result, timestamp, policy_version
         FROM privacy_audit
         ORDER BY timestamp DESC
         LIMIT 25",
    );
    let audit_plan_joined = audit_plan.join("\n").to_ascii_uppercase();
    assert!(
        audit_plan_joined.contains("IDX_PRIVACY_AUDIT_TIMESTAMP"),
        "list_privacy_audit_recent deve usar idx_privacy_audit_timestamp: {audit_plan_joined}"
    );
    assert!(
        !audit_plan_joined.contains("USE TEMP B-TREE FOR ORDER BY"),
        "list_privacy_audit_recent não deve usar TEMP B-TREE para ORDER BY: {audit_plan_joined}"
    );
}

#[test]
fn restore_from_valid_v2_backup_upgrades_to_v3_with_privacy_audit_index() {
    let guard = TempDirGuard(temp_dir("v2-restore"));
    let v2_path = guard.0.join("backup_v2.db");
    let dst_path = guard.0.join("restored_v3.db");

    let (session_id, iv_id) = create_v1_backup_fixture(&v2_path);
    {
        let conn = Connection::open(&v2_path).expect("abrir v1 para elevar a v2");
        conn.execute_batch(
            second_sight_storage::migrations::ACTIVITY_INTERVALS_INDEX_MIGRATION_SQL,
        )
        .expect("aplicar v2");
        conn.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (2, ?1)",
            [current_utc_iso()],
        )
        .expect("registrar schema v2");
    }

    let before_bytes = fs::read(&v2_path).expect("ler bytes originais v2");
    let dst = Storage::open(&dst_path).expect("abrir destino v3");
    dst.restore_from(&v2_path)
        .expect("restauração de backup v2 legítimo deve migrar para v3");

    assert_eq!(
        before_bytes,
        fs::read(&v2_path).expect("ler bytes v2 pós-restore"),
        "backup v2 em disco não pode ser modificado durante restore"
    );
    let restored_intervals = dst
        .list_intervals(session_id)
        .expect("listar intervalos restaurados de v2");
    assert_eq!(restored_intervals.len(), 1);
    assert_eq!(restored_intervals[0].id, iv_id);
    drop(dst);

    let raw_dst = Connection::open(&dst_path).expect("abrir destino cru v3");
    let max_version: i64 = raw_dst
        .query_row("SELECT MAX(version) FROM schema_migrations", [], |r| {
            r.get(0)
        })
        .expect("ler max version");
    assert_eq!(max_version, CURRENT_SCHEMA_VERSION);
    assert_eq!(CURRENT_SCHEMA_VERSION, 3);

    let has_audit_index: bool = raw_dst
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'index' AND name = 'idx_privacy_audit_timestamp')",
            [],
            |r| r.get(0),
        )
        .expect("checar índice idx_privacy_audit_timestamp");
    assert!(
        has_audit_index,
        "backup v2 restaurado deve receber índice v3 idx_privacy_audit_timestamp"
    );
}
