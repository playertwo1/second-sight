//! Política de retenção e exclusão transacional em cascata (`ADR-002`, `AC17`).

use rusqlite::params;
use second_sight_core::{
    DeleteReport, DeleteScope, DomainError, PrivacyService, RetentionPolicy, POLICY_VERSION,
};
use uuid::Uuid;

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
            deleted_opportunities: 0,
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
                    (0, ivs, aggs, 0)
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
    let checkpoint_ok = conn
        .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
        .is_ok();
    let vacuum_ok = conn.execute_batch("VACUUM;").is_ok();
    checkpoint_ok && vacuum_ok
}
