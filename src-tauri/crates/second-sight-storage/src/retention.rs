//! Política de retenção e exclusão transacional em cascata (`ADR-002`, `AC17`).

use std::collections::BTreeSet;

use rusqlite::params;
use second_sight_core::{
    DeleteReport, DeleteScope, DomainError, PrivacyService, RetentionPolicy, POLICY_VERSION,
};
use uuid::Uuid;

use crate::backup::run_wal_checkpoint_truncate;
use crate::db::{current_utc_iso, epoch_secs_to_utc_iso, parse_utc_iso_to_epoch_secs, Storage};
use crate::error::map_sqlite_err;

/// Aviso obrigatório sobre limitações físicas de exclusão (`ADR-002`, `AC17`, `AC18`).
pub const DELETION_LIMITATIONS_NOTICE: &str =
    "A exclusão transacional com secure_delete, wal_checkpoint(TRUNCATE) e VACUUM remove \
     resíduos lógicos do banco SQLite/WAL, mas não garante irrecuperabilidade forense em \
     mídia SSD nem altera backups externos antigos.";

/// Teto de retenção para intervalos brutos mínimos (`ADR-002`).
const MAX_INTERVAL_RETENTION_DAYS: u32 = 7;

impl Storage {
    /// Aplica a política de retenção configurada.
    ///
    /// - [`RetentionPolicy::EndOfSession`]: remove intervalos, agregados e transições
    ///   da sessão encerrada indicada.
    /// - `Days1` / `Days7` / `Days30`: remove agregados/transições anteriores ao corte
    ///   e aplica teto máximo de 7 dias para intervalos mínimos (`ADR-002`).
    pub fn apply_retention(
        &self,
        policy: RetentionPolicy,
        now_utc: &str,
        current_session_ended: Option<Uuid>,
    ) -> Result<DeleteReport, DomainError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(|e| map_sqlite_err(&e))?;

        let mut deleted_intervals: u64 = 0;
        let mut deleted_aggregates: u64 = 0;
        let mut deleted_opportunities: u64 = 0;

        match policy {
            RetentionPolicy::EndOfSession => {
                if let Some(session_id) = current_session_ended {
                    let sid = session_id.as_hyphenated().to_string();
                    deleted_intervals +=
                        tx.execute(
                            "DELETE FROM activity_intervals WHERE session_id = ?1",
                            [&sid],
                        )
                        .map_err(|e| map_sqlite_err(&e))? as u64;
                    deleted_aggregates +=
                        tx.execute(
                            "DELETE FROM session_aggregates WHERE session_id = ?1",
                            [&sid],
                        )
                        .map_err(|e| map_sqlite_err(&e))? as u64;
                    tx.execute("DELETE FROM transition_pairs WHERE session_id = ?1", [&sid])
                        .map_err(|e| map_sqlite_err(&e))?;
                    // Remove apenas oportunidades não confirmadas, fora de trial/measured e sem nota voluntária (SPEC §3.2 / ADR-002).
                    deleted_opportunities +=
                        tx.execute(
                            "DELETE FROM opportunities
                             WHERE session_id = ?1
                               AND confidence <> 'confirmed'
                               AND status NOT IN ('trial', 'measured')
                               AND NOT EXISTS (
                                   SELECT 1 FROM feedback f
                                   WHERE f.opportunity_id = opportunities.id
                                     AND f.note IS NOT NULL
                                     AND TRIM(f.note) <> ''
                               )",
                            [&sid],
                        )
                        .map_err(|e| map_sqlite_err(&e))? as u64;
                }
            }
            RetentionPolicy::Days1 | RetentionPolicy::Days7 | RetentionPolicy::Days30 => {
                let agg_days = policy.days().unwrap_or(30);
                let interval_days = agg_days.min(MAX_INTERVAL_RETENTION_DAYS);

                let now_secs = parse_utc_iso_to_epoch_secs(now_utc)
                    .ok_or_else(|| DomainError::invalid_input("timestamp UTC inválido"))?;
                let agg_cutoff = epoch_secs_to_utc_iso(now_secs - i64::from(agg_days) * 86_400);
                let iv_cutoff = epoch_secs_to_utc_iso(now_secs - i64::from(interval_days) * 86_400);

                deleted_intervals += tx
                    .execute(
                        "DELETE FROM activity_intervals
                         WHERE session_id IN (SELECT id FROM sessions WHERE started_at < ?1)",
                        [&iv_cutoff],
                    )
                    .map_err(|e| map_sqlite_err(&e))? as u64;

                deleted_aggregates += tx
                    .execute(
                        "DELETE FROM session_aggregates
                         WHERE session_id IN (SELECT id FROM sessions WHERE started_at < ?1)",
                        [&agg_cutoff],
                    )
                    .map_err(|e| map_sqlite_err(&e))? as u64;

                tx.execute(
                    "DELETE FROM transition_pairs
                     WHERE session_id IN (SELECT id FROM sessions WHERE started_at < ?1)",
                    [&agg_cutoff],
                )
                .map_err(|e| map_sqlite_err(&e))?;

                // Preserva sugestões confirmadas, trials/measured e oportunidades com nota voluntária (SPEC §3.2 / ADR-002).
                deleted_opportunities +=
                    tx.execute(
                        "DELETE FROM opportunities
                         WHERE session_id IN (SELECT id FROM sessions WHERE started_at < ?1)
                           AND confidence <> 'confirmed'
                           AND status NOT IN ('trial', 'measured')
                           AND NOT EXISTS (
                               SELECT 1 FROM feedback f
                               WHERE f.opportunity_id = opportunities.id
                                 AND f.note IS NOT NULL
                                 AND TRIM(f.note) <> ''
                           )",
                        [&agg_cutoff],
                    )
                    .map_err(|e| map_sqlite_err(&e))? as u64;
            }
        }

        tx.execute(
            "INSERT INTO privacy_audit (id, action, result, timestamp, policy_version)
             VALUES (?1, 'retention_cleanup', 'ok', ?2, ?3)",
            params![
                Uuid::new_v4().as_hyphenated().to_string(),
                current_utc_iso(),
                POLICY_VERSION
            ],
        )
        .map_err(|e| map_sqlite_err(&e))?;

        tx.commit().map_err(|e| map_sqlite_err(&e))?;

        let wal_checkpointed = checkpoint_and_vacuum(&conn);

        Ok(DeleteReport {
            scope: DeleteScope::OlderThanDays {
                days: policy.days().unwrap_or(0),
            },
            deleted_sessions: 0,
            deleted_intervals,
            deleted_aggregates,
            deleted_opportunities,
            wal_checkpointed,
            completed_at: current_utc_iso(),
        })
    }

    /// Executa exclusão explícita retornando o relatório e o aviso legal/técnico
    /// sobre limites de WAL, backups e SSD.
    pub fn delete_with_notice(
        &self,
        scope: DeleteScope,
        confirmed: bool,
    ) -> Result<(DeleteReport, &'static str), DomainError> {
        let report = self.delete(scope, confirmed)?;
        Ok((report, DELETION_LIMITATIONS_NOTICE))
    }
}

impl PrivacyService for Storage {
    fn delete(&self, scope: DeleteScope, confirmed: bool) -> Result<DeleteReport, DomainError> {
        if !confirmed {
            return Err(DomainError::canceled(
                "exclusão cancelada: confirmação explícita obrigatória",
            ));
        }

        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(|e| map_sqlite_err(&e))?;

        let (deleted_sessions, deleted_intervals, deleted_aggregates, deleted_opportunities) =
            match &scope {
                DeleteScope::Session { session_id } => {
                    let sid = session_id.as_hyphenated().to_string();
                    let ivs: u64 = tx
                        .query_row(
                            "SELECT COUNT(*) FROM activity_intervals WHERE session_id = ?1",
                            [&sid],
                            |r| r.get::<_, i64>(0),
                        )
                        .map_err(|e| map_sqlite_err(&e))?
                        .max(0) as u64;
                    let aggs: u64 = tx
                        .query_row(
                            "SELECT COUNT(*) FROM session_aggregates WHERE session_id = ?1",
                            [&sid],
                            |r| r.get::<_, i64>(0),
                        )
                        .map_err(|e| map_sqlite_err(&e))?
                        .max(0) as u64;
                    let opps: u64 = tx
                        .query_row(
                            "SELECT COUNT(*) FROM opportunities WHERE session_id = ?1",
                            [&sid],
                            |r| r.get::<_, i64>(0),
                        )
                        .map_err(|e| map_sqlite_err(&e))?
                        .max(0) as u64;
                    // ON DELETE CASCADE propaga para intervals, aggregates, transition_pairs,
                    // opportunities, opportunity_evidence e feedback.
                    let sess = tx
                        .execute("DELETE FROM sessions WHERE id = ?1", [&sid])
                        .map_err(|e| map_sqlite_err(&e))? as u64;
                    (sess, ivs, aggs, opps)
                }
                DeleteScope::App { app_id } => {
                    let aid = app_id.as_hyphenated();

                    // 1. Coleta sessões e intervalos afetados antes da remoção.
                    let (mut affected_sessions, affected_interval_ids): (
                        BTreeSet<String>,
                        BTreeSet<String>,
                    ) = {
                        let mut stmt = tx
                            .prepare(
                                "SELECT id, session_id FROM activity_intervals WHERE app_id = ?1",
                            )
                            .map_err(|e| map_sqlite_err(&e))?;
                        let rows = stmt
                            .query_map([&aid], |r| {
                                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                            })
                            .map_err(|e| map_sqlite_err(&e))?;
                        let mut sessions = BTreeSet::new();
                        let mut iv_ids = BTreeSet::new();
                        for row in rows {
                            let (iv_id, sess_id) = row.map_err(|e| map_sqlite_err(&e))?;
                            iv_ids.insert(iv_id);
                            sessions.insert(sess_id);
                        }
                        (sessions, iv_ids)
                    };

                    let mut sessions_with_intervals = BTreeSet::new();
                    for sess_id in &affected_sessions {
                        sessions_with_intervals.insert(sess_id.clone());
                    }

                    {
                        let mut stmt = tx
                            .prepare(
                                "SELECT DISTINCT session_id FROM session_aggregates
                                 WHERE app_id = ?1",
                            )
                            .map_err(|e| map_sqlite_err(&e))?;
                        let rows = stmt
                            .query_map([&aid], |r| r.get::<_, String>(0))
                            .map_err(|e| map_sqlite_err(&e))?;
                        for row in rows {
                            affected_sessions.insert(row.map_err(|e| map_sqlite_err(&e))?);
                        }
                    }

                    {
                        let mut stmt = tx
                            .prepare(
                                "SELECT DISTINCT session_id FROM transition_pairs
                                 WHERE from_app_id = ?1 OR to_app_id = ?1",
                            )
                            .map_err(|e| map_sqlite_err(&e))?;
                        let rows = stmt
                            .query_map([&aid], |r| r.get::<_, String>(0))
                            .map_err(|e| map_sqlite_err(&e))?;
                        for row in rows {
                            affected_sessions.insert(row.map_err(|e| map_sqlite_err(&e))?);
                        }
                    }

                    // Também localiza sessões via consent_apps APENAS quando a sessão não tem
                    // mais intervalos nem agregados (evita apagar oportunidades de outros apps
                    // quando o app foi autorizado no consentimento mas não usado — R2).
                    {
                        let mut stmt = tx
                            .prepare(
                                "SELECT DISTINCT s.id FROM sessions s
                                 JOIN consent_apps ca ON ca.consent_id = s.consent_id
                                 WHERE ca.app_id = ?1
                                   AND NOT EXISTS (
                                       SELECT 1 FROM activity_intervals i WHERE i.session_id = s.id
                                   )
                                   AND NOT EXISTS (
                                       SELECT 1 FROM session_aggregates g WHERE g.session_id = s.id
                                   )",
                            )
                            .map_err(|e| map_sqlite_err(&e))?;
                        let rows = stmt
                            .query_map([&aid], |r| r.get::<_, String>(0))
                            .map_err(|e| map_sqlite_err(&e))?;
                        for row in rows {
                            affected_sessions.insert(row.map_err(|e| map_sqlite_err(&e))?);
                        }
                    }

                    // 2. Remove opportunity_evidence e opportunities referenciando
                    //    intervalos do app (quando ainda presentes) e, de forma conservadora,
                    //    oportunidades de sessões onde o app aparece em agregados/transições
                    //    mas cujos intervalos brutos já expiraram na retenção de 7 dias (`AC17`).
                    let (mut evidence_ids_to_delete, mut opp_ids_to_delete): (
                        BTreeSet<String>,
                        BTreeSet<String>,
                    ) = if affected_interval_ids.is_empty() {
                        (BTreeSet::new(), BTreeSet::new())
                    } else {
                        let mut stmt = tx
                            .prepare(
                                "SELECT id, opportunity_id, interval_ids_json
                                 FROM opportunity_evidence",
                            )
                            .map_err(|e| map_sqlite_err(&e))?;
                        let rows = stmt
                            .query_map([], |r| {
                                Ok((
                                    r.get::<_, String>(0)?,
                                    r.get::<_, String>(1)?,
                                    r.get::<_, String>(2)?,
                                ))
                            })
                            .map_err(|e| map_sqlite_err(&e))?;
                        let mut ev_ids = BTreeSet::new();
                        let mut opp_ids = BTreeSet::new();
                        for row in rows {
                            let (ev_id, opp_id, iv_json) = row.map_err(|e| map_sqlite_err(&e))?;
                            let matches_app = match serde_json::from_str::<Vec<String>>(&iv_json) {
                                Ok(list) => {
                                    list.iter().any(|id| affected_interval_ids.contains(id))
                                }
                                Err(_) => affected_interval_ids
                                    .iter()
                                    .any(|id| iv_json.contains(id.as_str())),
                            };
                            if matches_app {
                                ev_ids.insert(ev_id);
                                opp_ids.insert(opp_id);
                            }
                        }
                        (ev_ids, opp_ids)
                    };

                    for sess_id in &affected_sessions {
                        if !sessions_with_intervals.contains(sess_id) {
                            let mut stmt = tx
                                .prepare("SELECT id FROM opportunities WHERE session_id = ?1")
                                .map_err(|e| map_sqlite_err(&e))?;
                            let rows = stmt
                                .query_map([sess_id], |r| r.get::<_, String>(0))
                                .map_err(|e| map_sqlite_err(&e))?;
                            for row in rows {
                                opp_ids_to_delete.insert(row.map_err(|e| map_sqlite_err(&e))?);
                            }
                        }
                    }

                    for opp_id in &opp_ids_to_delete {
                        let mut stmt = tx
                            .prepare(
                                "SELECT id FROM opportunity_evidence WHERE opportunity_id = ?1",
                            )
                            .map_err(|e| map_sqlite_err(&e))?;
                        let rows = stmt
                            .query_map([opp_id], |r| r.get::<_, String>(0))
                            .map_err(|e| map_sqlite_err(&e))?;
                        for row in rows {
                            evidence_ids_to_delete.insert(row.map_err(|e| map_sqlite_err(&e))?);
                        }
                    }

                    for ev_id in &evidence_ids_to_delete {
                        tx.execute("DELETE FROM opportunity_evidence WHERE id = ?1", [ev_id])
                            .map_err(|e| map_sqlite_err(&e))?;
                    }

                    let mut opps: u64 = 0;
                    for opp_id in &opp_ids_to_delete {
                        opps += tx
                            .execute("DELETE FROM opportunities WHERE id = ?1", [opp_id])
                            .map_err(|e| map_sqlite_err(&e))?
                            as u64;
                    }

                    // 3. Remove intervalos, agregados, transições, consent_apps e app_profiles.
                    let ivs = tx
                        .execute("DELETE FROM activity_intervals WHERE app_id = ?1", [&aid])
                        .map_err(|e| map_sqlite_err(&e))? as u64;
                    let aggs = tx
                        .execute("DELETE FROM session_aggregates WHERE app_id = ?1", [&aid])
                        .map_err(|e| map_sqlite_err(&e))? as u64;
                    tx.execute(
                        "DELETE FROM transition_pairs WHERE from_app_id = ?1 OR to_app_id = ?1",
                        [&aid],
                    )
                    .map_err(|e| map_sqlite_err(&e))?;
                    tx.execute("DELETE FROM consent_apps WHERE app_id = ?1", [&aid])
                        .map_err(|e| map_sqlite_err(&e))?;
                    tx.execute("DELETE FROM app_profiles WHERE id = ?1", [&aid])
                        .map_err(|e| map_sqlite_err(&e))?;

                    // 4. Recalcula transitions dos apps restantes a partir dos transition_pairs.
                    for sid in &affected_sessions {
                        tx.execute(
                            "UPDATE session_aggregates
                             SET transitions = COALESCE((
                                 SELECT SUM(tp.count)
                                 FROM transition_pairs tp
                                 WHERE tp.session_id = session_aggregates.session_id
                                   AND tp.to_app_id = session_aggregates.app_id
                             ), 0)
                             WHERE session_id = ?1",
                            [sid],
                        )
                        .map_err(|e| map_sqlite_err(&e))?;
                    }

                    (0, ivs, aggs, opps)
                }
                DeleteScope::OlderThanDays { days } => {
                    let now_secs = parse_utc_iso_to_epoch_secs(&current_utc_iso())
                        .ok_or_else(|| DomainError::storage_full("relógio UTC indisponível"))?;
                    let cutoff = epoch_secs_to_utc_iso(now_secs - i64::from(*days) * 86_400);
                    let ivs: u64 = tx
                        .query_row(
                            "SELECT COUNT(*) FROM activity_intervals
                             WHERE session_id IN (SELECT id FROM sessions WHERE started_at < ?1)",
                            [&cutoff],
                            |r| r.get::<_, i64>(0),
                        )
                        .map_err(|e| map_sqlite_err(&e))?
                        .max(0) as u64;
                    let aggs: u64 = tx
                        .query_row(
                            "SELECT COUNT(*) FROM session_aggregates
                             WHERE session_id IN (SELECT id FROM sessions WHERE started_at < ?1)",
                            [&cutoff],
                            |r| r.get::<_, i64>(0),
                        )
                        .map_err(|e| map_sqlite_err(&e))?
                        .max(0) as u64;
                    let opps: u64 = tx
                        .query_row(
                            "SELECT COUNT(*) FROM opportunities
                             WHERE session_id IN (SELECT id FROM sessions WHERE started_at < ?1)",
                            [&cutoff],
                            |r| r.get::<_, i64>(0),
                        )
                        .map_err(|e| map_sqlite_err(&e))?
                        .max(0) as u64;
                    let sess = tx
                        .execute("DELETE FROM sessions WHERE started_at < ?1", [&cutoff])
                        .map_err(|e| map_sqlite_err(&e))? as u64;
                    (sess, ivs, aggs, opps)
                }
                DeleteScope::AllData => {
                    let ivs: u64 = tx
                        .query_row("SELECT COUNT(*) FROM activity_intervals", [], |r| {
                            r.get::<_, i64>(0)
                        })
                        .map_err(|e| map_sqlite_err(&e))?
                        .max(0) as u64;
                    let aggs: u64 = tx
                        .query_row("SELECT COUNT(*) FROM session_aggregates", [], |r| {
                            r.get::<_, i64>(0)
                        })
                        .map_err(|e| map_sqlite_err(&e))?
                        .max(0) as u64;
                    let opps: u64 = tx
                        .query_row("SELECT COUNT(*) FROM opportunities", [], |r| {
                            r.get::<_, i64>(0)
                        })
                        .map_err(|e| map_sqlite_err(&e))?
                        .max(0) as u64;
                    let sess = tx
                        .execute("DELETE FROM sessions", [])
                        .map_err(|e| map_sqlite_err(&e))? as u64;
                    tx.execute("DELETE FROM consent_records", [])
                        .map_err(|e| map_sqlite_err(&e))?;
                    tx.execute("DELETE FROM app_profiles", [])
                        .map_err(|e| map_sqlite_err(&e))?;
                    tx.execute("DELETE FROM user_tasks", [])
                        .map_err(|e| map_sqlite_err(&e))?;
                    tx.execute("DELETE FROM exports", [])
                        .map_err(|e| map_sqlite_err(&e))?;
                    (sess, ivs, aggs, opps)
                }
            };

        // Trilha de auditoria redigida: zero nomes de apps ou IDs excluídos.
        tx.execute(
            "INSERT INTO privacy_audit (id, action, result, timestamp, policy_version)
             VALUES (?1, 'privacy_delete', 'ok', ?2, ?3)",
            params![
                Uuid::new_v4().as_hyphenated().to_string(),
                current_utc_iso(),
                POLICY_VERSION
            ],
        )
        .map_err(|e| map_sqlite_err(&e))?;

        tx.commit().map_err(|e| map_sqlite_err(&e))?;

        let wal_checkpointed = checkpoint_and_vacuum(&conn);

        Ok(DeleteReport {
            scope,
            deleted_sessions,
            deleted_intervals,
            deleted_aggregates,
            deleted_opportunities,
            wal_checkpointed,
            completed_at: current_utc_iso(),
        })
    }
}

fn checkpoint_and_vacuum(conn: &rusqlite::Connection) -> bool {
    let _pre_checkpoint = run_wal_checkpoint_truncate(conn);
    let vacuum_ok = conn.execute_batch("VACUUM;").is_ok();
    let final_checkpoint_ok = matches!(run_wal_checkpoint_truncate(conn), Ok(true));
    vacuum_ok && final_checkpoint_ok
}
