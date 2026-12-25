//! Backup e restauração opt-in com verificação de integridade (`ADR-002`, `AC18`).

use std::path::Path;
use std::time::Duration;

use rusqlite::backup::Backup;
use rusqlite::Connection;
use second_sight_core::DomainError;

use crate::db::{apply_and_verify_pragmas, Storage};
use crate::error::{map_io_err, map_sqlite_err};
use crate::migrations::verify_domain_tables;

impl Storage {
    /// Cria uma cópia consistente do banco atual em `dest_path` usando a API
    /// online backup do SQLite e valida `PRAGMA integrity_check` na cópia.
    pub fn backup_to(&self, dest_path: &Path) -> Result<(), DomainError> {
        if let Some(parent) = dest_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| map_io_err(&e))?;
            }
        }

        let src = self.lock_conn()?;
        let mut dst = Connection::open(dest_path).map_err(|e| map_sqlite_err(&e))?;

        {
            let backup = Backup::new(&src, &mut dst).map_err(|e| map_sqlite_err(&e))?;
            backup
                .run_to_completion(64, Duration::from_millis(5), None)
                .map_err(|e| map_sqlite_err(&e))?;
        }

        verify_integrity(&dst)?;
        verify_domain_tables(&dst)?;
        Ok(())
    }

    /// Valida `PRAGMA integrity_check == "ok"` e presença das 18 tabelas em
    /// `src_path` antes de restaurar sobre a conexão atual.
    pub fn restore_from(&self, src_path: &Path) -> Result<(), DomainError> {
        if !src_path.exists() {
            return Err(DomainError::invalid_input(
                "arquivo de backup não encontrado",
            ));
        }

        let src = Connection::open(src_path).map_err(|e| map_sqlite_err(&e))?;
        verify_integrity(&src)?;
        verify_domain_tables(&src)?;

        let mut dst = self.lock_conn()?;
        {
            let backup = Backup::new(&src, &mut dst).map_err(|e| map_sqlite_err(&e))?;
            backup
                .run_to_completion(64, Duration::from_millis(5), None)
                .map_err(|e| map_sqlite_err(&e))?;
        }

        apply_and_verify_pragmas(&dst, false)?;
        verify_integrity(&dst)?;
        verify_domain_tables(&dst)?;
        Ok(())
    }

    /// Força `PRAGMA wal_checkpoint(TRUNCATE);` na conexão atual.
    pub fn wal_checkpoint_truncate(&self) -> Result<(), DomainError> {
        let conn = self.lock_conn()?;
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(|e| map_sqlite_err(&e))?;
        Ok(())
    }

    /// Executa `PRAGMA integrity_check` na conexão atual.
    pub fn integrity_check(&self) -> Result<bool, DomainError> {
        let conn = self.lock_conn()?;
        Ok(verify_integrity(&conn).is_ok())
    }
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
