//! Reconstrução de `session_aggregates`, `transition_pairs` e consultas de
//! relatório (`AC10`, `SPEC.md` §§5 e 7).

use std::collections::BTreeMap;

use rusqlite::params;
use second_sight_core::{
    ActivityInterval, ActivityState, DomainError, OpaqueAppId, ReportService, SessionAggregate,
    TransitionPair,
};
use uuid::Uuid;

use crate::db::Storage;
use crate::error::map_sqlite_err;

impl Storage {
    /// Recomputa `session_aggregates` e `transition_pairs` de uma sessão dentro de
    /// uma única transação.
    ///
    /// Regra crítica (`AC10`, §5): uma transição `A -> B` (`A != B`) só é contada
    /// quando os dois intervalos são **estritamente adjacentes**
    /// (`prev.end_ms == next.start_ms`), ambos [`ActivityState::Active`] e ambos
    /// com `app_id: Some(...)`. Qualquer `Idle`, `Unobserved` ou lacuna quebra a
    /// adjacência.
    pub fn rebuild_session_aggregates(
        &self,
        session_id: Uuid,
    ) -> Result<Vec<SessionAggregate>, DomainError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(|e| map_sqlite_err(&e))?;

        let intervals: Vec<ActivityInterval> = {
            let mut stmt = tx
                .prepare(
                    "SELECT id, session_id, app_id, start_ms, end_ms, state, quality
                     FROM activity_intervals
                     WHERE session_id = ?1
                     ORDER BY start_ms ASC",
                )
                .map_err(|e| map_sqlite_err(&e))?;
            let rows = stmt
                .query_map([session_id.as_hyphenated().to_string()], |row| {
                    let id_str: String = row.get(0)?;
                    let session_str: String = row.get(1)?;
                    let app_str: Option<String> = row.get(2)?;
                    let start_ms: i64 = row.get(3)?;
                    let end_ms: i64 = row.get(4)?;
                    let state_str: String = row.get(5)?;
                    let state = match state_str.as_str() {
                        "active" => ActivityState::Active,
                        "idle" => ActivityState::Idle,
                        _ => ActivityState::Unobserved,
                    };
                    Ok(ActivityInterval {
                        id: Uuid::parse_str(&id_str).unwrap_or_else(|_| Uuid::nil()),
                        session_id: Uuid::parse_str(&session_str).unwrap_or_else(|_| Uuid::nil()),
                        app_id: app_str
                            .and_then(|s| Uuid::parse_str(&s).ok().map(OpaqueAppId::from_uuid)),
                        start_ms: start_ms.max(0) as u64,
                        end_ms: end_ms.max(0) as u64,
                        state,
                        quality: second_sight_core::ObservationQuality::Observed,
                    })
                })
                .map_err(|e| map_sqlite_err(&e))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| map_sqlite_err(&e))?
        };

        if intervals.is_empty() {
            // Preserva agregados já persistidos quando os intervalos brutos foram
            // removidos pela retenção de 7 dias (`ADR-002`, `AC18`).
            let existing = query_session_aggregates_tx(&tx, session_id)?;
            if !existing.is_empty() {
                tx.commit().map_err(|e| map_sqlite_err(&e))?;
                return Ok(existing);
            }
        }

        // Limpa agregados e pares anteriores desta sessão.
        tx.execute(
            "DELETE FROM session_aggregates WHERE session_id = ?1",
            [session_id.as_hyphenated().to_string()],
        )
        .map_err(|e| map_sqlite_err(&e))?;
        tx.execute(
            "DELETE FROM transition_pairs WHERE session_id = ?1",
            [session_id.as_hyphenated().to_string()],
        )
        .map_err(|e| map_sqlite_err(&e))?;

        let mut agg_map: BTreeMap<Option<OpaqueAppId>, SessionAggregate> = BTreeMap::new();
        let mut pair_map: BTreeMap<(OpaqueAppId, OpaqueAppId), (u64, u64)> = BTreeMap::new();

        let mut prev_active: Option<&ActivityInterval> = None;

        for iv in &intervals {
            let duration = iv.end_ms.saturating_sub(iv.start_ms);
            let entry = agg_map
                .entry(iv.app_id)
                .or_insert_with(|| SessionAggregate {
                    session_id,
                    app_id: iv.app_id,
                    active_ms: 0,
                    idle_ms: 0,
                    unobserved_ms: 0,
                    transitions: 0,
                });

            match iv.state {
                ActivityState::Active => {
                    entry.active_ms = entry.active_ms.saturating_add(duration);
                    if let (Some(prev), Some(to_app)) = (prev_active, iv.app_id) {
                        if let Some(from_app) = prev.app_id {
                            if prev.end_ms == iv.start_ms && from_app != to_app {
                                entry.transitions = entry.transitions.saturating_add(1);
                                let pair = pair_map
                                    .entry((from_app, to_app))
                                    .or_insert((iv.start_ms, 0));
                                pair.1 = pair.1.saturating_add(1);
                            }
                        }
                    }
                    prev_active = Some(iv);
                }
                ActivityState::Idle => {
                    entry.idle_ms = entry.idle_ms.saturating_add(duration);
                    // Qualquer ociosidade quebra a adjacência de transição (AC10).
                    prev_active = None;
                }
                ActivityState::Unobserved => {
                    entry.unobserved_ms = entry.unobserved_ms.saturating_add(duration);
                    // Qualquer lacuna/lock/bloqueio quebra a adjacência (AC10).
                    prev_active = None;
                }
            }
        }

        let aggregates: Vec<SessionAggregate> = agg_map.into_values().collect();
        for agg in &aggregates {
            tx.execute(
                "INSERT INTO session_aggregates (session_id, app_id, active_ms, idle_ms, unobserved_ms, transitions)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    agg.session_id.as_hyphenated().to_string(),
                    agg.app_id.map(|a| a.as_hyphenated()),
                    agg.active_ms as i64,
                    agg.idle_ms as i64,
                    agg.unobserved_ms as i64,
                    agg.transitions as i64,
                ],
            )
            .map_err(|e| map_sqlite_err(&e))?;
        }

        for ((from_app_id, to_app_id), (window_start_ms, count)) in pair_map {
            tx.execute(
                "INSERT INTO transition_pairs (session_id, from_app_id, to_app_id, window_start_ms, count)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    session_id.as_hyphenated().to_string(),
                    from_app_id.as_hyphenated(),
                    to_app_id.as_hyphenated(),
                    window_start_ms as i64,
                    count as i64,
                ],
            )
            .map_err(|e| map_sqlite_err(&e))?;
        }

        tx.commit().map_err(|e| map_sqlite_err(&e))?;
        Ok(aggregates)
    }

    /// Retorna os agregados já persistidos de uma sessão sem recomputar nem
    /// apagar linhas quando `activity_intervals` expirou (`ADR-002`, `AC18`).
    pub fn get_session_aggregates(
        &self,
        session_id: Uuid,
    ) -> Result<Vec<SessionAggregate>, DomainError> {
        let conn = self.lock_conn()?;
        query_session_aggregates_conn(&conn, session_id)
    }

    /// Lista os pares de transição agregados de uma sessão.
    pub fn list_transition_pairs(
        &self,
        session_id: Uuid,
    ) -> Result<Vec<TransitionPair>, DomainError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT session_id, from_app_id, to_app_id, window_start_ms, count
                 FROM transition_pairs
                 WHERE session_id = ?1
                 ORDER BY window_start_ms ASC",
            )
            .map_err(|e| map_sqlite_err(&e))?;
        let rows = stmt
            .query_map([session_id.as_hyphenated().to_string()], |row| {
                let s_str: String = row.get(0)?;
                let f_str: String = row.get(1)?;
                let t_str: String = row.get(2)?;
                let window_start_ms: i64 = row.get(3)?;
                let count: i64 = row.get(4)?;
                Ok(TransitionPair {
                    session_id: Uuid::parse_str(&s_str).unwrap_or_else(|_| Uuid::nil()),
                    from_app_id: OpaqueAppId::from_uuid(
                        Uuid::parse_str(&f_str).unwrap_or_else(|_| Uuid::nil()),
                    ),
                    to_app_id: OpaqueAppId::from_uuid(
                        Uuid::parse_str(&t_str).unwrap_or_else(|_| Uuid::nil()),
                    ),
                    window_start_ms: window_start_ms.max(0) as u64,
                    count: count.max(0) as u64,
                })
            })
            .map_err(|e| map_sqlite_err(&e))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| map_sqlite_err(&e))
    }
}

fn map_session_aggregate_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<SessionAggregate> {
    let s_str: String = row.get(0)?;
    let a_str: Option<String> = row.get(1)?;
    let active_ms: i64 = row.get(2)?;
    let idle_ms: i64 = row.get(3)?;
    let unobserved_ms: i64 = row.get(4)?;
    let transitions: i64 = row.get(5)?;
    Ok(SessionAggregate {
        session_id: Uuid::parse_str(&s_str).unwrap_or_else(|_| Uuid::nil()),
        app_id: a_str.and_then(|s| Uuid::parse_str(&s).ok().map(OpaqueAppId::from_uuid)),
        active_ms: active_ms.max(0) as u64,
        idle_ms: idle_ms.max(0) as u64,
        unobserved_ms: unobserved_ms.max(0) as u64,
        transitions: transitions.max(0) as u64,
    })
}

fn query_session_aggregates_conn(
    conn: &rusqlite::Connection,
    session_id: Uuid,
) -> Result<Vec<SessionAggregate>, DomainError> {
    let mut stmt = conn
        .prepare(
            "SELECT session_id, app_id, active_ms, idle_ms, unobserved_ms, transitions
             FROM session_aggregates
             WHERE session_id = ?1",
        )
        .map_err(|e| map_sqlite_err(&e))?;
    let rows = stmt
        .query_map(
            [session_id.as_hyphenated().to_string()],
            map_session_aggregate_row,
        )
        .map_err(|e| map_sqlite_err(&e))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| map_sqlite_err(&e))
}

fn query_session_aggregates_tx(
    tx: &rusqlite::Transaction<'_>,
    session_id: Uuid,
) -> Result<Vec<SessionAggregate>, DomainError> {
    let mut stmt = tx
        .prepare(
            "SELECT session_id, app_id, active_ms, idle_ms, unobserved_ms, transitions
             FROM session_aggregates
             WHERE session_id = ?1",
        )
        .map_err(|e| map_sqlite_err(&e))?;
    let rows = stmt
        .query_map(
            [session_id.as_hyphenated().to_string()],
            map_session_aggregate_row,
        )
        .map_err(|e| map_sqlite_err(&e))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| map_sqlite_err(&e))
}

impl ReportService for Storage {
    fn get_aggregates(
        &self,
        from_utc: &str,
        to_utc: &str,
        app_filter: Option<OpaqueAppId>,
    ) -> Result<Vec<SessionAggregate>, DomainError> {
        let conn = self.lock_conn()?;
        let app_str = app_filter.map(|a| a.as_hyphenated());

        let mut stmt = conn
            .prepare(
                "SELECT a.session_id, a.app_id, a.active_ms, a.idle_ms, a.unobserved_ms, a.transitions
                 FROM session_aggregates a
                 INNER JOIN sessions s ON s.id = a.session_id
                 WHERE s.started_at >= ?1
                   AND s.started_at <= ?2
                   AND (?3 IS NULL OR a.app_id = ?3)
                 ORDER BY s.started_at ASC",
            )
            .map_err(|e| map_sqlite_err(&e))?;

        let rows = stmt
            .query_map(
                params![from_utc, to_utc, app_str],
                map_session_aggregate_row,
            )
            .map_err(|e| map_sqlite_err(&e))?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| map_sqlite_err(&e))
    }
}
