//! Testes de aceitação da fatia S05 (`AC10`, `AC11`, `AC12`, dataset sintético e scanner estático).

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use second_sight_analysis::{
    evaluate_r01, evaluate_r02, is_valid_status_transition, DeterministicPatternEngine, R01Config,
    R02Config, ReviewManager, MAX_SESSION_SUGGESTIONS, R01_MIN_OBSERVED_MS, R01_RULE_KEY,
    R01_RULE_VERSION, R02_RULE_KEY, R02_RULE_VERSION, R02_SHORT_RETURN_MAX_MS,
};
use second_sight_core::{
    ActivityInterval, ActivityState, AppProfile, ConsentMode, ConsentRecord, FeedbackVerdict,
    ObservationQuality, OpaqueAppId, Opportunity, OpportunityConfidence, OpportunityStatus,
    PatternEngine, SessionState, SuggestionService, POLICY_VERSION,
};
use second_sight_storage::{current_utc_iso, Storage, StoredSession};
use synthetic_fixture::dataset::{generate, Activity, DatasetConfig, TransitionLabel};
use uuid::Uuid;

fn app_id(key: &str) -> OpaqueAppId {
    OpaqueAppId::from_normalized_key(key)
}

fn active_iv(session_id: Uuid, app: OpaqueAppId, start_ms: u64, end_ms: u64) -> ActivityInterval {
    ActivityInterval {
        id: Uuid::new_v4(),
        session_id,
        app_id: Some(app),
        start_ms,
        end_ms,
        state: ActivityState::Active,
        quality: ObservationQuality::Observed,
    }
}

fn idle_iv(session_id: Uuid, start_ms: u64, end_ms: u64) -> ActivityInterval {
    ActivityInterval {
        id: Uuid::new_v4(),
        session_id,
        app_id: None,
        start_ms,
        end_ms,
        state: ActivityState::Idle,
        quality: ObservationQuality::EstimatedIdle,
    }
}

fn unobserved_iv(session_id: Uuid, start_ms: u64, end_ms: u64) -> ActivityInterval {
    ActivityInterval {
        id: Uuid::new_v4(),
        session_id,
        app_id: None,
        start_ms,
        end_ms,
        state: ActivityState::Unobserved,
        quality: ObservationQuality::Gap,
    }
}

fn assert_no_forbidden_language(opp: &Opportunity) {
    let forbidden = [
        "desperdício",
        "desperdicio",
        "perda automática",
        "perda automatica",
        "mesma operação",
        "mesma operacao",
    ];
    let blob = format!(
        "{}\n{}\n{}",
        opp.hypothesis, opp.limitation, opp.next_action
    )
    .to_lowercase();
    for term in forbidden {
        assert!(
            !blob.contains(term),
            "termo proibido '{term}' encontrado em oportunidade {}: {blob}",
            opp.id
        );
    }
}

fn assert_ac11_fields(opp: &Opportunity) {
    assert!(!opp.rule_key.is_empty());
    assert_eq!(opp.rule_version, 1);
    assert!(opp.evidence.count > 0);
    assert!(opp.evidence.window_ms > 0);
    assert!(opp.evidence.coverage_bps <= 10_000);
    assert!(!opp.evidence.interval_ids.is_empty());
    assert!(opp.evidence.bounded_range.contains(".."));
    assert_eq!(opp.confidence, OpportunityConfidence::Low);
    assert!(
        opp.limitation.to_lowercase().contains("o que não sabemos"),
        "limitação deve conter 'O que não sabemos'"
    );
    assert!(!opp.next_action.trim().is_empty());
    assert_no_forbidden_language(opp);
}

#[test]
fn r01_detects_four_adjacent_transitions_and_respects_min_observed() {
    let sid = Uuid::new_v4();
    let a = app_id("code");
    let b = app_id("explorer");

    // 4 transições (A->B, B->A, A->B, B->A), mas apenas 200s (< 5 min) observados.
    let short_ivs = vec![
        active_iv(sid, a, 0, 40_000),
        active_iv(sid, b, 40_000, 80_000),
        active_iv(sid, a, 80_000, 120_000),
        active_iv(sid, b, 120_000, 160_000),
        active_iv(sid, a, 160_000, 200_000),
    ];
    assert!(evaluate_r01(sid, &short_ivs, R01Config::default()).is_empty());

    // Mesmo padrão com 300s (5 min) exatos observados -> detecta.
    let exact_min_ivs = vec![
        active_iv(sid, a, 0, 60_000),
        active_iv(sid, b, 60_000, 120_000),
        active_iv(sid, a, 120_000, 180_000),
        active_iv(sid, b, 180_000, 240_000),
        active_iv(sid, a, 240_000, R01_MIN_OBSERVED_MS),
    ];
    let matches = evaluate_r01(sid, &exact_min_ivs, R01Config::default());
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].count, 4);
    assert_eq!(matches[0].interval_ids.len(), 5);
}

#[test]
fn r01_never_crosses_idle_unobserved_gap_or_session_boundary() {
    let sid = Uuid::new_v4();
    let other_sid = Uuid::new_v4();
    let a = app_id("code");
    let b = app_id("explorer");

    // 4 pares separados por Idle / Unobserved / gap -> nenhuma transição adjacente conta.
    let broken_ivs = vec![
        active_iv(sid, a, 0, 60_000),
        idle_iv(sid, 60_000, 70_000),
        active_iv(sid, b, 70_000, 130_000),
        unobserved_iv(sid, 130_000, 140_000),
        active_iv(sid, a, 140_000, 200_000),
        // gap temporal implícito entre 200_000 e 210_000
        active_iv(sid, b, 210_000, 270_000),
        // sessão diferente no meio
        active_iv(other_sid, a, 270_000, 330_000),
        active_iv(sid, a, 330_000, 390_000),
        active_iv(sid, b, 390_000, 450_000),
    ];

    let matches = evaluate_r01(sid, &broken_ivs, R01Config::default());
    assert!(
        matches.is_empty(),
        "R01 não deve cruzar Idle, Unobserved, gap ou sessão diferente"
    );
}

#[test]
fn r02_detects_three_short_returns_and_ignores_30s_or_gaps() {
    let sid = Uuid::new_v4();
    let a = app_id("code");
    let b = app_id("explorer");

    // 3 retornos curtos (< 30s) para `a` com >= 5 min observados.
    let ivs = vec![
        active_iv(sid, a, 0, 100_000),
        active_iv(sid, b, 100_000, 115_000), // 15s
        active_iv(sid, a, 115_000, 175_000),
        active_iv(sid, b, 175_000, 195_000), // 20s
        active_iv(sid, a, 195_000, 255_000),
        active_iv(sid, b, 255_000, 265_000), // 10s
        active_iv(sid, a, 265_000, 330_000),
    ];
    let matches = evaluate_r02(sid, &ivs, R02Config::default());
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].app_id, a);
    assert_eq!(matches[0].count, 3);

    // Se a saída intermediária for >= 30_000 ms (exatamente no limite), NÃO conta.
    let boundary_ivs = vec![
        active_iv(sid, a, 0, 100_000),
        active_iv(sid, b, 100_000, 100_000 + R02_SHORT_RETURN_MAX_MS),
        active_iv(sid, a, 130_000, 200_000),
        active_iv(sid, b, 200_000, 200_000 + R02_SHORT_RETURN_MAX_MS),
        active_iv(sid, a, 230_000, 300_000),
        active_iv(sid, b, 300_000, 300_000 + R02_SHORT_RETURN_MAX_MS),
        active_iv(sid, a, 330_000, 400_000),
    ];
    assert!(evaluate_r02(sid, &boundary_ivs, R02Config::default()).is_empty());

    // Se houver Unobserved no meio de um retorno curto, quebra a adjacência.
    let gap_ivs = vec![
        active_iv(sid, a, 0, 100_000),
        active_iv(sid, b, 100_000, 110_000),
        unobserved_iv(sid, 110_000, 115_000),
        active_iv(sid, a, 115_000, 200_000),
        active_iv(sid, b, 200_000, 210_000),
        active_iv(sid, a, 210_000, 270_000),
        active_iv(sid, b, 270_000, 280_000),
        active_iv(sid, a, 280_000, 350_000),
    ];
    assert!(evaluate_r02(sid, &gap_ivs, R02Config::default()).is_empty());
}

#[test]
fn engine_deduplicates_limits_to_three_and_satisfies_ac11() {
    let sid = Uuid::new_v4();
    let apps = [
        app_id("code"),
        app_id("explorer"),
        app_id("notepad"),
        app_id("calc"),
        app_id("paint"),
    ];

    // Gera 4 pares distintos com >= 4 alternâncias curtas na mesma janela de 10 min.
    let mut ivs = Vec::new();
    let mut t = 0u64;
    for pair_idx in 0..4 {
        let x = apps[pair_idx];
        let y = apps[pair_idx + 1];
        for step in 0..7 {
            let app = if step % 2 == 0 { x } else { y };
            let dur = if step % 2 == 0 { 20_000 } else { 10_000 };
            ivs.push(active_iv(sid, app, t, t + dur));
            t += dur;
        }
    }

    let engine = DeterministicPatternEngine::new();
    let results = engine.evaluate(sid, 1, &ivs).expect("evaluate ok");
    assert_eq!(
        results.len(),
        MAX_SESSION_SUGGESTIONS,
        "resumo da sessão deve respeitar limite máximo de 3 sugestões"
    );

    let mut seen_ids = BTreeSet::new();
    for opp in &results {
        assert_ac11_fields(opp);
        assert!(seen_ids.insert(opp.id), "oportunidade duplicada");
        assert!(opp.rule_key == R01_RULE_KEY || opp.rule_key == R02_RULE_KEY);
        assert!(opp.rule_version == R01_RULE_VERSION || opp.rule_version == R02_RULE_VERSION);
    }

    // Versão não suportada deve retornar erro discriminado.
    assert!(engine.evaluate(sid, 99, &ivs).is_err());
}

#[test]
fn review_ac12_suppresses_in_session_applies_cooldown_and_keeps_evidence_immutable() {
    let storage = Storage::open_in_memory().expect("storage in memory");
    let now = current_utc_iso();
    let a = app_id("code");
    let b = app_id("explorer");

    for (id, key, label) in [(a, "code", "Code"), (b, "explorer", "Explorer")] {
        storage
            .upsert_app_profile(&AppProfile {
                id,
                app_key: key.to_owned(),
                label: label.to_owned(),
                consent_scope: ConsentMode::Metadata,
                enabled: true,
                created_at: now.clone(),
            })
            .expect("upsert profile");
    }

    let consent_id = Uuid::new_v4();
    let mut allowed = BTreeSet::new();
    allowed.insert(a);
    allowed.insert(b);
    storage
        .insert_consent_record(&ConsentRecord {
            id: consent_id,
            scope_version: 1,
            mode: ConsentMode::Metadata,
            approved_at: now.clone(),
            expires_at: now.clone(),
            revoked_at: None,
            policy_version: POLICY_VERSION.to_owned(),
            allowed_app_ids: allowed,
        })
        .expect("insert consent");

    let sid = Uuid::new_v4();
    storage
        .create_session(&StoredSession {
            id: sid,
            consent_id,
            state: SessionState::ActiveMetadata,
            started_at: now,
            ended_at: None,
            planned_ms: 1_800_000,
            last_heartbeat_ms: 400_000,
            stop_reason: None,
        })
        .expect("create session");

    let ivs = vec![
        active_iv(sid, a, 0, 60_000),
        active_iv(sid, b, 60_000, 80_000),
        active_iv(sid, a, 80_000, 140_000),
        active_iv(sid, b, 140_000, 160_000),
        active_iv(sid, a, 160_000, 220_000),
        active_iv(sid, b, 220_000, 240_000),
        active_iv(sid, a, 240_000, 320_000),
    ];
    storage.insert_intervals(&ivs).expect("insert intervals");
    let before_intervals = storage.list_intervals(sid).expect("list before");

    let mut engine = DeterministicPatternEngine::new();
    let emitted = engine.evaluate_with_keys(sid, 1, &ivs).expect("evaluate");
    assert!(!emitted.is_empty());

    let review_mgr = ReviewManager::new();
    for (key, opp) in &emitted {
        review_mgr
            .register(key.clone(), opp.clone())
            .expect("register");
    }

    // 1. Useful promove para actionable / confirmed sem tocar evidência.
    let (first_key, first_opp) = &emitted[0];
    let first_evidence_before = first_opp.evidence.clone();
    let promoted = review_mgr
        .review(
            first_opp.id,
            FeedbackVerdict::Useful,
            Some("útil no fluxo".to_owned()),
        )
        .expect("useful review");
    assert_eq!(promoted.status, OpportunityStatus::Actionable);
    assert_eq!(promoted.confidence, OpportunityConfidence::Confirmed);
    assert_eq!(promoted.evidence, first_evidence_before);

    // 2. EditHypothesis altera apenas o texto da hipótese, mantendo evidência intacta.
    let edited = review_mgr
        .review(
            first_opp.id,
            FeedbackVerdict::EditHypothesis,
            Some("Hipótese revisada pelo usuário".to_owned()),
        )
        .expect("edit review");
    assert_eq!(edited.hypothesis, "Hipótese revisada pelo usuário");
    assert_eq!(edited.evidence, first_evidence_before);

    // 3. Dismiss marca como dismissed, suprime na mesma sessão e incrementa cooldown.
    let dismissed = review_mgr
        .review(first_opp.id, FeedbackVerdict::Dismiss, None)
        .expect("dismiss review");
    assert_eq!(dismissed.status, OpportunityStatus::Dismissed);
    assert_eq!(dismissed.evidence, first_evidence_before);
    assert!(review_mgr
        .is_suppressed_in_session(sid, &first_key.cooldown_key())
        .expect("suppressed"));
    assert!(
        review_mgr
            .cooldown_penalty(&first_key.cooldown_key())
            .expect("cooldown")
            >= 1
    );

    // Reavaliação na mesma sessão não pode repetir a sugestão descartada.
    review_mgr.apply_to_engine(&mut engine).expect("apply");
    let reevaluated = engine.evaluate(sid, 1, &ivs).expect("reevaluate");
    assert!(reevaluated.iter().all(|o| o.id != first_opp.id));

    // Intervalos brutos no SQLite permanecem absolutamente inalterados (AC12).
    let after_intervals = storage.list_intervals(sid).expect("list after");
    assert_eq!(before_intervals, after_intervals);
}

#[test]
fn lifecycle_status_transitions_match_spec() {
    use OpportunityStatus::*;
    assert!(is_valid_status_transition(Candidate, NeedsConfirmation));
    assert!(is_valid_status_transition(NeedsConfirmation, Actionable));
    assert!(is_valid_status_transition(NeedsConfirmation, Dismissed));
    assert!(is_valid_status_transition(Actionable, Trial));
    assert!(is_valid_status_transition(Trial, Measured));
    assert!(is_valid_status_transition(Measured, Archived));
    assert!(is_valid_status_transition(Dismissed, Archived));

    assert!(!is_valid_status_transition(Candidate, Measured));
    assert!(!is_valid_status_transition(Dismissed, Trial));
    assert!(!is_valid_status_transition(Archived, Actionable));
}

#[test]
fn synthetic_dataset_evaluation_measures_coverage_and_false_positives() {
    let engine = DeterministicPatternEngine::new().with_max_suggestions(10);
    let mut total_r01 = 0usize;
    let mut total_r02 = 0usize;
    let mut false_positives = 0usize;
    let mut total_necessary_transitions = 0usize;
    let mut covered_necessary_transitions = 0usize;

    for seed in [42u64, 7, 13, 99, 123] {
        let ds = generate(DatasetConfig {
            seed,
            segments: 300,
        });
        let sid = Uuid::new_v4();

        let intervals: Vec<ActivityInterval> = ds
            .segments
            .iter()
            .map(|seg| match &seg.activity {
                Activity::App { process } => {
                    active_iv(sid, app_id(process), seg.start_ms, seg.end_ms)
                }
                Activity::Idle => idle_iv(sid, seg.start_ms, seg.end_ms),
                Activity::Locked | Activity::Unobserved => {
                    unobserved_iv(sid, seg.start_ms, seg.end_ms)
                }
            })
            .collect();

        let opps = engine.evaluate(sid, 1, &intervals).expect("evaluate ds");
        for opp in &opps {
            assert_ac11_fields(opp);
            if opp.rule_key == R01_RULE_KEY {
                total_r01 += 1;
            } else if opp.rule_key == R02_RULE_KEY {
                total_r02 += 1;
            }
            // Falso positivo estrutural: evidência apontando para intervalo não-Active.
            let invalid_ref = opp.evidence.interval_ids.iter().any(|id| {
                intervals
                    .iter()
                    .find(|iv| iv.id == *id)
                    .is_none_or(|iv| iv.state != ActivityState::Active)
            });
            if invalid_ref {
                false_positives += 1;
            }
        }

        let necessary: Vec<_> = ds
            .transitions
            .iter()
            .filter(|t| t.label == TransitionLabel::Necessary)
            .collect();
        total_necessary_transitions += necessary.len();
        covered_necessary_transitions += necessary
            .iter()
            .filter(|t| {
                opps.iter().any(|opp| {
                    opp.evidence.interval_ids.iter().any(|id| {
                        intervals
                            .iter()
                            .find(|iv| iv.id == *id)
                            .is_some_and(|iv| iv.start_ms == t.at_ms)
                    })
                })
            })
            .count();
    }

    assert_eq!(
        false_positives, 0,
        "nenhuma oportunidade pode referenciar Idle, Locked ou Unobserved"
    );
    let coverage_ratio = if total_necessary_transitions > 0 {
        covered_necessary_transitions as f64 / total_necessary_transitions as f64
    } else {
        0.0
    };
    eprintln!(
        "S05 synthetic eval: r01={total_r01}, r02={total_r02}, false_positives={false_positives}, necessary_covered={covered_necessary_transitions}/{total_necessary_transitions} ({:.1}%)",
        coverage_ratio * 100.0
    );
}

#[test]
fn static_scanner_forbids_process_network_and_input_injection() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let forbidden_tokens = [
        "Command::new",
        "std::process",
        "std::net",
        "reqwest",
        "SendInput",
    ];

    let mut scanned = 0usize;
    for entry in fs::read_dir(&src_dir).expect("read src dir") {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("rs") {
            continue;
        }
        scanned += 1;
        let content = fs::read_to_string(&path).expect("read rs file");
        for token in forbidden_tokens {
            assert!(
                !content.contains(token),
                "token proibido '{token}' encontrado em {}",
                path.display()
            );
        }
    }
    assert!(scanned >= 4, "esperado ao menos 4 arquivos .rs em src/");
}

#[test]
fn blq2_dedup_reproduction_a_and_b_return_single_r01_per_pair_per_session() {
    let a = app_id("code");
    let b = app_id("explorer");
    let engine = DeterministicPatternEngine::new();

    // Reprodução A: `code` de 0..570s, depois 40 alternâncias de 20s (cruzando múltiplos buckets de 10 min).
    let sid_a = Uuid::new_v4();
    let mut ivs_a = vec![active_iv(sid_a, a, 0, 570_000)];
    let mut t = 570_000u64;
    for step in 0..40u64 {
        let app = if step % 2 == 0 { b } else { a };
        ivs_a.push(active_iv(sid_a, app, t, t + 20_000));
        t += 20_000;
    }

    let r01_a = evaluate_r01(sid_a, &ivs_a, R01Config::default());
    assert_eq!(
        r01_a.len(),
        1,
        "Reprodução A: evaluate_r01 deve retornar no máximo 1 match para o mesmo par"
    );

    let opps_a = engine.evaluate(sid_a, 1, &ivs_a).expect("evaluate A");
    let r01_opps_a: Vec<_> = opps_a
        .iter()
        .filter(|o| o.rule_key == R01_RULE_KEY)
        .collect();
    assert_eq!(
        r01_opps_a.len(),
        1,
        "Reprodução A: motor deve gerar no máximo 1 oportunidade R01 para o mesmo par na sessão"
    );

    // Reprodução B: 60 min alternando `code <-> explorer` a cada 60s.
    let sid_b = Uuid::new_v4();
    let mut ivs_b = Vec::with_capacity(60);
    for minute in 0..60u64 {
        let app = if minute % 2 == 0 { a } else { b };
        let start = minute * 60_000;
        ivs_b.push(active_iv(sid_b, app, start, start + 60_000));
    }

    let r01_b = evaluate_r01(sid_b, &ivs_b, R01Config::default());
    assert_eq!(
        r01_b.len(),
        1,
        "Reprodução B: evaluate_r01 deve retornar apenas 1 match para o mesmo par em 60 min"
    );

    let opps_b = engine.evaluate(sid_b, 1, &ivs_b).expect("evaluate B");
    let r01_opps_b: Vec<_> = opps_b
        .iter()
        .filter(|o| o.rule_key == R01_RULE_KEY)
        .collect();
    assert_eq!(
        r01_opps_b.len(),
        1,
        "Reprodução B: motor deve gerar apenas 1 oportunidade R01 (nunca 3 idênticas)"
    );
    assert_ac11_fields(r01_opps_b[0]);
}

#[test]
fn blq2_dedup_tie_breaks_by_lowest_window_start_and_dedups_r02() {
    let sid = Uuid::new_v4();
    let a = app_id("code");
    let b = app_id("explorer");

    // Duas corridas idênticas separadas por Idle de 20 min -> mesma count e coverage,
    // deve vencer deterministicamente a janela mais antiga (menor window_start_ms).
    let ivs = vec![
        active_iv(sid, a, 0, 60_000),
        active_iv(sid, b, 60_000, 120_000),
        active_iv(sid, a, 120_000, 180_000),
        active_iv(sid, b, 180_000, 240_000),
        active_iv(sid, a, 240_000, 300_000),
        idle_iv(sid, 300_000, 1_500_000),
        active_iv(sid, a, 1_500_000, 1_560_000),
        active_iv(sid, b, 1_560_000, 1_620_000),
        active_iv(sid, a, 1_620_000, 1_680_000),
        active_iv(sid, b, 1_680_000, 1_740_000),
        active_iv(sid, a, 1_740_000, 1_800_000),
    ];

    let matches = evaluate_r01(sid, &ivs, R01Config::default());
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].window_start_ms, 60_000);

    // R02 também não deve duplicar o mesmo app em buckets diferentes na mesma sessão.
    let sid_r02 = Uuid::new_v4();
    let mut ivs_r02 = Vec::new();
    let mut t = 0u64;
    for _ in 0..3 {
        ivs_r02.push(active_iv(sid_r02, a, t, t + 100_000));
        t += 100_000;
        ivs_r02.push(active_iv(sid_r02, b, t, t + 15_000));
        t += 15_000;
    }
    ivs_r02.push(active_iv(sid_r02, a, t, t + 60_000));
    t += 60_000;
    ivs_r02.push(idle_iv(sid_r02, t, t + 900_000));
    t += 900_000;
    for _ in 0..3 {
        ivs_r02.push(active_iv(sid_r02, a, t, t + 100_000));
        t += 100_000;
        ivs_r02.push(active_iv(sid_r02, b, t, t + 15_000));
        t += 15_000;
    }
    ivs_r02.push(active_iv(sid_r02, a, t, t + 60_000));

    let r02_matches = evaluate_r02(sid_r02, &ivs_r02, R02Config::default());
    assert_eq!(r02_matches.len(), 1);
    let opps_r02 = DeterministicPatternEngine::new()
        .evaluate(sid_r02, 1, &ivs_r02)
        .expect("evaluate r02");
    assert_eq!(
        opps_r02
            .iter()
            .filter(|o| o.rule_key == R02_RULE_KEY)
            .count(),
        1
    );
}

#[test]
fn blq3_dismiss_enforces_exponential_cooldown_across_ten_sessions() {
    use second_sight_analysis::engine::cooldown_skip_sessions;

    assert_eq!(cooldown_skip_sessions(0), 0);
    assert_eq!(cooldown_skip_sessions(1), 2);
    assert_eq!(cooldown_skip_sessions(2), 4);
    assert_eq!(cooldown_skip_sessions(3), 8);
    assert_eq!(cooldown_skip_sessions(10), 8);

    let a = app_id("code");
    let b = app_id("explorer");
    let mut engine = DeterministicPatternEngine::new();
    let review_mgr = ReviewManager::new();

    let make_session_ivs = |sid: Uuid| {
        vec![
            active_iv(sid, a, 0, 60_000),
            active_iv(sid, b, 60_000, 120_000),
            active_iv(sid, a, 120_000, 180_000),
            active_iv(sid, b, 180_000, 240_000),
            active_iv(sid, a, 240_000, 320_000),
        ]
    };

    let mut emitted_sessions = Vec::new();
    let mut r01_cooldown_key: Option<String> = None;

    for idx in 0..10usize {
        let sid = Uuid::new_v4();
        let ivs = make_session_ivs(sid);
        let emitted = engine.evaluate_with_keys(sid, 1, &ivs).expect("evaluate");

        if let Some((key, opp)) = emitted.iter().find(|(k, _)| k.rule_key == R01_RULE_KEY) {
            emitted_sessions.push(idx);
            let ck = key.cooldown_key();
            r01_cooldown_key = Some(ck.clone());

            review_mgr
                .register(key.clone(), opp.clone())
                .expect("register");
            review_mgr
                .review(opp.id, FeedbackVerdict::Dismiss, None)
                .expect("dismiss");
            review_mgr
                .apply_to_engine(&mut engine)
                .expect("apply_to_engine");

            // Reavaliar a mesma sessão descartada não deve emitir nem consumir cooldown.
            let rem_before = engine.cooldown_remaining(&ck);
            let same_session_again = engine.evaluate_with_keys(sid, 1, &ivs).expect("reeval");
            assert!(same_session_again
                .iter()
                .all(|(k, _)| k.rule_key != R01_RULE_KEY));
            assert_eq!(engine.cooldown_remaining(&ck), rem_before);
        } else if let Some(ck) = &r01_cooldown_key {
            // Reavaliar a mesma sessão em cooldown NÃO pode consumir cooldown duas vezes.
            let rem_after_first = engine.cooldown_remaining(ck);
            let again = engine
                .evaluate_with_keys(sid, 1, &ivs)
                .expect("reeval skip");
            assert!(again.iter().all(|(k, _)| k.rule_key != R01_RULE_KEY));
            assert_eq!(engine.cooldown_remaining(ck), rem_after_first);

            // Reaplicar apply_to_engine sem novo descarte NÃO pode reiniciar o cooldown.
            review_mgr
                .apply_to_engine(&mut engine)
                .expect("re-apply idempotent");
            assert_eq!(engine.cooldown_remaining(ck), rem_after_first);
        }
    }

    // Cronograma esperado em 10 sessões (índice 0..9):
    // - Sessão 0: emitida -> dismiss #1 -> pula 2 (sessões 1, 2)
    // - Sessão 3: emitida -> dismiss #2 -> pula 4 (sessões 4, 5, 6, 7)
    // - Sessão 8: emitida -> dismiss #3 -> pula 8 (sessão 9)
    assert_eq!(emitted_sessions, vec![0, 3, 8]);
    assert!(emitted_sessions.len() <= 3);
    let ck = r01_cooldown_key.expect("cooldown key recorded");
    assert_eq!(engine.cooldown_remaining(&ck), 7);
}

#[test]
fn blq3_not_applicable_also_triggers_cooldown_and_duplicate_review_does_not_double_bump() {
    let a = app_id("code");
    let b = app_id("explorer");
    let mut engine = DeterministicPatternEngine::new();
    let review_mgr = ReviewManager::new();

    let s1 = Uuid::new_v4();
    let ivs1 = vec![
        active_iv(s1, a, 0, 60_000),
        active_iv(s1, b, 60_000, 120_000),
        active_iv(s1, a, 120_000, 180_000),
        active_iv(s1, b, 180_000, 240_000),
        active_iv(s1, a, 240_000, 320_000),
    ];
    let emitted1 = engine.evaluate_with_keys(s1, 1, &ivs1).expect("eval s1");
    let (k1, o1) = emitted1
        .iter()
        .find(|(k, _)| k.rule_key == R01_RULE_KEY)
        .expect("r01 in s1");
    let ck = k1.cooldown_key();

    review_mgr.register(k1.clone(), o1.clone()).expect("reg");
    review_mgr
        .review(o1.id, FeedbackVerdict::NotApplicable, None)
        .expect("not applicable");
    // Revisão repetida na mesma sessão não deve inflar o backoff de 2 para 4.
    review_mgr
        .review(o1.id, FeedbackVerdict::Dismiss, None)
        .expect("duplicate dismiss same session");
    assert_eq!(review_mgr.cooldown_penalty(&ck).expect("penalty"), 1);

    review_mgr.apply_to_engine(&mut engine).expect("apply");
    assert_eq!(engine.cooldown_remaining(&ck), 2);

    // Próximas 2 sessões distintas devem ser puladas; a 3ª volta a emitir.
    for _ in 0..2 {
        let sx = Uuid::new_v4();
        let ivsx = vec![
            active_iv(sx, a, 0, 60_000),
            active_iv(sx, b, 60_000, 120_000),
            active_iv(sx, a, 120_000, 180_000),
            active_iv(sx, b, 180_000, 240_000),
            active_iv(sx, a, 240_000, 320_000),
        ];
        let res = engine.evaluate_with_keys(sx, 1, &ivsx).expect("eval skip");
        assert!(res.iter().all(|(k, _)| k.rule_key != R01_RULE_KEY));
    }

    let s4 = Uuid::new_v4();
    let ivs4 = vec![
        active_iv(s4, a, 0, 60_000),
        active_iv(s4, b, 60_000, 120_000),
        active_iv(s4, a, 120_000, 180_000),
        active_iv(s4, b, 180_000, 240_000),
        active_iv(s4, a, 240_000, 320_000),
    ];
    let res4 = engine.evaluate_with_keys(s4, 1, &ivs4).expect("eval s4");
    assert!(res4.iter().any(|(k, _)| k.rule_key == R01_RULE_KEY));
}

#[test]
fn r01_and_r02_multi_thousand_interval_equivalence_and_ordering() {
    use std::collections::BTreeMap;

    use second_sight_analysis::{R01Match, R02Match, UnorderedAppPair};

    fn naive_r01(
        session_id: Uuid,
        intervals: &[ActivityInterval],
        config: R01Config,
    ) -> Vec<R01Match> {
        let mut session_intervals: Vec<&ActivityInterval> = intervals
            .iter()
            .filter(|iv| iv.session_id == session_id && iv.end_ms > iv.start_ms)
            .collect();
        session_intervals.sort_by_key(|iv| (iv.start_ms, iv.end_ms));

        let session_observed_ms = intervals
            .iter()
            .filter(|iv| iv.session_id == session_id && iv.state == ActivityState::Active)
            .filter(|iv| iv.app_id.is_some() && iv.end_ms > iv.start_ms)
            .map(|iv| iv.end_ms.saturating_sub(iv.start_ms))
            .fold(0u64, u64::saturating_add);
        if session_observed_ms < config.min_observed_ms {
            return Vec::new();
        }

        let mut runs: Vec<Vec<&ActivityInterval>> = Vec::new();
        let mut current_run: Vec<&ActivityInterval> = Vec::new();
        for iv in session_intervals {
            let is_valid = iv.state == ActivityState::Active && iv.app_id.is_some();
            if !is_valid {
                if !current_run.is_empty() {
                    runs.push(std::mem::take(&mut current_run));
                }
                continue;
            }
            if let Some(prev) = current_run.last() {
                if prev.end_ms != iv.start_ms {
                    runs.push(std::mem::take(&mut current_run));
                }
            }
            current_run.push(iv);
        }
        if !current_run.is_empty() {
            runs.push(current_run);
        }

        let mut best_by_pair: BTreeMap<UnorderedAppPair, R01Match> = BTreeMap::new();
        for run in runs {
            if run.len() < 2 {
                continue;
            }
            let mut by_pair: BTreeMap<UnorderedAppPair, Vec<(u64, Uuid, Uuid)>> = BTreeMap::new();
            for pair_window in run.windows(2) {
                let (prev, next) = (pair_window[0], pair_window[1]);
                if prev.end_ms != next.start_ms {
                    continue;
                }
                if let (Some(a), Some(b)) = (prev.app_id, next.app_id) {
                    if let Some(pair) = UnorderedAppPair::new(a, b) {
                        by_pair
                            .entry(pair)
                            .or_default()
                            .push((next.start_ms, prev.id, next.id));
                    }
                }
            }

            let run_start_ms = run.first().map_or(0, |iv| iv.start_ms);
            let run_end_ms = run.last().map_or(0, |iv| iv.end_ms);
            for (pair, transitions) in by_pair {
                if transitions.len() < config.min_transitions {
                    continue;
                }
                let mut left = 0usize;
                for right in 0..transitions.len() {
                    while left < right
                        && transitions[right].0.saturating_sub(transitions[left].0)
                            > config.window_ms
                    {
                        left += 1;
                    }
                    let count = right - left + 1;
                    if count < config.min_transitions {
                        continue;
                    }
                    let window_start_ms = transitions[left].0;
                    let window_end_ms = transitions[right].0;
                    let mut interval_ids = Vec::new();
                    for &(_, from_id, to_id) in &transitions[left..=right] {
                        if !interval_ids.contains(&from_id) {
                            interval_ids.push(from_id);
                        }
                        if !interval_ids.contains(&to_id) {
                            interval_ids.push(to_id);
                        }
                    }
                    let observed_ms = run
                        .iter()
                        .filter(|iv| iv.end_ms > window_start_ms && iv.start_ms < window_end_ms)
                        .map(|iv| {
                            iv.end_ms
                                .min(window_end_ms)
                                .saturating_sub(iv.start_ms.max(window_start_ms))
                        })
                        .fold(0u64, u64::saturating_add);
                    let effective_obs = observed_ms.max(
                        run_end_ms
                            .saturating_sub(run_start_ms)
                            .min(config.window_ms),
                    );
                    let coverage_bps = ((effective_obs.saturating_mul(10_000))
                        / config.window_ms.max(1))
                    .min(10_000) as u16;
                    let candidate = R01Match {
                        session_id,
                        pair,
                        count: count as u64,
                        window_start_ms,
                        window_end_ms,
                        window_ms: config.window_ms,
                        observed_ms,
                        coverage_bps,
                        interval_ids,
                    };
                    let replace = match best_by_pair.get(&pair) {
                        None => true,
                        Some(existing) => {
                            candidate.count > existing.count
                                || (candidate.count == existing.count
                                    && candidate.coverage_bps > existing.coverage_bps)
                                || (candidate.count == existing.count
                                    && candidate.coverage_bps == existing.coverage_bps
                                    && candidate.window_start_ms < existing.window_start_ms)
                        }
                    };
                    if replace {
                        best_by_pair.insert(pair, candidate);
                    }
                }
            }
        }
        let mut matches: Vec<R01Match> = best_by_pair.into_values().collect();
        matches.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| b.coverage_bps.cmp(&a.coverage_bps))
                .then_with(|| a.window_start_ms.cmp(&b.window_start_ms))
                .then_with(|| a.pair.cmp(&b.pair))
        });
        matches
    }

    fn naive_r02(
        session_id: Uuid,
        intervals: &[ActivityInterval],
        config: R02Config,
    ) -> Vec<R02Match> {
        let mut session_intervals: Vec<&ActivityInterval> = intervals
            .iter()
            .filter(|iv| iv.session_id == session_id && iv.end_ms > iv.start_ms)
            .collect();
        session_intervals.sort_by_key(|iv| (iv.start_ms, iv.end_ms));

        let session_observed_ms = intervals
            .iter()
            .filter(|iv| iv.session_id == session_id && iv.state == ActivityState::Active)
            .filter(|iv| iv.app_id.is_some() && iv.end_ms > iv.start_ms)
            .map(|iv| iv.end_ms.saturating_sub(iv.start_ms))
            .fold(0u64, u64::saturating_add);
        if session_observed_ms < config.min_observed_ms {
            return Vec::new();
        }

        let mut runs: Vec<Vec<&ActivityInterval>> = Vec::new();
        let mut current_run: Vec<&ActivityInterval> = Vec::new();
        for iv in session_intervals {
            let is_valid = iv.state == ActivityState::Active && iv.app_id.is_some();
            if !is_valid {
                if !current_run.is_empty() {
                    runs.push(std::mem::take(&mut current_run));
                }
                continue;
            }
            if let Some(prev) = current_run.last() {
                if prev.end_ms != iv.start_ms {
                    runs.push(std::mem::take(&mut current_run));
                }
            }
            current_run.push(iv);
        }
        if !current_run.is_empty() {
            runs.push(current_run);
        }

        let mut best_by_app: BTreeMap<OpaqueAppId, R02Match> = BTreeMap::new();
        type ShortReturnTuple = (u64, u64, u64, [Uuid; 3]);
        for run in runs {
            if run.len() < 3 {
                continue;
            }
            let mut returns_by_app: BTreeMap<OpaqueAppId, Vec<ShortReturnTuple>> = BTreeMap::new();
            for triple in run.windows(3) {
                let (first, mid, back) = (triple[0], triple[1], triple[2]);
                if first.end_ms != mid.start_ms || mid.end_ms != back.start_ms {
                    continue;
                }
                if let (Some(a1), Some(b), Some(a2)) = (first.app_id, mid.app_id, back.app_id) {
                    let away = mid.end_ms.saturating_sub(mid.start_ms);
                    if a1 == a2 && a1 != b && away < config.short_return_max_ms {
                        returns_by_app.entry(a1).or_default().push((
                            mid.start_ms,
                            back.end_ms,
                            away,
                            [first.id, mid.id, back.id],
                        ));
                    }
                }
            }

            for (app_id, events) in returns_by_app {
                if events.len() < config.min_returns {
                    continue;
                }
                let mut left = 0usize;
                for right in 0..events.len() {
                    while left < right
                        && events[right].0.saturating_sub(events[left].0) > config.window_ms
                    {
                        left += 1;
                    }
                    let count = right - left + 1;
                    if count < config.min_returns {
                        continue;
                    }
                    let window_start_ms = events[left].0;
                    let window_end_ms = events[right].1;
                    let mut interval_ids = Vec::new();
                    let mut total_away_ms = 0u64;
                    for ev in &events[left..=right] {
                        total_away_ms = total_away_ms.saturating_add(ev.2);
                        for id in ev.3 {
                            if !interval_ids.contains(&id) {
                                interval_ids.push(id);
                            }
                        }
                    }
                    let observed_ms = run
                        .iter()
                        .filter(|iv| iv.end_ms > window_start_ms && iv.start_ms < window_end_ms)
                        .map(|iv| {
                            iv.end_ms
                                .min(window_end_ms)
                                .saturating_sub(iv.start_ms.max(window_start_ms))
                        })
                        .fold(0u64, u64::saturating_add)
                        .max(total_away_ms);
                    let coverage_bps = ((observed_ms.saturating_mul(10_000))
                        / config.window_ms.max(1))
                    .min(10_000) as u16;
                    let candidate = R02Match {
                        session_id,
                        app_id,
                        count: count as u64,
                        window_start_ms,
                        window_end_ms,
                        window_ms: config.window_ms,
                        observed_ms,
                        coverage_bps,
                        interval_ids,
                    };
                    let replace = match best_by_app.get(&app_id) {
                        None => true,
                        Some(existing) => {
                            candidate.count > existing.count
                                || (candidate.count == existing.count
                                    && candidate.coverage_bps > existing.coverage_bps)
                                || (candidate.count == existing.count
                                    && candidate.coverage_bps == existing.coverage_bps
                                    && candidate.window_start_ms < existing.window_start_ms)
                        }
                    };
                    if replace {
                        best_by_app.insert(app_id, candidate);
                    }
                }
            }
        }
        let mut matches: Vec<R02Match> = best_by_app.into_values().collect();
        matches.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| b.coverage_bps.cmp(&a.coverage_bps))
                .then_with(|| a.window_start_ms.cmp(&b.window_start_ms))
                .then_with(|| a.app_id.cmp(&b.app_id))
        });
        matches
    }

    let sid = Uuid::new_v4();
    let apps = [
        app_id("code"),
        app_id("explorer"),
        app_id("notepad"),
        app_id("calc"),
    ];

    // 3,000 intervalos com múltiplas corridas, lacunas, Idle e durações variadas (< 30s e >= 30s).
    let mut intervals = Vec::with_capacity(3_000);
    let mut t = 0u64;
    for i in 0..3_000usize {
        if i > 0 && i % 1_000 == 0 {
            intervals.push(idle_iv(sid, t, t + 15_000));
            t += 15_000;
            continue;
        }
        let pair_group = (i / 250) % 2;
        let app = if pair_group == 0 {
            apps[i % 2]
        } else {
            apps[2 + (i % 2)]
        };
        let dur = match i % 5 {
            0 => 5_000,
            1 => 12_000,
            2 => 25_000,
            3 => 35_000,
            _ => 8_000,
        };
        intervals.push(active_iv(sid, app, t, t + dur));
        t += dur;
    }

    let r01_cfg = R01Config::default();
    let r02_cfg = R02Config::default();

    let got_r01 = evaluate_r01(sid, &intervals, r01_cfg);
    let expected_r01 = naive_r01(sid, &intervals, r01_cfg);
    assert!(!got_r01.is_empty());
    assert_eq!(got_r01, expected_r01);

    let got_r02 = evaluate_r02(sid, &intervals, r02_cfg);
    let expected_r02 = naive_r02(sid, &intervals, r02_cfg);
    assert!(!got_r02.is_empty());
    assert_eq!(got_r02, expected_r02);

    // Verifica também janela de largura zero (`min_transitions: 1`) e retorno único (`min_returns: 1`).
    let single_r01_cfg = R01Config {
        min_transitions: 1,
        window_ms: 1_000,
        min_observed_ms: 0,
    };
    let small = &intervals[..50];
    assert_eq!(
        evaluate_r01(sid, small, single_r01_cfg),
        naive_r01(sid, small, single_r01_cfg)
    );

    let single_r02_cfg = R02Config {
        min_returns: 1,
        short_return_max_ms: R02_SHORT_RETURN_MAX_MS,
        min_observed_ms: 0,
        window_ms: 1_000,
    };
    assert_eq!(
        evaluate_r02(sid, small, single_r02_cfg),
        naive_r02(sid, small, single_r02_cfg)
    );
}
