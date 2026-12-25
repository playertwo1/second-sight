//! Catálogo versionado de atalhos (`R05`, `AC13`).
//!
//! Todas as entradas trazem versão, plataforma, layout, ação, combinação
//! textual, URL de documentação oficial e data de verificação.
//! O estado de aprendizado/treino é **100% manual**: o Second Sight nunca
//! captura ou injeta teclas para verificar treino.

use std::sync::Mutex;

use second_sight_core::{
    DomainError, OpaqueAppId, ShortcutCatalog as CoreShortcutCatalog, ShortcutItem,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Entrada completa do catálogo versionado de atalhos, incluindo plataforma e
/// estado manual de aprendizado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub item: ShortcutItem,
    pub platform: String,
    pub learned: bool,
    pub practice_count: u32,
}

/// Resultado de consulta ao catálogo. Quando o contexto não é conhecido ou não
/// há correspondência verificada, retorna lista vazia (nunca inventa atalhos).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortcutLookup {
    pub app_id: OpaqueAppId,
    pub app_version: String,
    pub layout: String,
    pub action: String,
    pub matches: Vec<CatalogEntry>,
    pub needs_context: bool,
}

/// Implementação em memória do catálogo versionado de atalhos (`AC13`).
#[derive(Debug)]
pub struct InMemoryShortcutCatalog {
    entries: Mutex<Vec<CatalogEntry>>,
}

impl Default for InMemoryShortcutCatalog {
    fn default() -> Self {
        Self::with_seed()
    }
}

impl InMemoryShortcutCatalog {
    /// Cria um catálogo vazio.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            entries: Mutex::new(Vec::new()),
        }
    }

    /// Cria um catálogo populado com o seed inicial verificado (Windows 11,
    /// Editor, Explorer e Terminal permitido).
    #[must_use]
    pub fn with_seed() -> Self {
        Self::with_entries(default_seed_entries())
    }

    /// Cria um catálogo a partir de uma lista explícita de entradas.
    #[must_use]
    pub fn with_entries(entries: Vec<CatalogEntry>) -> Self {
        Self {
            entries: Mutex::new(entries),
        }
    }

    /// Retorna cópia de todas as entradas cadastradas.
    pub fn all_entries(&self) -> Result<Vec<CatalogEntry>, DomainError> {
        let guard = self
            .entries
            .lock()
            .map_err(|_| DomainError::policy_unavailable("catálogo indisponível"))?;
        Ok(guard.clone())
    }

    /// Retorna entradas associadas a um aplicativo específico.
    pub fn entries_for_app(&self, app_id: OpaqueAppId) -> Result<Vec<CatalogEntry>, DomainError> {
        let guard = self
            .entries
            .lock()
            .map_err(|_| DomainError::policy_unavailable("catálogo indisponível"))?;
        Ok(guard
            .iter()
            .filter(|e| e.item.app_id == app_id)
            .cloned()
            .collect())
    }

    /// Consulta detalhada com sinalização de contexto insuficiente (`AC13`).
    pub fn find_detailed(
        &self,
        app_id: OpaqueAppId,
        app_version: &str,
        action: &str,
        layout: &str,
    ) -> Result<ShortcutLookup, DomainError> {
        let version_trim = app_version.trim();
        let action_trim = action.trim();
        let layout_trim = layout.trim();

        if version_trim.is_empty() || action_trim.is_empty() || layout_trim.is_empty() {
            return Ok(ShortcutLookup {
                app_id,
                app_version: version_trim.to_owned(),
                layout: layout_trim.to_owned(),
                action: action_trim.to_owned(),
                matches: Vec::new(),
                needs_context: true,
            });
        }

        let guard = self
            .entries
            .lock()
            .map_err(|_| DomainError::policy_unavailable("catálogo indisponível"))?;

        let matches = guard
            .iter()
            .filter(|entry| {
                entry.item.app_id == app_id
                    && version_matches(&entry.item.version_range, version_trim)
                    && layout_matches(&entry.item.layout, layout_trim)
                    && action_matches(&entry.item.action, action_trim)
            })
            .cloned()
            .collect();

        Ok(ShortcutLookup {
            app_id,
            app_version: version_trim.to_owned(),
            layout: layout_trim.to_owned(),
            action: action_trim.to_owned(),
            matches,
            needs_context: false,
        })
    }

    /// Marca ou desmarca um atalho como aprendido de forma 100% manual (`AC13`).
    pub fn mark_learned(
        &self,
        shortcut_id: Uuid,
        learned: bool,
    ) -> Result<CatalogEntry, DomainError> {
        let mut guard = self
            .entries
            .lock()
            .map_err(|_| DomainError::policy_unavailable("catálogo indisponível"))?;
        let entry = guard
            .iter_mut()
            .find(|e| e.item.id == shortcut_id)
            .ok_or_else(|| DomainError::invalid_input("atalho não encontrado"))?;
        entry.learned = learned;
        Ok(entry.clone())
    }

    /// Registra uma prática declarada manualmente pelo usuário (sem leitura de teclas).
    pub fn record_manual_practice(&self, shortcut_id: Uuid) -> Result<CatalogEntry, DomainError> {
        let mut guard = self
            .entries
            .lock()
            .map_err(|_| DomainError::policy_unavailable("catálogo indisponível"))?;
        let entry = guard
            .iter_mut()
            .find(|e| e.item.id == shortcut_id)
            .ok_or_else(|| DomainError::invalid_input("atalho não encontrado"))?;
        entry.practice_count = entry.practice_count.saturating_add(1);
        Ok(entry.clone())
    }
}

impl CoreShortcutCatalog for InMemoryShortcutCatalog {
    fn find(
        &self,
        app_id: OpaqueAppId,
        app_version: &str,
        action: &str,
        layout: &str,
    ) -> Result<Vec<ShortcutItem>, DomainError> {
        let lookup = self.find_detailed(app_id, app_version, action, layout)?;
        Ok(lookup.matches.into_iter().map(|e| e.item).collect())
    }
}

/// Retorna o `OpaqueAppId` determinístico para um aplicativo do seed.
#[must_use]
pub fn seed_app_id(normalized_key: &str) -> OpaqueAppId {
    OpaqueAppId::from_normalized_key(normalized_key)
}

/// Verifica se `app_version` satisfaz `range` (`"*"`, exato, `"24.x"`, ou `"min-max"`).
#[must_use]
pub fn version_matches(range: &str, app_version: &str) -> bool {
    let range = range.trim();
    let version = app_version.trim();
    if range.is_empty() || version.is_empty() {
        return false;
    }
    if range == "*" || range.eq_ignore_ascii_case(version) {
        return true;
    }
    if let Some(prefix) = range.strip_suffix(".x") {
        return version == prefix
            || version
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('.'));
    }
    if let Some((min_s, max_s)) = range.split_once('-') {
        if let (Some(v), Some(min_v), Some(max_v)) = (
            parse_version_tuple(version),
            parse_version_tuple(min_s.trim()),
            parse_version_tuple(max_s.trim()),
        ) {
            return v >= min_v && v <= max_v;
        }
    }
    false
}

fn parse_version_tuple(raw: &str) -> Option<(u64, u64, u64)> {
    let mut parts = raw.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().map_or(Some(0), |s| s.parse::<u64>().ok())?;
    let patch = parts.next().map_or(Some(0), |s| s.parse::<u64>().ok())?;
    Some((major, minor, patch))
}

fn layout_matches(entry_layout: &str, requested_layout: &str) -> bool {
    entry_layout.eq_ignore_ascii_case("any") || entry_layout.eq_ignore_ascii_case(requested_layout)
}

fn action_matches(entry_action: &str, requested_action: &str) -> bool {
    let e = entry_action.to_ascii_lowercase();
    let r = requested_action.to_ascii_lowercase();
    e == r || e.contains(&r)
}

struct SeedSpec<'a> {
    id_u128: u128,
    app_key: &'a str,
    version_range: &'a str,
    platform: &'a str,
    layout: &'a str,
    action: &'a str,
    chord: &'a str,
    docs_url: &'a str,
    verified_at: &'a str,
}

fn seed_entry(spec: SeedSpec<'_>) -> CatalogEntry {
    CatalogEntry {
        item: ShortcutItem {
            id: Uuid::from_u128(spec.id_u128),
            app_id: seed_app_id(spec.app_key),
            version_range: spec.version_range.to_owned(),
            layout: spec.layout.to_owned(),
            action: spec.action.to_owned(),
            chord: spec.chord.to_owned(),
            docs_url: spec.docs_url.to_owned(),
            verified_at: spec.verified_at.to_owned(),
        },
        platform: spec.platform.to_owned(),
        learned: false,
        practice_count: 0,
    }
}

/// Seed inicial verificado (Windows 11, Editor, Explorer e Terminal permitido).
#[must_use]
pub fn default_seed_entries() -> Vec<CatalogEntry> {
    const VERIFIED_AT: &str = "2026-12-22T00:00:00Z";
    const WIN11_DOCS: &str =
        "https://support.microsoft.com/en-us/windows/keyboard-shortcuts-in-windows-dcc61a57-8ff0-cffe-9796-cb9706c75eec";
    const VSCODE_DOCS: &str = "https://code.visualstudio.com/docs/reference/default-keybindings";
    const WT_DOCS: &str =
        "https://learn.microsoft.com/en-us/windows/terminal/customize-settings/actions";

    vec![
        // Windows 11
        seed_entry(SeedSpec {
            id_u128: 0x0600_0000_0000_4000_8000_0000_0000_0001,
            app_key: "windows_11",
            version_range: "22H2-25H2",
            platform: "windows-11",
            layout: "any",
            action: "alternar_janelas",
            chord: "Alt+Tab",
            docs_url: WIN11_DOCS,
            verified_at: VERIFIED_AT,
        }),
        seed_entry(SeedSpec {
            id_u128: 0x0600_0000_0000_4000_8000_0000_0000_0002,
            app_key: "windows_11",
            version_range: "22H2-25H2",
            platform: "windows-11",
            layout: "any",
            action: "ajustar_janela_lado_a_lado",
            chord: "Win+Left / Win+Right",
            docs_url: WIN11_DOCS,
            verified_at: VERIFIED_AT,
        }),
        seed_entry(SeedSpec {
            id_u128: 0x0600_0000_0000_4000_8000_0000_0000_0003,
            app_key: "windows_11",
            version_range: "22H2-25H2",
            platform: "windows-11",
            layout: "any",
            action: "abrir_layout_snap",
            chord: "Win+Z",
            docs_url: WIN11_DOCS,
            verified_at: VERIFIED_AT,
        }),
        // Editor (fixture permitida)
        seed_entry(SeedSpec {
            id_u128: 0x0600_0000_0000_4000_8000_0000_0000_0011,
            app_key: "editor",
            version_range: "1.80-1.99",
            platform: "windows-11",
            layout: "any",
            action: "abrir_paleta_comandos",
            chord: "Ctrl+Shift+P",
            docs_url: VSCODE_DOCS,
            verified_at: VERIFIED_AT,
        }),
        seed_entry(SeedSpec {
            id_u128: 0x0600_0000_0000_4000_8000_0000_0000_0012,
            app_key: "editor",
            version_range: "1.80-1.99",
            platform: "windows-11",
            layout: "any",
            action: "buscar_arquivo_rapido",
            chord: "Ctrl+P",
            docs_url: VSCODE_DOCS,
            verified_at: VERIFIED_AT,
        }),
        seed_entry(SeedSpec {
            id_u128: 0x0600_0000_0000_4000_8000_0000_0000_0013,
            app_key: "editor",
            version_range: "1.80-1.99",
            platform: "windows-11",
            layout: "abnt2",
            action: "alternar_barra_lateral",
            chord: "Ctrl+B",
            docs_url: VSCODE_DOCS,
            verified_at: VERIFIED_AT,
        }),
        // Explorer (permitido)
        seed_entry(SeedSpec {
            id_u128: 0x0600_0000_0000_4000_8000_0000_0000_0021,
            app_key: "explorer",
            version_range: "10.0-11.99",
            platform: "windows-11",
            layout: "any",
            action: "focar_barra_endereco",
            chord: "Ctrl+L",
            docs_url: WIN11_DOCS,
            verified_at: VERIFIED_AT,
        }),
        seed_entry(SeedSpec {
            id_u128: 0x0600_0000_0000_4000_8000_0000_0000_0022,
            app_key: "explorer",
            version_range: "10.0-11.99",
            platform: "windows-11",
            layout: "any",
            action: "nova_pasta",
            chord: "Ctrl+Shift+N",
            docs_url: WIN11_DOCS,
            verified_at: VERIFIED_AT,
        }),
        seed_entry(SeedSpec {
            id_u128: 0x0600_0000_0000_4000_8000_0000_0000_0023,
            app_key: "explorer",
            version_range: "10.0-11.99",
            platform: "windows-11",
            layout: "any",
            action: "renomear_item",
            chord: "F2",
            docs_url: WIN11_DOCS,
            verified_at: VERIFIED_AT,
        }),
        // Terminal permitido (fixture)
        seed_entry(SeedSpec {
            id_u128: 0x0600_0000_0000_4000_8000_0000_0000_0031,
            app_key: "terminal_fixture",
            version_range: "1.18-1.99",
            platform: "windows-11",
            layout: "any",
            action: "abrir_nova_aba",
            chord: "Ctrl+Shift+T",
            docs_url: WT_DOCS,
            verified_at: VERIFIED_AT,
        }),
        seed_entry(SeedSpec {
            id_u128: 0x0600_0000_0000_4000_8000_0000_0000_0032,
            app_key: "terminal_fixture",
            version_range: "1.18-1.99",
            platform: "windows-11",
            layout: "any",
            action: "dividir_painel",
            chord: "Alt+Shift+D",
            docs_url: WT_DOCS,
            verified_at: VERIFIED_AT,
        }),
    ]
}
