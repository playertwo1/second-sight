//! Backup e restauração opt-in com verificação de integridade (`ADR-002`, `AC18`).

use std::path::Path;
use std::time::{Duration, Instant};

use rusqlite::backup::{Backup, StepResult};
use rusqlite::{Connection, OpenFlags};
use second_sight_core::DomainError;

use crate::db::{apply_and_verify_pragmas, Storage};
use crate::error::{map_io_err, map_sqlite_err};
use crate::migrations::{
    run_migrations, verify_domain_tables, verify_domain_tables_for_version,
    verify_required_triggers, verify_required_triggers_for_version, verify_schema_version,
    verify_supported_schema_version, CURRENT_SCHEMA_VERSION,
};

const BACKUP_TIMEOUT: Duration = Duration::from_secs(5);
const BACKUP_PAGES_PER_STEP: i32 = 64;
const BACKUP_SLEEP_INTERVAL: Duration = Duration::from_millis(5);

/// Executa `PRAGMA wal_checkpoint(TRUNCATE);` e retorna `Ok(true)` somente
/// quando `busy == 0 && log == checkpointed` (`AC17`).
pub(crate) fn run_wal_checkpoint_truncate(conn: &Connection) -> Result<bool, DomainError> {
    let (busy, log, checkpointed): (i64, i64, i64) = conn
        .query_row("PRAGMA wal_checkpoint(TRUNCATE);", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .map_err(|e| map_sqlite_err(&e))?;
    Ok(busy == 0 && log == checkpointed)
}

impl Storage {
    /// Cria uma cópia consistente do banco atual em `dest_path` usando a API
    /// online backup do SQLite com timeout e valida integridade na cópia.
    pub fn backup_to(&self, dest_path: &Path) -> Result<(), DomainError> {
        if let Some(parent) = dest_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| map_io_err(&e))?;
            }
        }

        let src = self.lock_conn()?;
        let mut dst = Connection::open(dest_path).map_err(|e| map_sqlite_err(&e))?;

        run_backup_with_timeout(&src, &mut dst, BACKUP_TIMEOUT)?;

        verify_backup_database(&dst)?;
        Ok(())
    }

    /// Valida integralmente o arquivo de backup antes de restaurar sobre a
    /// conexão atual: integridade, chaves estrangeiras, conjunto exato de
    /// tabelas, triggers obrigatórios e versão do schema (`1..=CURRENT_SCHEMA_VERSION`).
    ///
    /// Abre o arquivo de origem em modo somente leitura para nunca modificar o
    /// backup em disco; backups em versões anteriores são migrados em memória
    /// e revalidados no schema atual antes de sobrescrever a conexão de destino.
    pub fn restore_from(&self, src_path: &Path) -> Result<(), DomainError> {
        if !src_path.exists() {
            return Err(DomainError::invalid_input(
                "arquivo de backup não encontrado",
            ));
        }

        let src = Connection::open_with_flags(src_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| map_sqlite_err(&e))?;
        let version = verify_backup_database_pre_migration(&src)?;

        if version < CURRENT_SCHEMA_VERSION {
            let mut staged = Connection::open_in_memory().map_err(|e| map_sqlite_err(&e))?;
            run_backup_with_timeout(&src, &mut staged, BACKUP_TIMEOUT)?;
            apply_and_verify_pragmas(&staged, false)?;
            run_migrations(&mut staged)?;
            verify_backup_database(&staged)?;

            let mut dst = self.lock_conn()?;
            run_backup_with_timeout(&staged, &mut dst, BACKUP_TIMEOUT)?;
            apply_and_verify_pragmas(&dst, false)?;
            verify_backup_database(&dst)?;
        } else {
            let mut dst = self.lock_conn()?;
            run_backup_with_timeout(&src, &mut dst, BACKUP_TIMEOUT)?;
            apply_and_verify_pragmas(&dst, false)?;
            verify_backup_database(&dst)?;
        }

        Ok(())
    }

    /// Força `PRAGMA wal_checkpoint(TRUNCATE);` na conexão atual e falha se o
    /// checkpoint estiver bloqueado por leitor concorrente (`AC17`).
    pub fn wal_checkpoint_truncate(&self) -> Result<(), DomainError> {
        let conn = self.lock_conn()?;
        let ok = run_wal_checkpoint_truncate(&conn)?;
        if !ok {
            return Err(DomainError::storage_full(
                "checkpoint WAL bloqueado por leitor concorrente",
            ));
        }
        Ok(())
    }

    /// Executa `PRAGMA integrity_check` na conexão atual.
    pub fn integrity_check(&self) -> Result<bool, DomainError> {
        let conn = self.lock_conn()?;
        Ok(verify_integrity(&conn).is_ok())
    }
}

fn run_backup_with_timeout(
    src: &Connection,
    dst: &mut Connection,
    timeout: Duration,
) -> Result<(), DomainError> {
    let backup = Backup::new(src, dst).map_err(|e| map_sqlite_err(&e))?;
    let deadline = Instant::now() + timeout;
    loop {
        match backup.step(BACKUP_PAGES_PER_STEP) {
            Ok(StepResult::Done) => return Ok(()),
            Ok(StepResult::More) | Ok(StepResult::Busy) | Ok(StepResult::Locked) => {
                if Instant::now() >= deadline {
                    return Err(DomainError::storage_full(
                        "timeout ao executar backup/restauração do banco",
                    ));
                }
                std::thread::sleep(BACKUP_SLEEP_INTERVAL);
            }
            Err(e) => {
                if Instant::now() >= deadline {
                    return Err(DomainError::storage_full(
                        "timeout ao executar backup/restauração do banco",
                    ));
                }
                if matches!(
                    e,
                    rusqlite::Error::SqliteFailure(ffi_err, _)
                        if matches!(
                            ffi_err.code,
                            rusqlite::ErrorCode::DatabaseBusy
                                | rusqlite::ErrorCode::DatabaseLocked
                        )
                ) {
                    std::thread::sleep(BACKUP_SLEEP_INTERVAL);
                    continue;
                }
                return Err(map_sqlite_err(&e));
            }
            Ok(_) => {
                if Instant::now() >= deadline {
                    return Err(DomainError::storage_full(
                        "timeout ao executar backup/restauração do banco",
                    ));
                }
                std::thread::sleep(BACKUP_SLEEP_INTERVAL);
            }
        }
    }
}

fn verify_backup_database_pre_migration(conn: &Connection) -> Result<i64, DomainError> {
    verify_integrity(conn)?;
    verify_foreign_keys(conn)?;
    let version = verify_supported_schema_version(conn)?;
    verify_domain_tables_for_version(conn, version)?;
    verify_required_triggers_for_version(conn, version)?;
    Ok(version)
}

fn verify_backup_database(conn: &Connection) -> Result<(), DomainError> {
    verify_integrity(conn)?;
    verify_foreign_keys(conn)?;
    verify_domain_tables(conn)?;
    verify_required_triggers(conn)?;
    verify_schema_version(conn)?;
    Ok(())
}

fn verify_integrity(conn: &Connection) -> Result<(), DomainError> {
    let result: String = conn
        .query_row("PRAGMA integrity_check;", [], |row| row.get(0))
        .map_err(|e| map_sqlite_err(&e))?;
    if result.eq_ignore_ascii_case("ok") {
        Ok(())
    } else {
        Err(DomainError::policy_unavailable(
            "falha na verificação de integridade do banco local",
        ))
    }
}

fn verify_foreign_keys(conn: &Connection) -> Result<(), DomainError> {
    let mut stmt = conn
        .prepare("PRAGMA foreign_key_check;")
        .map_err(|e| map_sqlite_err(&e))?;
    let mut rows = stmt.query([]).map_err(|e| map_sqlite_err(&e))?;
    if rows.next().map_err(|e| map_sqlite_err(&e))?.is_some() {
        return Err(DomainError::policy_unavailable(
            "violação de chave estrangeira detectada no backup",
        ));
    }
    Ok(())
}
