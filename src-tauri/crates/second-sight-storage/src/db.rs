//! Conexão SQLite WAL, pragmas obrigatórios e CRUD de domínio (`ADR-002`).

use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use second_sight_core::{
    classify_app, normalize_app_key, ActivityInterval, ActivityState, AppClassification,
    AppProfile, ConsentMode, ConsentRecord, DomainError, FeedbackVerdict, HardDenyList,
    ObservationQuality, OpaqueAppId, Opportunity, OpportunityConfidence, OpportunityStatus,
    SessionState, StopReason,
};
use uuid::Uuid;

use crate::acl::{apply_user_only_acl, default_db_path};
use crate::error::{map_io_err, map_sqlite_err};
use crate::migrations::{run_migrations, verify_domain_tables, verify_required_triggers};

/// Registro persistido de sessão (`sessions`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSession {
    pub id: Uuid,
    pub consent_id: Uuid,
    pub state: SessionState,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub planned_ms: u64,
    pub last_heartbeat_ms: u64,
    pub stop_reason: Option<StopReason>,
}

/// Entrada redigida de auditoria de privacidade (`privacy_audit`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivacyAuditEntry {
    pub id: Uuid,
    pub action: String,
    pub result: String,
    pub timestamp: String,
    pub policy_version: String,
}

/// Revisão/feedback de oportunidade persistida entre reinicializações (`AC12`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedOpportunityReview {
    pub opportunity_id: Uuid,
    pub session_id: Uuid,
    pub rule_key: String,
    pub rule_version: u32,
    pub hypothesis: String,
    pub confidence: String,
    pub status: String,
    pub verdict: FeedbackVerdict,
    pub note: Option<String>,
    pub updated_at: String,
}

/// Armazenamento local SQLite WAL protegido por mutex interno (`Send + Sync`).
pub struct Storage {
    pub(crate) conn: Mutex<Connection>,
}

impl Storage {
    /// Abre o banco no caminho padrão `%LOCALAPPDATA%\SecondSight\data\second_sight.db`.
    pub fn open_default() -> Result<Self, DomainError> {
        let path = default_db_path()?;
        Self::open(&path)
    }

    /// Abre (ou cria) o banco no caminho indicado, aplicando ACL no diretório pai,
    /// configurando/verificando os pragmas de segurança e rodando migrações.
    pub fn open(db_path: &Path) -> Result<Self, DomainError> {
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| map_io_err(&e))?;
                apply_user_only_acl(parent)?;
            }
        }

        let mut conn = Connection::open(db_path).map_err(|e| map_sqlite_err(&e))?;
        apply_and_verify_pragmas(&conn, true)?;
        run_migrations(&mut conn)?;
        verify_domain_tables(&conn)?;
        verify_required_triggers(&conn)?;

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Abre banco SQLite em memória (para testes unitários e de integração rápidos).
    pub fn open_in_memory() -> Result<Self, DomainError> {
        let mut conn = Connection::open_in_memory().map_err(|e| map_sqlite_err(&e))?;
        apply_and_verify_pragmas(&conn, false)?;
        run_migrations(&mut conn)?;
        verify_domain_tables(&conn)?;
        verify_required_triggers(&conn)?;

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub(crate) fn lock_conn(&self) -> Result<MutexGuard<'_, Connection>, DomainError> {
        self.conn
            .lock()
            .map_err(|_| DomainError::storage_full("mutex de armazenamento corrompido"))
    }

    // -------------------------------------------------------------------------
    // App profiles
    // -------------------------------------------------------------------------

    /// Insere ou atualiza um perfil de aplicativo permitido (`app_profiles`).
    ///
    /// Defesa em profundidade: valida `app_key` via `normalize_app_key` e
    /// `HardDenyList`, rejeitando caminhos, URLs e apps bloqueados mesmo que
    /// chamados diretamente fora do `PolicyEngine`.
    pub fn upsert_app_profile(&self, profile: &AppProfile) -> Result<(), DomainError> {
        let normalized_key = validate_app_key_for_storage(&profile.app_key)?;
        let sanitized_label = validate_app_label_for_storage(&profile.label)?;
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO app_profiles (id, app_key, label, consent_scope, enabled, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                 app_key = excluded.app_key,
                 label = excluded.label,
                 consent_scope = excluded.consent_scope,
                 enabled = excluded.enabled",
            params![
                profile.id.as_hyphenated(),
                normalized_key,
                sanitized_label,
                consent_mode_to_str(profile.consent_scope),
                i64::from(profile.enabled),
                profile.created_at,
            ],
        )
        .map_err(|e| map_sqlite_err(&e))?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Consent records + consent_apps
    // -------------------------------------------------------------------------

    /// Persiste um registro de consentimento e suas associações em `consent_apps`.
    pub fn insert_consent_record(&self, record: &ConsentRecord) -> Result<(), DomainError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(|e| map_sqlite_err(&e))?;

        tx.execute(
            "INSERT INTO consent_records (id, scope_version, mode, approved_at, expires_at, revoked_at, policy_version)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                record.id.as_hyphenated().to_string(),
                i64::from(record.scope_version),
                consent_mode_to_str(record.mode),
                record.approved_at,
                record.expires_at,
                record.revoked_at,
                record.policy_version,
            ],
        )
        .map_err(|e| map_sqlite_err(&e))?;

        for app_id in &record.allowed_app_ids {
            tx.execute(
                "INSERT OR IGNORE INTO consent_apps (consent_id, app_id) VALUES (?1, ?2)",
                params![
                    record.id.as_hyphenated().to_string(),
                    app_id.as_hyphenated()
                ],
            )
            .map_err(|e| map_sqlite_err(&e))?;
        }

        tx.commit().map_err(|e| map_sqlite_err(&e))?;
        Ok(())
    }

    /// Insere um registro de consentimento de forma idempotente (`INSERT OR IGNORE`),
    /// reutilizando o registro caso já exista (ex.: reseed da demo após exclusão por sessão).
    pub fn ensure_consent_record(&self, record: &ConsentRecord) -> Result<(), DomainError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(|e| map_sqlite_err(&e))?;

        let inserted = tx
            .execute(
                "INSERT OR IGNORE INTO consent_records (id, scope_version, mode, approved_at, expires_at, revoked_at, policy_version)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    record.id.as_hyphenated().to_string(),
                    i64::from(record.scope_version),
                    consent_mode_to_str(record.mode),
                    record.approved_at,
                    record.expires_at,
                    record.revoked_at,
                    record.policy_version,
                ],
            )
            .map_err(|e| map_sqlite_err(&e))?;

        if inserted > 0 {
            for app_id in &record.allowed_app_ids {
                tx.execute(
                    "INSERT OR IGNORE INTO consent_apps (consent_id, app_id) VALUES (?1, ?2)",
                    params![
                        record.id.as_hyphenated().to_string(),
                        app_id.as_hyphenated()
                    ],
                )
                .map_err(|e| map_sqlite_err(&e))?;
            }
        }

        tx.commit().map_err(|e| map_sqlite_err(&e))?;
        Ok(())
    }

    /// Atualiza apenas `started_at` e `ended_at` de uma sessão existente, preservando
    /// integralmente `opportunities` e `feedback` vinculados a ela.
    pub fn touch_session_timestamps(
        &self,
        session_id: Uuid,
        started_at: &str,
        ended_at: Option<&str>,
    ) -> Result<(), DomainError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE sessions SET started_at = ?1, ended_at = ?2 WHERE id = ?3",
            params![started_at, ended_at, session_id.as_hyphenated().to_string()],
        )
        .map_err(|e| map_sqlite_err(&e))?;
        Ok(())
    }

    /// Cria uma nova sessão em `sessions`.
    pub fn create_session(&self, session: &StoredSession) -> Result<(), DomainError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO sessions (id, consent_id, state, started_at, ended_at, planned_ms, last_heartbeat_ms, stop_reason)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                session.id.as_hyphenated().to_string(),
                session.consent_id.as_hyphenated().to_string(),
                session_state_to_str(session.state),
                session.started_at,
                session.ended_at,
                session.planned_ms as i64,
                session.last_heartbeat_ms as i64,
                session.stop_reason.map(stop_reason_to_str),
            ],
        )
        .map_err(|e| map_sqlite_err(&e))?;
        Ok(())
    }

    /// Atualiza o heartbeat monotônico de uma sessão.
    pub fn update_session_heartbeat(
        &self,
        session_id: Uuid,
        heartbeat_ms: u64,
    ) -> Result<(), DomainError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE sessions SET last_heartbeat_ms = ?1 WHERE id = ?2",
            params![heartbeat_ms as i64, session_id.as_hyphenated().to_string()],
        )
        .map_err(|e| map_sqlite_err(&e))?;
        Ok(())
    }

    /// Fecha uma sessão gravando estado final, timestamp UTC e motivo.
    pub fn close_session(
        &self,
        session_id: Uuid,
        final_state: SessionState,
        ended_at: &str,
        stop_reason: StopReason,
    ) -> Result<(), DomainError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE sessions
             SET state = ?1, ended_at = ?2, stop_reason = ?3
             WHERE id = ?4",
            params![
                session_state_to_str(final_state),
                ended_at,
                stop_reason_to_str(stop_reason),
                session_id.as_hyphenated().to_string(),
            ],
        )
        .map_err(|e| map_sqlite_err(&e))?;
        Ok(())
    }

    /// Recupera sessão aberta após crash encerrando em `last_heartbeat_ms` com
    /// `stop_reason = 'crash_recovered'`, em transação única e sem inventar
    /// atividade após o heartbeat (`AC09`).
    pub fn recover_open_session(
        &self,
        session_id: Uuid,
        last_heartbeat_ms: u64,
    ) -> Result<StoredSession, DomainError> {
        let sid = session_id.as_hyphenated().to_string();
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(|e| map_sqlite_err(&e))?;

        let row: Option<(String, i64)> = tx
            .query_row(
                "SELECT started_at, last_heartbeat_ms
                 FROM sessions
                 WHERE id = ?1 AND ended_at IS NULL",
                [&sid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|e| map_sqlite_err(&e))?;

        let (started_at, stored_hb_ms) =
            row.ok_or_else(|| DomainError::invalid_input("sessão não encontrada ou já encerrada"))?;

        let start_epoch_secs = parse_utc_iso_to_epoch_secs(&started_at)
            .ok_or_else(|| DomainError::invalid_input("timestamp started_at inválido na sessão"))?;
        let effective_hb_ms = (stored_hb_ms.max(0) as u64).max(last_heartbeat_ms);
        let ended_at = epoch_secs_to_utc_iso(
            start_epoch_secs.saturating_add((effective_hb_ms / 1_000) as i64),
        );

        tx.execute(
            "UPDATE sessions
             SET state = 'OFF',
                 ended_at = ?1,
                 last_heartbeat_ms = ?2,
                 stop_reason = 'crash_recovered'
             WHERE id = ?3 AND ended_at IS NULL",
            params![ended_at, effective_hb_ms as i64, &sid],
        )
        .map_err(|e| map_sqlite_err(&e))?;

        // Remove qualquer intervalo que porventura ultrapasse o último heartbeat válido.
        tx.execute(
            "DELETE FROM activity_intervals
             WHERE session_id = ?1 AND start_ms >= ?2",
            params![&sid, effective_hb_ms as i64],
        )
        .map_err(|e| map_sqlite_err(&e))?;
        tx.execute(
            "UPDATE activity_intervals
             SET end_ms = ?1
             WHERE session_id = ?2 AND end_ms > ?1",
            params![effective_hb_ms as i64, &sid],
        )
        .map_err(|e| map_sqlite_err(&e))?;

        let recovered = tx
            .query_row(
                "SELECT id, consent_id, state, started_at, ended_at, planned_ms, last_heartbeat_ms, stop_reason
                 FROM sessions WHERE id = ?1",
                [&sid],
                map_session_row,
            )
            .optional()
            .map_err(|e| map_sqlite_err(&e))?
            .ok_or_else(|| DomainError::invalid_input("sessão não encontrada após recuperação"))?;

        tx.commit().map_err(|e| map_sqlite_err(&e))?;
        Ok(recovered)
    }

    /// Obtém uma sessão por ID.
    pub fn get_session(&self, session_id: Uuid) -> Result<Option<StoredSession>, DomainError> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT id, consent_id, state, started_at, ended_at, planned_ms, last_heartbeat_ms, stop_reason
             FROM sessions WHERE id = ?1",
            [session_id.as_hyphenated().to_string()],
            map_session_row,
        )
        .optional()
        .map_err(|e| map_sqlite_err(&e))
    }

    /// Lista todas as sessões ordenadas da mais recente para a mais antiga.
    pub fn list_sessions(&self) -> Result<Vec<StoredSession>, DomainError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, consent_id, state, started_at, ended_at, planned_ms, last_heartbeat_ms, stop_reason
                 FROM sessions ORDER BY started_at DESC",
            )
            .map_err(|e| map_sqlite_err(&e))?;
        let rows = stmt
            .query_map([], map_session_row)
            .map_err(|e| map_sqlite_err(&e))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| map_sqlite_err(&e))
    }

    // -------------------------------------------------------------------------
    // Activity intervals
    // -------------------------------------------------------------------------

    /// Persiste um lote de intervalos validados em transação.
    pub fn insert_intervals(&self, intervals: &[ActivityInterval]) -> Result<(), DomainError> {
        if intervals.is_empty() {
            return Ok(());
        }
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(|e| map_sqlite_err(&e))?;
        {
            let mut stmt = tx
                .prepare_cached(
                    "INSERT INTO activity_intervals (id, session_id, app_id, start_ms, end_ms, state, quality)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                )
                .map_err(|e| map_sqlite_err(&e))?;

            for iv in intervals {
                if iv.end_ms <= iv.start_ms {
                    return Err(DomainError::invalid_input(
                        "intervalo inválido: end_ms deve ser maior que start_ms",
                    ));
                }
                if iv.state == ActivityState::Unobserved && iv.app_id.is_some() {
                    return Err(DomainError::denied_scope(
                        "intervalo não observado não pode conter app_id",
                    ));
                }
                stmt.execute(params![
                    iv.id.as_hyphenated().to_string(),
                    iv.session_id.as_hyphenated().to_string(),
                    iv.app_id.map(|a| a.as_hyphenated()),
                    iv.start_ms as i64,
                    iv.end_ms as i64,
                    activity_state_to_str(iv.state),
                    observation_quality_to_str(iv.quality),
                ])
                .map_err(|e| map_sqlite_err(&e))?;
            }
        }

        tx.commit().map_err(|e| map_sqlite_err(&e))?;
        Ok(())
    }

    /// Lista todos os intervalos de uma sessão ordenados por `start_ms`.
    pub fn list_intervals(&self, session_id: Uuid) -> Result<Vec<ActivityInterval>, DomainError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, session_id, app_id, start_ms, end_ms, state, quality
                 FROM activity_intervals
                 WHERE session_id = ?1
                 ORDER BY start_ms ASC",
            )
            .map_err(|e| map_sqlite_err(&e))?;
        let rows = stmt
            .query_map([session_id.as_hyphenated().to_string()], map_interval_row)
            .map_err(|e| map_sqlite_err(&e))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| map_sqlite_err(&e))
    }

    /// Retorna os IDs de sessões que possuem linhas em `activity_intervals`,
    /// mas ainda não possuem agregados materializados em `session_aggregates`.
    pub fn list_sessions_missing_aggregates(&self) -> Result<Vec<Uuid>, DomainError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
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
            )
            .map_err(|e| map_sqlite_err(&e))?;
        let rows = stmt
            .query_map([], |row| {
                let id_str: String = row.get(0)?;
                Ok(Uuid::parse_str(&id_str).unwrap_or_else(|_| Uuid::nil()))
            })
            .map_err(|e| map_sqlite_err(&e))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| map_sqlite_err(&e))
    }

    /// Retorna `(intervals_count, aggregates_count)` diretamente via `SELECT COUNT(*)`
    /// sem hidratar linhas individuais.
    pub fn count_activity_intervals_and_aggregates(&self) -> Result<(u64, u64), DomainError> {
        let conn = self.lock_conn()?;
        let (intervals_count, aggregates_count): (i64, i64) = conn
            .query_row(
                "SELECT
                     (SELECT COUNT(*) FROM activity_intervals),
                     (SELECT COUNT(*) FROM session_aggregates)",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(|e| map_sqlite_err(&e))?;
        Ok((
            intervals_count.max(0) as u64,
            aggregates_count.max(0) as u64,
        ))
    }

    // -------------------------------------------------------------------------
    // Settings & Privacy Audit
    // -------------------------------------------------------------------------

    /// Salva ou atualiza uma configuração simples (sem segredos).
    pub fn set_setting(&self, key: &str, typed_value: &str) -> Result<(), DomainError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO settings (key, typed_value, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET
                 typed_value = excluded.typed_value,
                 updated_at = excluded.updated_at",
            params![key, typed_value, current_utc_iso()],
        )
        .map_err(|e| map_sqlite_err(&e))?;
        Ok(())
    }

    /// Lê uma configuração por chave.
    pub fn get_setting(&self, key: &str) -> Result<Option<String>, DomainError> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT typed_value FROM settings WHERE key = ?1",
            [key],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| map_sqlite_err(&e))
    }

    /// Registra entrada redigida na trilha `privacy_audit` (sem nomes excluídos).
    ///
    /// Exige que `action` e `result` sejam tokens curtos `[a-z0-9_]` (1..=64 chars).
    pub fn append_privacy_audit(
        &self,
        action: &str,
        result: &str,
        policy_version: &str,
    ) -> Result<Uuid, DomainError> {
        if !is_valid_audit_token(action)
            || !is_valid_audit_token(result)
            || !is_valid_policy_version(policy_version)
        {
            return Err(DomainError::invalid_input(
                "campos de auditoria devem usar apenas tokens permitidos",
            ));
        }
        let id = Uuid::new_v4();
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO privacy_audit (id, action, result, timestamp, policy_version)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                id.as_hyphenated().to_string(),
                action,
                result,
                current_utc_iso(),
                policy_version,
            ],
        )
        .map_err(|e| map_sqlite_err(&e))?;
        Ok(id)
    }

    /// Lista entradas redigidas de `privacy_audit`.
    pub fn list_privacy_audit(&self) -> Result<Vec<PrivacyAuditEntry>, DomainError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, action, result, timestamp, policy_version
                 FROM privacy_audit ORDER BY timestamp DESC",
            )
            .map_err(|e| map_sqlite_err(&e))?;
        let rows = stmt
            .query_map([], |row| {
                let id_str: String = row.get(0)?;
                let id = Uuid::parse_str(&id_str).unwrap_or_else(|_| Uuid::nil());
                Ok(PrivacyAuditEntry {
                    id,
                    action: row.get(1)?,
                    result: row.get(2)?,
                    timestamp: row.get(3)?,
                    policy_version: row.get(4)?,
                })
            })
            .map_err(|e| map_sqlite_err(&e))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| map_sqlite_err(&e))
    }

    /// Lista as `limit` entradas redigidas mais recentes de `privacy_audit`.
    pub fn list_privacy_audit_recent(
        &self,
        limit: usize,
    ) -> Result<Vec<PrivacyAuditEntry>, DomainError> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, action, result, timestamp, policy_version
                 FROM privacy_audit
                 ORDER BY timestamp DESC
                 LIMIT ?1",
            )
            .map_err(|e| map_sqlite_err(&e))?;
        let limit_i64 = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows = stmt
            .query_map([limit_i64], |row| {
                let id_str: String = row.get(0)?;
                let id = Uuid::parse_str(&id_str).unwrap_or_else(|_| Uuid::nil());
                Ok(PrivacyAuditEntry {
                    id,
                    action: row.get(1)?,
                    result: row.get(2)?,
                    timestamp: row.get(3)?,
                    policy_version: row.get(4)?,
                })
            })
            .map_err(|e| map_sqlite_err(&e))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| map_sqlite_err(&e))
    }

    // -------------------------------------------------------------------------
    // Opportunity reviews & feedback (`AC12`)
    // -------------------------------------------------------------------------

    /// Persiste a revisão/feedback de uma oportunidade nas tabelas existentes
    /// (`rule_versions`, `opportunities`, `feedback`) sem alterar evidências brutas.
    pub fn persist_opportunity_review(
        &self,
        opp: &Opportunity,
        verdict: FeedbackVerdict,
        note: Option<&str>,
    ) -> Result<(), DomainError> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction().map_err(|e| map_sqlite_err(&e))?;

        let new_rv_id = Uuid::new_v4().as_hyphenated().to_string();
        tx.execute(
            "INSERT OR IGNORE INTO rule_versions (id, rule_key, version, parameters_json, enabled)
             VALUES (?1, ?2, ?3, '{}', 1)",
            params![new_rv_id, opp.rule_key, i64::from(opp.rule_version)],
        )
        .map_err(|e| map_sqlite_err(&e))?;

        let rule_version_id: String = tx
            .query_row(
                "SELECT id FROM rule_versions WHERE rule_key = ?1 AND version = ?2",
                params![opp.rule_key, i64::from(opp.rule_version)],
                |row| row.get(0),
            )
            .map_err(|e| map_sqlite_err(&e))?;

        let opp_id = opp.id.as_hyphenated().to_string();
        let sess_id = opp.session_id.as_hyphenated().to_string();
        let confidence = opportunity_confidence_to_str(opp.confidence);
        let status = opportunity_status_to_str(opp.status);

        tx.execute(
            "INSERT INTO opportunities (id, rule_version_id, session_id, kind, hypothesis, confidence, status, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                 hypothesis = excluded.hypothesis,
                 confidence = excluded.confidence,
                 status = excluded.status",
            params![
                opp_id,
                rule_version_id,
                sess_id,
                opp.kind,
                opp.hypothesis,
                confidence,
                status,
                opp.created_at,
            ],
        )
        .map_err(|e| map_sqlite_err(&e))?;

        let now = current_utc_iso();
        tx.execute(
            "INSERT INTO feedback (opportunity_id, verdict, note, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(opportunity_id) DO UPDATE SET
                 verdict = excluded.verdict,
                 note = excluded.note,
                 updated_at = excluded.updated_at",
            params![opp_id, feedback_verdict_to_str(verdict), note, now],
        )
        .map_err(|e| map_sqlite_err(&e))?;

        tx.commit().map_err(|e| map_sqlite_err(&e))?;
        Ok(())
    }

    /// Lista todas as revisões de oportunidades persistidas no banco local.
    pub fn list_persisted_reviews(&self) -> Result<Vec<PersistedOpportunityReview>, DomainError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT o.id, o.session_id, rv.rule_key, rv.version, o.hypothesis,
                        o.confidence, o.status, f.verdict, f.note, f.updated_at
                 FROM opportunities o
                 INNER JOIN rule_versions rv ON rv.id = o.rule_version_id
                 INNER JOIN feedback f ON f.opportunity_id = o.id
                 ORDER BY f.updated_at DESC",
            )
            .map_err(|e| map_sqlite_err(&e))?;

        let rows = stmt
            .query_map([], |row| {
                let opp_str: String = row.get(0)?;
                let sess_str: String = row.get(1)?;
                let rule_key: String = row.get(2)?;
                let rule_version: i64 = row.get(3)?;
                let hypothesis: String = row.get(4)?;
                let confidence: String = row.get(5)?;
                let status: String = row.get(6)?;
                let verdict_str: String = row.get(7)?;
                let note: Option<String> = row.get(8)?;
                let updated_at: String = row.get(9)?;

                Ok(PersistedOpportunityReview {
                    opportunity_id: Uuid::parse_str(&opp_str).unwrap_or_else(|_| Uuid::nil()),
                    session_id: Uuid::parse_str(&sess_str).unwrap_or_else(|_| Uuid::nil()),
                    rule_key,
                    rule_version: rule_version.max(1) as u32,
                    hypothesis,
                    confidence,
                    status,
                    verdict: parse_feedback_verdict(&verdict_str),
                    note,
                    updated_at,
                })
            })
            .map_err(|e| map_sqlite_err(&e))?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| map_sqlite_err(&e))
    }
}

/// Aplica e verifica os pragmas obrigatórios de integridade e privacidade (`ADR-002`).
pub fn apply_and_verify_pragmas(conn: &Connection, file_backed: bool) -> Result<(), DomainError> {
    if file_backed {
        let journal_mode: String = conn
            .query_row("PRAGMA journal_mode = WAL;", [], |row| row.get(0))
            .map_err(|e| map_sqlite_err(&e))?;
        if !journal_mode.eq_ignore_ascii_case("wal") {
            return Err(DomainError::storage_full(
                "não foi possível ativar modo WAL no SQLite",
            ));
        }
    }

    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA secure_delete = ON;
         PRAGMA busy_timeout = 5000;",
    )
    .map_err(|e| map_sqlite_err(&e))?;

    let fk_enabled: i64 = conn
        .query_row("PRAGMA foreign_keys;", [], |row| row.get(0))
        .map_err(|e| map_sqlite_err(&e))?;
    if fk_enabled != 1 {
        return Err(DomainError::policy_unavailable(
            "foreign_keys obrigatório não pôde ser habilitado",
        ));
    }

    let secure_delete: i64 = conn
        .query_row("PRAGMA secure_delete;", [], |row| row.get(0))
        .map_err(|e| map_sqlite_err(&e))?;
    if secure_delete != 1 {
        return Err(DomainError::policy_unavailable(
            "secure_delete obrigatório não pôde ser habilitado",
        ));
    }

    let busy_timeout: i64 = conn
        .query_row("PRAGMA busy_timeout;", [], |row| row.get(0))
        .map_err(|e| map_sqlite_err(&e))?;
    if busy_timeout < 5_000 {
        return Err(DomainError::policy_unavailable(
            "busy_timeout mínimo obrigatório não pôde ser habilitado",
        ));
    }

    Ok(())
}

fn validate_app_key_for_storage(raw: &str) -> Result<String, DomainError> {
    if raw.is_empty()
        || raw.len() > 128
        || raw.contains(['/', '\\', ':', '?', '#', '@'])
        || raw.chars().any(char::is_whitespace)
    {
        return Err(DomainError::denied_scope(
            "chave de aplicativo inválida ou não permitida",
        ));
    }
    let normalized = normalize_app_key(raw).ok_or_else(|| {
        DomainError::denied_scope("chave de aplicativo inválida ou não permitida")
    })?;
    if HardDenyList::is_denied(&normalized)
        || HardDenyList::is_denied(raw)
        || classify_app(&normalized) != AppClassification::KnownSafe
    {
        return Err(DomainError::denied_scope(
            "aplicativo bloqueado ou com classificação incerta negado pela política",
        ));
    }
    Ok(normalized)
}

fn validate_app_label_for_storage(label: &str) -> Result<String, DomainError> {
    if label.len() > 64 || label.chars().any(char::is_control) {
        return Err(DomainError::denied_scope(
            "rótulo de aplicativo inválido ou com caracteres proibidos",
        ));
    }
    let trimmed = label.trim();
    if trimmed.is_empty() || trimmed.contains(['/', '\\', ':', '?', '#', '@']) {
        return Err(DomainError::denied_scope(
            "rótulo de aplicativo inválido ou com caracteres proibidos",
        ));
    }
    Ok(trimmed.to_owned())
}

fn is_valid_audit_token(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn is_valid_policy_version(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

// -----------------------------------------------------------------------------
// Row mappers & enum conversions
// -----------------------------------------------------------------------------

fn map_session_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredSession> {
    let id_str: String = row.get(0)?;
    let consent_str: String = row.get(1)?;
    let state_str: String = row.get(2)?;
    let started_at: String = row.get(3)?;
    let ended_at: Option<String> = row.get(4)?;
    let planned_ms: i64 = row.get(5)?;
    let last_heartbeat_ms: i64 = row.get(6)?;
    let stop_reason_str: Option<String> = row.get(7)?;

    Ok(StoredSession {
        id: Uuid::parse_str(&id_str).unwrap_or_else(|_| Uuid::nil()),
        consent_id: Uuid::parse_str(&consent_str).unwrap_or_else(|_| Uuid::nil()),
        state: parse_session_state(&state_str),
        started_at,
        ended_at,
        planned_ms: planned_ms.max(0) as u64,
        last_heartbeat_ms: last_heartbeat_ms.max(0) as u64,
        stop_reason: stop_reason_str.as_deref().and_then(parse_stop_reason),
    })
}

fn map_interval_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ActivityInterval> {
    let id_str: String = row.get(0)?;
    let session_str: String = row.get(1)?;
    let app_str: Option<String> = row.get(2)?;
    let start_ms: i64 = row.get(3)?;
    let end_ms: i64 = row.get(4)?;
    let state_str: String = row.get(5)?;
    let quality_str: String = row.get(6)?;

    let app_id = app_str.and_then(|s| Uuid::parse_str(&s).ok().map(OpaqueAppId::from_uuid));

    Ok(ActivityInterval {
        id: Uuid::parse_str(&id_str).unwrap_or_else(|_| Uuid::nil()),
        session_id: Uuid::parse_str(&session_str).unwrap_or_else(|_| Uuid::nil()),
        app_id,
        start_ms: start_ms.max(0) as u64,
        end_ms: end_ms.max(0) as u64,
        state: parse_activity_state(&state_str),
        quality: parse_observation_quality(&quality_str),
    })
}

pub(crate) fn consent_mode_to_str(mode: ConsentMode) -> &'static str {
    match mode {
        ConsentMode::Off => "OFF",
        ConsentMode::Metadata => "METADATA",
        ConsentMode::OnDemand => "ON_DEMAND",
    }
}

pub(crate) fn session_state_to_str(state: SessionState) -> &'static str {
    match state {
        SessionState::Off => "OFF",
        SessionState::ConsentPending => "CONSENT_PENDING",
        SessionState::ActiveMetadata => "ACTIVE_METADATA",
        SessionState::Paused => "PAUSED",
        SessionState::Stopping => "STOPPING",
        SessionState::SafeOff => "SAFE_OFF",
    }
}

fn parse_session_state(s: &str) -> SessionState {
    match s {
        "CONSENT_PENDING" => SessionState::ConsentPending,
        "ACTIVE_METADATA" => SessionState::ActiveMetadata,
        "PAUSED" => SessionState::Paused,
        "STOPPING" => SessionState::Stopping,
        "SAFE_OFF" => SessionState::SafeOff,
        _ => SessionState::Off,
    }
}

pub(crate) fn activity_state_to_str(state: ActivityState) -> &'static str {
    match state {
        ActivityState::Active => "active",
        ActivityState::Idle => "idle",
        ActivityState::Unobserved => "unobserved",
    }
}

fn parse_activity_state(s: &str) -> ActivityState {
    match s {
        "active" => ActivityState::Active,
        "idle" => ActivityState::Idle,
        _ => ActivityState::Unobserved,
    }
}

pub(crate) fn observation_quality_to_str(quality: ObservationQuality) -> &'static str {
    match quality {
        ObservationQuality::Observed => "observed",
        ObservationQuality::EstimatedIdle => "estimated_idle",
        ObservationQuality::Gap => "gap",
        ObservationQuality::Recovered => "recovered",
    }
}

fn parse_observation_quality(s: &str) -> ObservationQuality {
    match s {
        "observed" => ObservationQuality::Observed,
        "estimated_idle" => ObservationQuality::EstimatedIdle,
        "recovered" => ObservationQuality::Recovered,
        _ => ObservationQuality::Gap,
    }
}

pub(crate) fn stop_reason_to_str(reason: StopReason) -> &'static str {
    match reason {
        StopReason::UserStopped => "user_stopped",
        StopReason::Expired => "expired",
        StopReason::SessionLocked => "session_locked",
        StopReason::SystemSuspended => "system_suspended",
        StopReason::Logoff => "logoff",
        StopReason::SessionDisconnected => "session_disconnected",
        StopReason::PolicyFailure => "policy_failure",
        StopReason::IndicatorFailure => "indicator_failure",
        StopReason::SensorError => "sensor_error",
        StopReason::CrashRecovered => "crash_recovered",
        StopReason::ScopeChanged => "scope_changed",
    }
}

fn parse_stop_reason(s: &str) -> Option<StopReason> {
    match s {
        "user_stopped" => Some(StopReason::UserStopped),
        "expired" => Some(StopReason::Expired),
        "session_locked" => Some(StopReason::SessionLocked),
        "system_suspended" => Some(StopReason::SystemSuspended),
        "logoff" => Some(StopReason::Logoff),
        "session_disconnected" => Some(StopReason::SessionDisconnected),
        "policy_failure" => Some(StopReason::PolicyFailure),
        "indicator_failure" => Some(StopReason::IndicatorFailure),
        "sensor_error" => Some(StopReason::SensorError),
        "crash_recovered" => Some(StopReason::CrashRecovered),
        "scope_changed" => Some(StopReason::ScopeChanged),
        _ => None,
    }
}

pub(crate) fn opportunity_confidence_to_str(confidence: OpportunityConfidence) -> &'static str {
    match confidence {
        OpportunityConfidence::Low => "low",
        OpportunityConfidence::Medium => "medium",
        OpportunityConfidence::Confirmed => "confirmed",
    }
}

pub(crate) fn opportunity_status_to_str(status: OpportunityStatus) -> &'static str {
    match status {
        OpportunityStatus::Candidate => "candidate",
        OpportunityStatus::NeedsConfirmation => "needs_confirmation",
        OpportunityStatus::Actionable => "actionable",
        OpportunityStatus::Dismissed => "dismissed",
        OpportunityStatus::Trial => "trial",
        OpportunityStatus::Measured => "measured",
        OpportunityStatus::Archived => "archived",
    }
}

pub(crate) fn feedback_verdict_to_str(verdict: FeedbackVerdict) -> &'static str {
    match verdict {
        FeedbackVerdict::Useful => "useful",
        FeedbackVerdict::NotApplicable => "not_applicable",
        FeedbackVerdict::EditHypothesis => "edit_hypothesis",
        FeedbackVerdict::Dismiss => "dismiss",
    }
}

fn parse_feedback_verdict(s: &str) -> FeedbackVerdict {
    match s {
        "useful" => FeedbackVerdict::Useful,
        "not_applicable" => FeedbackVerdict::NotApplicable,
        "edit_hypothesis" => FeedbackVerdict::EditHypothesis,
        _ => FeedbackVerdict::Dismiss,
    }
}

/// Gera timestamp UTC ISO 8601 (`YYYY-MM-DDTHH:MM:SSZ`) sem dependências externas.
#[must_use]
pub fn current_utc_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    epoch_secs_to_utc_iso(secs)
}

/// Converte segundos desde Unix epoch para ISO 8601 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
#[must_use]
pub fn epoch_secs_to_utc_iso(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let secs_of_day = secs.rem_euclid(86_400);
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    // Algoritmo civil_from_days (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Converte ISO 8601 UTC (`YYYY-MM-DDTHH:MM:SSZ`) para segundos desde Unix epoch.
#[must_use]
pub fn parse_utc_iso_to_epoch_secs(iso: &str) -> Option<i64> {
    let s = iso.trim();
    if s.len() < 19 {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    let month: i64 = s.get(5..7)?.parse().ok()?;
    let day: i64 = s.get(8..10)?.parse().ok()?;
    let hour: i64 = s.get(11..13)?.parse().ok()?;
    let minute: i64 = s.get(14..16)?.parse().ok()?;
    let second: i64 = s.get(17..19)?.parse().ok()?;

    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=59).contains(&second)
    {
        return None;
    }

    // Algoritmo days_from_civil (Howard Hinnant).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;

    Some(days * 86_400 + hour * 3_600 + minute * 60 + second)
}
