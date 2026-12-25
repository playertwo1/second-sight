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
    SessionIntervalizer, Storage, StoredSession, DELETION_LIMITATIONS_NOTICE, DOMAIN_TABLES,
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

    // Verifica que apenas a migração v1 está aplicada (sem duplicar na reabertura).
    let mig_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM schema_migrations", [], |r| r.get(0))
        .expect("contar migrações");
    assert_eq!(mig_count, 1);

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
    let recovered = storage
        .recover_open_session(session.id, 7_000)
        .expect("recover");
    assert_eq!(recovered.state, SessionState::Off);
    assert_eq!(recovered.stop_reason, Some(StopReason::CrashRecovered));
    assert_eq!(recovered.last_heartbeat_ms, 7_000);
    assert!(recovered.ended_at.is_some());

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
    storage
        .wal_checkpoint_truncate()
        .expect("wal_checkpoint_truncate");
    drop(storage);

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
