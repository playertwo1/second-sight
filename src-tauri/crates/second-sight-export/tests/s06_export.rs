use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use second_sight_core::{
    sha256_hex, ErrorCode, ExportFormat, ExportSelection, ExportService, FakeClock, OpaqueAppId,
};
use second_sight_export::{
    render_payload, validate_destination, ExportDataStore, ExportRecord, ExportablePlan,
    ExportableSession, LocalExportService, DEFAULT_EXPORT_PREVIEW_TTL_MS,
};
use synthetic_fixture::apps::blocked_apps;
use synthetic_fixture::canaries::{canaries_found_in, ALL_CANARIES};
use uuid::Uuid;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("second-sight-s06-{name}-{}", Uuid::new_v4()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn clean_store() -> (ExportDataStore, Uuid, Uuid) {
    let mut store = ExportDataStore::new();
    let session_id = Uuid::new_v4();
    let plan_id = Uuid::new_v4();

    store.add_session_with_raw_apps(
        ExportableSession {
            session_id,
            started_at: "2026-12-25T08:00:00Z".to_owned(),
            ended_at: "2026-12-25T08:30:00Z".to_owned(),
            active_ms: 1_500_000,
            idle_ms: 180_000,
            unobserved_ms: 120_000,
            transitions: 4,
            app_ids: vec![
                OpaqueAppId::from_normalized_key("editor"),
                OpaqueAppId::from_normalized_key("explorer"),
            ],
            optional_note: Some("Sessão sintética limpa".to_owned()),
        },
        vec!["editor.exe".to_owned(), "explorer.exe".to_owned()],
    );

    store.add_plan(ExportablePlan {
        plan_id,
        task_id: Uuid::new_v4(),
        title: "Plano revisável de estudo".to_owned(),
        plan_markdown: "## Objetivo\nPraticar atalhos verificados.\n".to_owned(),
        risk: "low".to_owned(),
        status: "draft".to_owned(),
        created_at: "2026-12-25T08:35:00Z".to_owned(),
    });

    (store, session_id, plan_id)
}

#[test]
fn ac16_export_preview_and_confirm_exact_sha256_for_md_json_and_csv() {
    let dir = temp_dir("formats");
    let (store, _session_id, _plan_id) = clean_store();
    let service = LocalExportService::new(store);
    let blocked = blocked_apps();

    let selection = ExportSelection::ReportRange {
        from_utc: "2026-12-25T00:00:00Z".to_owned(),
        to_utc: "2026-12-25T23:59:59Z".to_owned(),
    };

    for (format, ext) in [
        (ExportFormat::Markdown, "md"),
        (ExportFormat::Json, "json"),
        (ExportFormat::Csv, "csv"),
    ] {
        let dest = dir.join(format!("report.{ext}"));
        let preview = service
            .preview(selection.clone(), format, dest.to_str().unwrap())
            .unwrap();
        assert_eq!(preview.record_count, 2);
        assert_eq!(
            preview.payload_hash_sha256,
            sha256_hex(preview.payload_minimal.as_bytes())
        );
        assert!(canaries_found_in(&preview.payload_minimal).is_empty());
        for app in &blocked {
            assert!(
                !preview.payload_minimal.contains(app.process_name),
                "app bloqueado vazou em {ext}: {}",
                app.process_name
            );
        }

        let req_id = Uuid::new_v4();
        let receipt = service.confirm(preview.preview_id, req_id).unwrap();
        assert_eq!(receipt.payload_hash_sha256, preview.payload_hash_sha256);
        assert_eq!(receipt.status, "exported");
        assert_ne!(receipt.exported_at, "1970-01-01T00:00:00Z");
        let year: u32 = receipt.exported_at[..4].parse().unwrap();
        assert!(
            year >= 2026,
            "ano esperado >= 2026: {}",
            receipt.exported_at
        );

        let written = fs::read(&dest).unwrap();
        assert_eq!(written, preview.payload_minimal.as_bytes());
        assert_eq!(sha256_hex(&written), preview.payload_hash_sha256);

        // Idempotente para o mesmo (preview_id, request_id).
        let replay = service.confirm(preview.preview_id, req_id).unwrap();
        assert_eq!(replay.export_id, receipt.export_id);

        // Reuso com request_id diferente é bloqueado.
        let reused_err = service
            .confirm(preview.preview_id, Uuid::new_v4())
            .unwrap_err();
        assert_eq!(reused_err.code, ErrorCode::ConsentRequired);
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ac16_export_blocked_without_valid_preview_or_when_expired() {
    let dir = temp_dir("guardrails");
    let (store, session_id, _) = clean_store();
    let clock = Arc::new(FakeClock::new(1_000));
    let service =
        LocalExportService::with_clock(store, clock.clone(), DEFAULT_EXPORT_PREVIEW_TTL_MS);

    // Sem preview_id válido => bloqueado.
    let err = service.confirm(Uuid::new_v4(), Uuid::new_v4()).unwrap_err();
    assert_eq!(err.code, ErrorCode::ConsentRequired);

    // Preview expirado => bloqueado.
    let dest = dir.join("expirado.json");
    let preview = service
        .preview(
            ExportSelection::Sessions(vec![session_id]),
            ExportFormat::Json,
            dest.to_str().unwrap(),
        )
        .unwrap();
    clock.advance_ms(DEFAULT_EXPORT_PREVIEW_TTL_MS + 1);
    let expired_err = service
        .confirm(preview.preview_id, Uuid::new_v4())
        .unwrap_err();
    assert_eq!(expired_err.code, ErrorCode::SessionExpired);
    assert!(!dest.exists());

    // Sobrescrita recusada.
    let existing = dir.join("ja-existe.md");
    fs::write(&existing, "conteudo").unwrap();
    let overwrite_err = service
        .preview(
            ExportSelection::Sessions(vec![session_id]),
            ExportFormat::Markdown,
            existing.to_str().unwrap(),
        )
        .unwrap_err();
    assert_eq!(overwrite_err.code, ErrorCode::InvalidInput);

    // Extensão incompatível recusada.
    let wrong_ext = dir.join("relatorio.txt");
    let ext_err = service
        .preview(
            ExportSelection::Sessions(vec![session_id]),
            ExportFormat::Csv,
            wrong_ext.to_str().unwrap(),
        )
        .unwrap_err();
    assert_eq!(ext_err.code, ErrorCode::InvalidInput);

    // Path traversal recusado.
    let traversal = dir.join("..").join("escape.md");
    let trav_err = service
        .preview(
            ExportSelection::Sessions(vec![session_id]),
            ExportFormat::Markdown,
            traversal.to_str().unwrap(),
        )
        .unwrap_err();
    assert_eq!(trav_err.code, ErrorCode::InvalidInput);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ac16_export_rejects_canaries_blocked_apps_and_visual_context() {
    let dir = temp_dir("privacy");

    // 1. Canários em nota voluntária são rejeitados.
    for canary in ALL_CANARIES {
        let mut store = ExportDataStore::new();
        let session_id = Uuid::new_v4();
        store.add_session(ExportableSession {
            session_id,
            started_at: "2026-12-25T08:00:00Z".to_owned(),
            ended_at: "2026-12-25T08:15:00Z".to_owned(),
            active_ms: 900_000,
            idle_ms: 0,
            unobserved_ms: 0,
            transitions: 1,
            app_ids: vec![],
            optional_note: Some(format!("nota com {canary}")),
        });
        let service = LocalExportService::new(store);
        let dest = dir.join("canary.json");
        let err = service
            .preview(
                ExportSelection::Sessions(vec![session_id]),
                ExportFormat::Json,
                dest.to_str().unwrap(),
            )
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::DeniedScope);
        assert!(!err.message.contains(canary));
    }

    // 2. Sessão contendo app bloqueado é rejeitada.
    for app in blocked_apps() {
        let mut store = ExportDataStore::new();
        let session_id = Uuid::new_v4();
        store.add_session_with_raw_apps(
            ExportableSession {
                session_id,
                started_at: "2026-12-25T08:00:00Z".to_owned(),
                ended_at: "2026-12-25T08:15:00Z".to_owned(),
                active_ms: 900_000,
                idle_ms: 0,
                unobserved_ms: 0,
                transitions: 1,
                app_ids: vec![],
                optional_note: None,
            },
            vec![app.process_name.to_owned()],
        );
        let service = LocalExportService::new(store);
        let dest = dir.join("blocked.md");
        let err = service
            .preview(
                ExportSelection::Sessions(vec![session_id]),
                ExportFormat::Markdown,
                dest.to_str().unwrap(),
            )
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::DeniedScope);
        assert!(!err.message.contains(app.process_name));
    }

    // 3. Contexto visual em plano é rejeitado.
    let mut store = ExportDataStore::new();
    let plan_id = Uuid::new_v4();
    store.add_plan(ExportablePlan {
        plan_id,
        task_id: Uuid::new_v4(),
        title: "Plano inválido".to_owned(),
        plan_markdown: "Inclui screenshot e raw_frame".to_owned(),
        risk: "low".to_owned(),
        status: "draft".to_owned(),
        created_at: "2026-12-25T08:35:00Z".to_owned(),
    });
    let service = LocalExportService::new(store);
    let dest = dir.join("visual.md");
    let err = service
        .preview(
            ExportSelection::Plans(vec![plan_id]),
            ExportFormat::Markdown,
            dest.to_str().unwrap(),
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::DeniedScope);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn blocker4_rejects_unc_device_and_ntfs_ads_paths_without_access() {
    for bad in [
        r"\\localhost\C$\Windows\report.md",
        "//localhost/C$/Windows/report.md",
        r"\\?\C:\temp\report.md",
        r"\\.\pipe\report.md",
        "host.txt:oculto.md",
        r"C:\temp\host.txt:oculto.md",
        r"C:\temp\..\escape.md",
    ] {
        let err = validate_destination(bad, ExportFormat::Markdown).unwrap_err();
        assert_eq!(
            err.code,
            ErrorCode::InvalidInput,
            "deveria rejeitar destino inválido: {bad}"
        );
    }
}

#[test]
fn blocker5_rejects_short_aliases_diacritics_zero_width_and_urls_paths() {
    let dir = temp_dir("cp6-bypass");

    for note in [
        "Itaú",
        "Itau\u{0301}",
        "usei cmd",
        "abri o wt e o ssh",
        "app bb e xp",
        "chr\u{200B}ome",
        "CANARY_\u{200B}SECRET",
        "visite https://exemplo.invalid",
        "http://exemplo.invalid/caminho",
        r"arquivo em C:\Users\demo\segredo.txt",
        r"compartilhamento \\servidor\pasta",
    ] {
        let mut store = ExportDataStore::new();
        let session_id = Uuid::new_v4();
        store.add_session(ExportableSession {
            session_id,
            started_at: "2026-12-25T08:00:00Z".to_owned(),
            ended_at: "2026-12-25T08:15:00Z".to_owned(),
            active_ms: 900_000,
            idle_ms: 0,
            unobserved_ms: 0,
            transitions: 1,
            app_ids: vec![],
            optional_note: Some(note.to_owned()),
        });
        let service = LocalExportService::new(store);
        let dest = dir.join("blocked-note.json");
        let err = service
            .preview(
                ExportSelection::Sessions(vec![session_id]),
                ExportFormat::Json,
                dest.to_str().unwrap(),
            )
            .unwrap_err();
        assert_eq!(
            err.code,
            ErrorCode::DeniedScope,
            "deveria rejeitar optional_note: {note:?}"
        );
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn p2_csv_neutralizes_formula_injection() {
    let records = vec![
        ExportRecord::Session(ExportableSession {
            session_id: Uuid::new_v4(),
            started_at: "2026-12-25T08:00:00Z".to_owned(),
            ended_at: "2026-12-25T08:10:00Z".to_owned(),
            active_ms: 600_000,
            idle_ms: 0,
            unobserved_ms: 0,
            transitions: 1,
            app_ids: vec![],
            optional_note: Some("=1+1".to_owned()),
        }),
        ExportRecord::Plan(ExportablePlan {
            plan_id: Uuid::new_v4(),
            task_id: Uuid::new_v4(),
            title: "=HYPERLINK(\"https://exemplo.invalid\",\"click\")".to_owned(),
            plan_markdown: "## Objetivo\nTeste.\n".to_owned(),
            risk: "low".to_owned(),
            status: "draft".to_owned(),
            created_at: "2026-12-25T08:15:00Z".to_owned(),
        }),
        ExportRecord::Session(ExportableSession {
            session_id: Uuid::new_v4(),
            started_at: "2026-12-25T08:20:00Z".to_owned(),
            ended_at: "2026-12-25T08:30:00Z".to_owned(),
            active_ms: 600_000,
            idle_ms: 0,
            unobserved_ms: 0,
            transitions: 1,
            app_ids: vec![],
            optional_note: Some("@SUM(A1:A2)".to_owned()),
        }),
    ];

    let csv = render_payload(ExportFormat::Csv, &records).unwrap();
    assert!(csv.contains(",'=1+1,"), "esperava '=1+1 em: {csv}");
    assert!(
        csv.contains("\"'=HYPERLINK("),
        "esperava '=HYPERLINK neutralizado em: {csv}"
    );
    assert!(
        csv.contains(",'@SUM(A1:A2),"),
        "esperava '@SUM neutralizado em: {csv}"
    );
}

#[test]
fn static_audit_export_src_has_no_process_network_or_input_injection() {
    let forbidden = [
        "Command::new",
        "std::process",
        "std::net",
        "reqwest",
        "SendInput",
    ];
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut scanned = 0usize;

    for entry in fs::read_dir(&src_dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let content = fs::read_to_string(&path).unwrap();
            scanned += 1;
            for token in forbidden {
                assert!(
                    !content.contains(token),
                    "token proibido `{token}` encontrado em {}",
                    path.display()
                );
            }
        }
    }

    assert!(scanned >= 3, "esperava ao menos 3 arquivos .rs em src/");
}
