//! Migrações SQL versionadas e transacionais (`ADR-002`, `SPEC.md` §9).

use std::collections::BTreeSet;

use rusqlite::Connection;
use second_sight_core::DomainError;

use crate::error::map_sqlite_err;

/// SQL da migração inicial (versão 1 — 18 tabelas normativas).
pub const INITIAL_SCHEMA_SQL: &str = include_str!("../migrations/0001_initial_schema.sql");

/// SQL da migração v2 (índice composto e triggers de não sobreposição O(log N)).
pub const ACTIVITY_INTERVALS_INDEX_MIGRATION_SQL: &str =
    include_str!("../migrations/0002_activity_intervals_composite_index.sql");

/// SQL da migração v3 (índice descendente em `privacy_audit(timestamp DESC)`).
pub const PRIVACY_AUDIT_INDEX_MIGRATION_SQL: &str =
    include_str!("../migrations/0003_privacy_audit_timestamp_index.sql");

/// Versão atual esperada do schema SQLite local.
pub const CURRENT_SCHEMA_VERSION: i64 = 3;

/// Lista canônica das 18 tabelas normativas de domínio (`SPEC.md` §9).
pub const DOMAIN_TABLES: [&str; 18] = [
    "app_profiles",
    "consent_records",
    "consent_apps",
    "sessions",
    "activity_intervals",
    "session_aggregates",
    "transition_pairs",
    "rule_versions",
    "opportunities",
    "opportunity_evidence",
    "shortcuts",
    "user_tasks",
    "feedback",
    "trials",
    "plans",
    "exports",
    "settings",
    "privacy_audit",
];

/// Triggers obrigatórios de integridade temporal (não sobreposição).
pub const REQUIRED_TRIGGERS: [&str; 2] = [
    "trg_activity_intervals_no_overlap_insert",
    "trg_activity_intervals_no_overlap_update",
];

struct Migration {
    version: i64,
    sql: &'static str,
}

const MIGRATIONS: [Migration; 3] = [
    Migration {
        version: 1,
        sql: INITIAL_SCHEMA_SQL,
    },
    Migration {
        version: 2,
        sql: ACTIVITY_INTERVALS_INDEX_MIGRATION_SQL,
    },
    Migration {
        version: 3,
        sql: PRIVACY_AUDIT_INDEX_MIGRATION_SQL,
    },
];

/// Aplica todas as migrações pendentes de forma idempotente e transacional.
pub fn run_migrations(conn: &mut Connection) -> Result<(), DomainError> {
    run_migrations_up_to(conn, CURRENT_SCHEMA_VERSION)
}

fn run_migrations_up_to(conn: &mut Connection, max_version: i64) -> Result<(), DomainError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
             version    INTEGER PRIMARY KEY,
             applied_at TEXT NOT NULL
         );",
    )
    .map_err(|e| map_sqlite_err(&e))?;

    for migration in MIGRATIONS {
        if migration.version > max_version {
            continue;
        }
        let already_applied: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = ?1)",
                [migration.version],
                |row| row.get(0),
            )
            .map_err(|e| map_sqlite_err(&e))?;

        if already_applied {
            continue;
        }

        let tx = conn.transaction().map_err(|e| map_sqlite_err(&e))?;
        tx.execute_batch(migration.sql)
            .map_err(|e| map_sqlite_err(&e))?;
        let applied_at = crate::db::current_utc_iso();
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
            rusqlite::params![migration.version, applied_at],
        )
        .map_err(|e| map_sqlite_err(&e))?;
        tx.commit().map_err(|e| map_sqlite_err(&e))?;
    }

    Ok(())
}

fn build_reference_connection_at(target_version: i64) -> Result<Connection, DomainError> {
    let mut reference = Connection::open_in_memory().map_err(|e| map_sqlite_err(&e))?;
    run_migrations_up_to(&mut reference, target_version)?;
    Ok(reference)
}

fn table_columns(conn: &Connection, table: &str) -> Result<Vec<String>, DomainError> {
    let pragma = format!("PRAGMA table_info(\"{table}\");");
    let mut stmt = conn.prepare(&pragma).map_err(|e| map_sqlite_err(&e))?;
    let cols = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| map_sqlite_err(&e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| map_sqlite_err(&e))?;
    Ok(cols)
}

fn normalize_sql(sql: &str) -> String {
    sql.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Verifica se o banco contém **exatamente** as 18 tabelas de domínio e
/// `schema_migrations`, com as mesmas colunas do schema oficial (rejeitando
/// tabelas ou colunas extras como `screenshots` ou `window_title`).
pub fn verify_domain_tables(conn: &Connection) -> Result<(), DomainError> {
    verify_domain_tables_for_version(conn, CURRENT_SCHEMA_VERSION)
}

/// Verifica tabelas de domínio e ausência de views contra o schema de referência
/// na versão `target_version` (`1..=CURRENT_SCHEMA_VERSION`).
pub fn verify_domain_tables_for_version(
    conn: &Connection,
    target_version: i64,
) -> Result<(), DomainError> {
    let mut stmt = conn
        .prepare(
            "SELECT name FROM sqlite_master
             WHERE type = 'table' AND name NOT GLOB 'sqlite_*'",
        )
        .map_err(|e| map_sqlite_err(&e))?;
    let found: BTreeSet<String> = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| map_sqlite_err(&e))?
        .collect::<Result<_, _>>()
        .map_err(|e| map_sqlite_err(&e))?;

    let mut expected: BTreeSet<String> = DOMAIN_TABLES.iter().map(|s| (*s).to_owned()).collect();
    expected.insert("schema_migrations".to_owned());

    if found != expected {
        return Err(DomainError::policy_unavailable(
            "schema local incompleto, alterado ou com tabelas inesperadas",
        ));
    }

    let reference = build_reference_connection_at(target_version)?;
    for table in &expected {
        if table_columns(conn, table)? != table_columns(&reference, table)? {
            return Err(DomainError::policy_unavailable(
                "colunas de tabela divergem do schema oficial do Second Sight",
            ));
        }
    }
    let view_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'view'",
            [],
            |row| row.get(0),
        )
        .map_err(|e| map_sqlite_err(&e))?;
    if view_count != 0 {
        return Err(DomainError::policy_unavailable(
            "views inesperadas encontradas no schema local",
        ));
    }
    Ok(())
}

/// Verifica se o banco contém **exatamente** os triggers obrigatórios de não sobreposição
/// com a definição SQL exata do schema oficial (rejeitando triggers ausentes, adulterados ou extras).
pub fn verify_required_triggers(conn: &Connection) -> Result<(), DomainError> {
    verify_required_triggers_for_version(conn, CURRENT_SCHEMA_VERSION)
}

/// Verifica se o banco contém **exatamente** os triggers obrigatórios com a definição SQL
/// esperada para a versão `target_version` (`1..=CURRENT_SCHEMA_VERSION`).
pub fn verify_required_triggers_for_version(
    conn: &Connection,
    target_version: i64,
) -> Result<(), DomainError> {
    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'trigger'")
        .map_err(|e| map_sqlite_err(&e))?;
    let found_triggers: BTreeSet<String> = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| map_sqlite_err(&e))?
        .collect::<Result<_, _>>()
        .map_err(|e| map_sqlite_err(&e))?;
    let expected_triggers: BTreeSet<String> =
        REQUIRED_TRIGGERS.iter().map(|s| (*s).to_owned()).collect();
    if found_triggers != expected_triggers {
        return Err(DomainError::policy_unavailable(
            "conjunto de triggers diverge do schema oficial do Second Sight",
        ));
    }

    let reference = build_reference_connection_at(target_version)?;
    for trigger in REQUIRED_TRIGGERS {
        let expected_sql: String = reference
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'trigger' AND name = ?1",
                [trigger],
                |row| row.get(0),
            )
            .map_err(|e| map_sqlite_err(&e))?;
        let actual_sql: Option<String> = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'trigger' AND name = ?1",
                [trigger],
                |row| row.get(0),
            )
            .ok();
        match actual_sql {
            Some(sql) if normalize_sql(&sql) == normalize_sql(&expected_sql) => {}
            _ => {
                return Err(DomainError::policy_unavailable(
                    "trigger obrigatório de integridade ausente ou adulterado no schema local",
                ));
            }
        }
    }
    Ok(())
}

/// Verifica se `schema_migrations` contém a versão 1 e retorna a maior versão
/// suportada quando `1 <= max_version <= CURRENT_SCHEMA_VERSION`.
pub fn verify_supported_schema_version(conn: &Connection) -> Result<i64, DomainError> {
    let has_table: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_migrations')",
            [],
            |row| row.get(0),
        )
        .map_err(|e| map_sqlite_err(&e))?;
    if !has_table {
        return Err(DomainError::policy_unavailable(
            "schema local incompleto, alterado ou com tabelas inesperadas",
        ));
    }

    let has_v1: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = 1)",
            [],
            |row| row.get(0),
        )
        .map_err(|e| map_sqlite_err(&e))?;
    if !has_v1 {
        return Err(DomainError::policy_unavailable(
            "versão inicial obrigatória ausente em schema_migrations",
        ));
    }

    let max_version: Option<i64> = conn
        .query_row("SELECT MAX(version) FROM schema_migrations", [], |row| {
            row.get(0)
        })
        .map_err(|e| map_sqlite_err(&e))?;

    match max_version {
        Some(v) if (1..=CURRENT_SCHEMA_VERSION).contains(&v) => Ok(v),
        _ => Err(DomainError::policy_unavailable(
            "versão de schema incompatível com esta versão do aplicativo",
        )),
    }
}

/// Verifica se `schema_migrations` contém a versão 1 e corresponde exatamente a
/// [`CURRENT_SCHEMA_VERSION`].
pub fn verify_schema_version(conn: &Connection) -> Result<(), DomainError> {
    let version = verify_supported_schema_version(conn)?;
    if version == CURRENT_SCHEMA_VERSION {
        Ok(())
    } else {
        Err(DomainError::policy_unavailable(
            "versão de schema incompatível com esta versão do aplicativo",
        ))
    }
}
