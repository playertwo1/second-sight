//! Mapeamento redigido de erros SQLite/I/O para [`DomainError`].
//!
//! Nenhuma mensagem expõe caminhos completos, SQL, valores de bind ou dados
//! pessoais.

use rusqlite::ErrorCode as SqliteErrorCode;
use second_sight_core::DomainError;

/// Converte um erro `rusqlite` em [`DomainError`] redigido.
#[must_use]
pub fn map_sqlite_err(err: &rusqlite::Error) -> DomainError {
    match err {
        rusqlite::Error::SqliteFailure(ffi_err, _) => match ffi_err.code {
            SqliteErrorCode::DiskFull
            | SqliteErrorCode::ReadOnly
            | SqliteErrorCode::CannotOpen
            | SqliteErrorCode::OutOfMemory => {
                DomainError::storage_full("armazenamento local indisponível ou cheio")
            }
            SqliteErrorCode::DatabaseCorrupt | SqliteErrorCode::NotADatabase => {
                DomainError::policy_unavailable("base de dados local corrompida")
            }
            SqliteErrorCode::ConstraintViolation => {
                DomainError::invalid_input("violação de integridade no armazenamento local")
            }
            SqliteErrorCode::DatabaseBusy | SqliteErrorCode::DatabaseLocked => {
                DomainError::storage_full("armazenamento local temporariamente ocupado")
            }
            _ => DomainError::storage_full("falha no armazenamento local"),
        },
        rusqlite::Error::InvalidPath(_) => {
            DomainError::invalid_input("caminho de armazenamento inválido")
        }
        rusqlite::Error::QueryReturnedNoRows => {
            DomainError::invalid_input("registro solicitado não encontrado")
        }
        _ => DomainError::storage_full("erro interno de armazenamento local"),
    }
}

/// Converte um erro de I/O em [`DomainError`] redigido.
#[must_use]
pub fn map_io_err(_err: &std::io::Error) -> DomainError {
    DomainError::storage_full("falha de acesso ao diretório local de dados")
}
