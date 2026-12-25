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

/// Aliases curtos e nomes sensíveis explicitamente bloqueados em qualquer
/// posição/tamanho de token (além da [`HardDenyList`]).
const SENSITIVE_SHORT_ALIASES: &[&str] = &[
    "cmd",
    "wt",
    "ssh",
    "bb",
    "xp",
    "itau",
    "vpn",
    "rdp",
    "wsl",
    "pwsh",
    "tor",
    "chrome",
    "firefox",
    "edge",
    "brave",
    "opera",
    "safari",
    "keepass",
    "1password",
    "bitwarden",
];

fn is_invisible_or_format(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'
            | '\u{1160}'
            | '\u{17B4}'
            | '\u{17B5}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FEFF}'
            | '\u{FFA0}'
    )
}

fn fold_char_to_ascii_lower(c: char) -> Option<char> {
    if is_invisible_or_format(c) || ('\u{0300}'..='\u{036F}').contains(&c) {
        return None;
    }
    if c.is_control() {
        return if matches!(c, '\n' | '\r' | '\t') {
            Some(' ')
        } else {
            None
        };
    }
    let mapped = match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'a',
        'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => 'i',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => 'o',
        'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => 'u',
        'ç' | 'Ç' => 'c',
        'ñ' | 'Ñ' => 'n',
        'ý' | 'ÿ' | 'Ý' | 'Ÿ' => 'y',
        other => other.to_ascii_lowercase(),
    };
    Some(mapped)
}

fn normalize_for_inspection(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if let Some(folded) = fold_char_to_ascii_lower(ch) {
            for lc in folded.to_lowercase() {
                out.push(lc);
            }
        }
    }
    out
}

fn is_sensitive_token(raw_token: &str) -> bool {
    let trimmed = raw_token.trim_matches('.');
    if trimmed.is_empty() {
        return false;
    }
    let base = trimmed.strip_suffix(".exe").unwrap_or(trimmed);
    if SENSITIVE_SHORT_ALIASES.contains(&base) || SENSITIVE_SHORT_ALIASES.contains(&trimmed) {
        return true;
    }
    HardDenyList::is_denied(trimmed)
}

/// Retorna `true` se o texto contiver URL (`http://`, `https://`), caminho UNC
/// (`\\...`) ou caminho de disco Windows (`C:\...`, `C:/...`).
#[must_use]
pub fn contains_url_or_path(text: &str) -> bool {
    let cleaned = normalize_for_inspection(text);
    if cleaned.contains("http://") || cleaned.contains("https://") || cleaned.contains("\\\\") {
        return true;
    }
    let bytes = cleaned.as_bytes();
    for i in 0..bytes.len().saturating_sub(2) {
        let is_start_boundary = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        if is_start_boundary
            && bytes[i].is_ascii_alphabetic()
            && bytes[i + 1] == b':'
            && (bytes[i + 2] == b'\\' || bytes[i + 2] == b'/')
        {
            return true;
        }
    }
    false
}

/// Rejeita URLs ou caminhos de arquivo em notas voluntárias sem vazar o conteúdo.
pub fn reject_if_url_or_path(text: &str) -> Result<(), DomainError> {
    if contains_url_or_path(text) {
        return Err(DomainError::denied_scope(
            "URL ou caminho de arquivo não é permitido na nota voluntária",
        ));
    }
    Ok(())
}

/// Retorna `true` se o texto contiver canário, contexto visual proibido ou
/// nome de aplicativo sensível da [`HardDenyList`] / aliases curtos sensíveis.
#[must_use]
pub fn contains_forbidden_content(text: &str) -> bool {
    let normalized = normalize_for_inspection(text);
    if FORBIDDEN_CONTENT_MARKERS
        .iter()
        .any(|marker| normalized.contains(marker))
    {
        return true;
    }

    for token in normalized.split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.')))
    {
        if is_sensitive_token(token) {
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
    let normalized = normalize_for_inspection(raw_key);
    let trimmed = normalized.trim();
    if trimmed.is_empty() {
        return true;
    }
    is_sensitive_token(trimmed)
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
/// Valida a string bruta **antes** de qualquer acesso ao filesystem, rejeitando
/// caminhos UNC (`\\...`, `//...`), prefixos estendidos/device (`\\?\`, `\\.\`),
/// travessia `..`, fluxos alternativos NTFS (`:` fora da posição 1), extensão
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

    // Bloqueia UNC, device e prefixos estendidos antes de qualquer syscall.
    if trimmed.starts_with("\\\\") || trimmed.starts_with("//") {
        return Err(DomainError::invalid_input(
            "caminhos UNC ou de dispositivo não são permitidos para exportação",
        ));
    }

    // Bloqueia travessia `..` diretamente na string bruta.
    if trimmed.split(['\\', '/']).any(|seg| seg == "..") {
        return Err(DomainError::invalid_input(
            "caminho de destino com travessia de diretório não é permitido",
        ));
    }

    // Bloqueia qualquer ':' fora da posição 1 (ex.: fluxos alternativos NTFS).
    for (idx, ch) in trimmed.char_indices() {
        if ch == ':' && idx != 1 {
            return Err(DomainError::invalid_input(
                "caminho de destino contém ':' em posição inválida",
            ));
        }
    }

    #[cfg(windows)]
    {
        let bytes = trimmed.as_bytes();
        let valid_drive_prefix = bytes.len() >= 4
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes[2] == b'\\' || bytes[2] == b'/');
        if !valid_drive_prefix {
            return Err(DomainError::invalid_input(
                "caminho de destino deve ser absoluto em disco local Windows",
            ));
        }
    }

    let path = Path::new(trimmed);
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(DomainError::invalid_input(
            "caminho de destino com travessia de diretório não é permitido",
        ));
    }

    let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
        return Err(DomainError::invalid_input(
            "nome de arquivo de destino inválido",
        ));
    };
    if file_name.is_empty()
        || file_name == "."
        || file_name == ".."
        || file_name.ends_with(['.', ' '])
        || file_name
            .chars()
            .any(|c| matches!(c, '<' | '>' | '"' | '|' | '?' | '*' | ':'))
    {
        return Err(DomainError::invalid_input(
            "nome de arquivo de destino contém caracteres inválidos",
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
