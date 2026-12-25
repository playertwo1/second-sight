//! Filtragem de privacidade e validação de destino para exportação (`AC16`, `AC19`).
//!
//! Bloqueia:
//! - Marcadores de canário (`CANARY_`).
//! - Nomes de aplicativos da [`HardDenyList`] (ex.: `*.exe` bloqueados e nomes
//!   sensíveis em texto livre).
//! - Marcadores de contexto visual ou conteúdo proibido (frames, screenshots,
//!   títulos de janela, clipboard, teclas, senhas).
//! - Caminhos de destino inválidos, com travessia `..`, extensão incompatível
//!   ou tentativa de sobrescrita.

use std::path::{Component, Path, PathBuf};

use second_sight_core::policy::HardDenyList;
use second_sight_core::{DomainError, ExportFormat};

/// Marcadores de contexto visual ou captura proibida que nunca podem aparecer
/// em payloads exportados.
const FORBIDDEN_CONTENT_MARKERS: &[&str] = &[
    "canary_",
    "screenshot",
    "raw_frame",
    "frame_bytes",
    "visual_context",
    "window_title",
    "password_field",
    "keystroke",
    "clipboard_history",
    "url_history",
];

/// Retorna `true` se o texto contiver canário, contexto visual proibido ou
/// nome de aplicativo sensível da [`HardDenyList`].
#[must_use]
pub fn contains_forbidden_content(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    if FORBIDDEN_CONTENT_MARKERS
        .iter()
        .any(|marker| lower.contains(marker))
    {
        return true;
    }

    for token in text.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')))
    {
        let trimmed = token.trim_matches('.');
        if trimmed.is_empty() {
            continue;
        }
        let token_lower = trimmed.to_ascii_lowercase();
        let is_exe = token_lower.ends_with(".exe");
        if (is_exe || token_lower.len() >= 5) && HardDenyList::is_denied(trimmed) {
            return true;
        }
    }

    false
}

/// Rejeita qualquer texto que contenha dados proibidos sem vazar o conteúdo na
/// mensagem de erro.
pub fn reject_if_forbidden(text: &str) -> Result<(), DomainError> {
    if contains_forbidden_content(text) {
        return Err(DomainError::denied_scope(
            "conteúdo proibido detectado no payload de exportação",
        ));
    }
    Ok(())
}

/// Indica se uma chave de aplicativo pertence à lista de exclusões rígidas.
#[must_use]
pub fn is_blocked_app_key(raw_key: &str) -> bool {
    let trimmed = raw_key.trim();
    if trimmed.is_empty() {
        return true;
    }
    HardDenyList::is_denied(trimmed)
}

/// Retorna a extensão esperada para cada formato de exportação.
#[must_use]
pub const fn expected_extension(format: ExportFormat) -> &'static str {
    match format {
        ExportFormat::Markdown => "md",
        ExportFormat::Json => "json",
        ExportFormat::Csv => "csv",
    }
}

/// Valida o caminho de destino local para exportação manual.
///
/// Rejeita string vazia, caracteres de controle, travessia `..`, extensão
/// incompatível com `format` e arquivos já existentes (sem sobrescrita implícita).
pub fn validate_destination(
    destination: &str,
    format: ExportFormat,
) -> Result<PathBuf, DomainError> {
    let trimmed = destination.trim();
    if trimmed.is_empty() {
        return Err(DomainError::invalid_input(
            "caminho de destino de exportação vazio",
        ));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(DomainError::invalid_input(
            "caminho de destino contém caracteres inválidos",
        ));
    }

    let path = Path::new(trimmed);
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(DomainError::invalid_input(
            "caminho de destino com travessia de diretório não é permitido",
        ));
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    let expected = expected_extension(format);
    if ext.as_deref() != Some(expected) {
        return Err(DomainError::invalid_input(
            "extensão do arquivo de destino incompatível com o formato selecionado",
        ));
    }

    if path.exists() {
        return Err(DomainError::invalid_input(
            "arquivo de destino já existe; sobrescrita bloqueada",
        ));
    }

    let parent = path.parent();
    if let Some(dir) = parent {
        if !dir.as_os_str().is_empty() && !dir.exists() {
            return Err(DomainError::invalid_input(
                "diretório de destino não existe",
            ));
        }
    }

    Ok(path.to_path_buf())
}
