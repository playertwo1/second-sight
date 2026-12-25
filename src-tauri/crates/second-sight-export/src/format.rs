//! Serialização determinística de exportação em Markdown, JSON e CSV (`AC16`).

use second_sight_core::{DomainError, ExportFormat, OpaqueAppId, SCHEMA_VERSION};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Registro mínimo de sessão elegível para exportação local.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportableSession {
    #[serde(with = "second_sight_core::domain::uuid_serde")]
    pub session_id: Uuid,
    pub started_at: String,
    pub ended_at: String,
    pub active_ms: u64,
    pub idle_ms: u64,
    pub unobserved_ms: u64,
    pub transitions: u64,
    pub app_ids: Vec<OpaqueAppId>,
    pub optional_note: Option<String>,
}

/// Registro mínimo de plano revisável elegível para exportação local.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportablePlan {
    #[serde(with = "second_sight_core::domain::uuid_serde")]
    pub plan_id: Uuid,
    #[serde(with = "second_sight_core::domain::uuid_serde")]
    pub task_id: Uuid,
    pub title: String,
    pub plan_markdown: String,
    pub risk: String,
    pub status: String,
    pub created_at: String,
}

/// Linha unificada do payload mínimo de exportação.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExportRecord {
    Session(ExportableSession),
    Plan(ExportablePlan),
}

/// Envelope JSON versionado do arquivo exportado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct JsonExportEnvelope<'a> {
    schema_version: u32,
    format: ExportFormat,
    record_count: u64,
    records: &'a [ExportRecord],
}

/// Renderiza os registros no formato solicitado.
pub fn render_payload(
    format: ExportFormat,
    records: &[ExportRecord],
) -> Result<String, DomainError> {
    match format {
        ExportFormat::Markdown => Ok(render_markdown(records)),
        ExportFormat::Json => render_json(records),
        ExportFormat::Csv => Ok(render_csv(records)),
    }
}

fn render_markdown(records: &[ExportRecord]) -> String {
    let mut out = String::new();
    out.push_str("# Exportação Second Sight\n\n");
    out.push_str(&format!("- schema_version: `{SCHEMA_VERSION}`\n"));
    out.push_str(&format!("- record_count: `{}`\n\n", records.len()));

    for record in records {
        match record {
            ExportRecord::Session(s) => {
                out.push_str(&format!("## Sessão `{}`\n", s.session_id.as_hyphenated()));
                out.push_str(&format!("- Início: `{}`\n", s.started_at));
                out.push_str(&format!("- Fim: `{}`\n", s.ended_at));
                out.push_str(&format!("- Ativo observado (ms): `{}`\n", s.active_ms));
                out.push_str(&format!("- Ocioso estimado (ms): `{}`\n", s.idle_ms));
                out.push_str(&format!("- Não observado (ms): `{}`\n", s.unobserved_ms));
                out.push_str(&format!("- Transições: `{}`\n", s.transitions));
                let apps: Vec<String> = s.app_ids.iter().map(OpaqueAppId::as_hyphenated).collect();
                out.push_str(&format!("- App IDs opacos: `{}`\n", apps.join(", ")));
                if let Some(note) = &s.optional_note {
                    out.push_str(&format!("- Nota: {note}\n"));
                }
                out.push('\n');
            }
            ExportRecord::Plan(p) => {
                out.push_str(&format!(
                    "## Plano `{}` — {}\n",
                    p.plan_id.as_hyphenated(),
                    p.title
                ));
                out.push_str(&format!("- Tarefa: `{}`\n", p.task_id.as_hyphenated()));
                out.push_str(&format!("- Risco: `{}`\n", p.risk));
                out.push_str(&format!("- Status: `{}`\n", p.status));
                out.push_str(&format!("- Criado em: `{}`\n\n", p.created_at));
                out.push_str(&p.plan_markdown);
                if !p.plan_markdown.ends_with('\n') {
                    out.push('\n');
                }
                out.push('\n');
            }
        }
    }

    out
}

fn render_json(records: &[ExportRecord]) -> Result<String, DomainError> {
    let envelope = JsonExportEnvelope {
        schema_version: SCHEMA_VERSION,
        format: ExportFormat::Json,
        record_count: records.len() as u64,
        records,
    };
    serde_json::to_string_pretty(&envelope)
        .map_err(|_| DomainError::invalid_input("falha ao serializar exportação JSON"))
}

fn csv_escape(value: &str) -> String {
    let neutralized = if value.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{value}")
    } else {
        value.to_owned()
    };
    if neutralized.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", neutralized.replace('"', "\"\""))
    } else {
        neutralized
    }
}

fn render_csv(records: &[ExportRecord]) -> String {
    let mut out = String::from(
        "kind,id,timestamp,summary,active_ms,idle_ms,unobserved_ms,transitions,status\n",
    );
    for record in records {
        match record {
            ExportRecord::Session(s) => {
                let note = s.optional_note.as_deref().unwrap_or("");
                out.push_str(&format!(
                    "session,{},{},{},{},{},{},{},observed\n",
                    csv_escape(&s.session_id.as_hyphenated().to_string()),
                    csv_escape(&s.started_at),
                    csv_escape(note),
                    s.active_ms,
                    s.idle_ms,
                    s.unobserved_ms,
                    s.transitions,
                ));
            }
            ExportRecord::Plan(p) => {
                out.push_str(&format!(
                    "plan,{},{},{},0,0,0,0,{}\n",
                    csv_escape(&p.plan_id.as_hyphenated().to_string()),
                    csv_escape(&p.created_at),
                    csv_escape(&p.title),
                    csv_escape(&p.status),
                ));
            }
        }
    }
    out
}
