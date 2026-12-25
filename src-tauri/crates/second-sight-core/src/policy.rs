//! `PolicyEngine` fail-closed e lista fixa de exclusões rígidas (`HardDenyList`).
//!
//! Garante `AC02`, `AC03`, `AC20` e `AC28`:
//! - Default deny para qualquer chave vazia, inválida ou ambígua.
//! - Aplicativos nas 9 categorias sensíveis são bloqueados **mesmo que** constem
//!   na allowlist do usuário ou da configuração.
//! - Decisões negadas nunca retornam o nome/chave do aplicativo bloqueado.

use std::collections::BTreeSet;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::domain::{
    ConsentMode, OpaqueAppId, OsState, SessionSnapshot, SessionState, POLICY_VERSION,
    SCHEMA_VERSION,
};
use crate::error::{DomainError, ErrorCode};
use crate::sha256::sha256_hex;
use crate::traits::PolicyEngine;

/// Retorna `true` para caracteres Unicode invisíveis ou de controle bidirecional.
fn is_invisible_or_bidi(c: char) -> bool {
    matches!(
        c,
        '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{FEFF}'
    )
}

/// Verifica se `raw` contém `:` fora de um prefixo de unidade absoluto (`C:\` ou `C:/`).
fn has_disallowed_colon(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b':' {
            let is_drive_prefix = i == 1
                && bytes[0].is_ascii_alphabetic()
                && matches!(bytes.get(2), Some(b'\\' | b'/'));
            if !is_drive_prefix {
                return true;
            }
        }
    }
    false
}

/// Normaliza uma chave bruta de aplicativo para comparação segura de permissão.
///
/// Extrai apenas o nome-base (remove prefixos `/` e `\`), rejeita strings
/// vazias, com caracteres de controle, espaços nas extremidades, `..`, `:`,
/// drive relativo (`C:chrome.exe`), ponto final (`chrome.`, `chrome.exe.`),
/// `.exe` residual (`chrome.exe.exe`) e qualquer caractere não-ASCII (incluindo
/// invisíveis `U+200B`/`U+202E` e homóglifos cirílicos como `сhrome`).
///
/// Qualquer entrada inválida, vazia ou ambígua retorna `None` (= negado).
#[must_use]
pub fn normalize_app_key(raw: &str) -> Option<String> {
    if raw.is_empty() {
        return None;
    }
    if raw.trim() != raw {
        return None;
    }
    if raw
        .chars()
        .any(|c| c.is_control() || is_invisible_or_bidi(c))
    {
        return None;
    }
    if raw.contains("..") {
        return None;
    }
    if has_disallowed_colon(raw) {
        return None;
    }

    let basename = raw.rsplit(['/', '\\']).next()?;
    if basename.is_empty() || basename == "." {
        return None;
    }
    if basename.trim() != basename {
        return None;
    }
    if !basename.is_ascii() {
        return None;
    }
    if basename.contains(':')
        || basename.contains('~')
        || basename.contains('(')
        || basename.contains(')')
    {
        return None;
    }
    if basename.ends_with('.') {
        return None;
    }

    let lower = basename.to_ascii_lowercase();
    let stripped = lower.strip_suffix(".exe").unwrap_or(&lower);
    if stripped.is_empty() || stripped == "." {
        return None;
    }
    if stripped.trim() != stripped {
        return None;
    }
    if stripped.ends_with('.') || stripped.ends_with(".exe") {
        return None;
    }

    Some(stripped.to_owned())
}

/// Normaliza uma chave bruta exclusivamente para classificação na [`HardDenyList`],
/// aplicando folding ASCII de diacríticos latinos (ex.: `Itaú.exe` -> `itau`).
fn fold_for_hard_deny(raw: &str) -> String {
    let basename = raw.rsplit(['/', '\\']).next().unwrap_or(raw).trim();
    let mut folded = String::with_capacity(basename.len());
    for c in basename.chars() {
        if c.is_control() || is_invisible_or_bidi(c) {
            continue;
        }
        let mapped = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            other if other.is_ascii() => other.to_ascii_lowercase(),
            other => other,
        };
        folded.push(mapped);
    }
    let trimmed = folded.trim().trim_end_matches('.');
    trimmed.strip_suffix(".exe").unwrap_or(trimmed).to_owned()
}

/// Categorias fixas de exclusão rígida (`SPEC.md` §3.1, `AC28`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HardDenyCategory {
    Browser,
    Email,
    Messaging,
    PasswordManager,
    Finance,
    SensitiveTerminal,
    VpnCorporate,
    RemoteDesktop,
    AdminTool,
}

const EXACT_BROWSER: &[&str] = &[
    "chrome",
    "chrome64",
    "chromium",
    "msedge",
    "msedgewebview2",
    "edge",
    "firefox",
    "firefoxportable",
    "brave",
    "opera",
    "opera_gx",
    "iexplore",
    "vivaldi",
    "safari",
    "arc",
    "browser",
    "browser_bank_fixture",
    "palemoon",
    "seamonkey",
    "tor",
    "librewolf",
    "waterfox",
    "zen",
];

const EXACT_EMAIL: &[&str] = &[
    "outlook",
    "thunderbird",
    "mailspring",
    "email_fixture",
    "olk",
    "mailbird",
    "emclient",
    "hxoutlook",
    "proton-mail",
    "protonmail",
];

const EXACT_MESSAGING: &[&str] = &[
    "teams",
    "ms-teams",
    "msteams",
    "slack",
    "discord",
    "discordptb",
    "discordcanary",
    "whatsapp",
    "telegram",
    "signal",
    "zoom",
    "skype",
    "lync",
    "element",
    "mattermost",
    "webex",
    "ciscocollabhost",
    "wechat",
    "viber",
    "messenger",
];

const EXACT_PASSWORD_MANAGER: &[&str] = &[
    "1password",
    "bitwarden",
    "keepass",
    "keepassxc",
    "lastpass",
    "dashlane",
    "password_mgr_fixture",
    "enpass",
    "roboform",
    "nordpass",
    "protonpass",
    "proton-pass",
    "keeper",
    "keeperpasswordmanager",
];

const EXACT_FINANCE: &[&str] = &[
    "itau",
    "itauaplicativo",
    "bradesco",
    "nubank",
    "santander",
    "bb",
    "caixa",
    "inter",
    "btg",
    "xp",
    "bank",
    "banco",
    "bancodobrasil",
    "finances",
    "quicken",
    "qw",
    "gnucash",
    "metatrader",
    "terminal64",
    "profit",
    "profitchart",
    "tryd",
];

const EXACT_SENSITIVE_TERMINAL: &[&str] = &[
    "powershell",
    "pwsh",
    "cmd",
    "wsl",
    "wslhost",
    "bash",
    "git-bash",
    "mintty",
    "sh",
    "zsh",
    "nu",
    "fish",
    "wt",
    "windowsterminal",
    "openconsole",
    "conhost",
    "conemu",
    "conemu64",
    "alacritty",
    "wezterm",
    "wezterm-gui",
    "hyper",
    "tabby",
    "ubuntu",
    "securecrt",
    "ssh",
    "ssh-agent",
    "putty",
    "puttygen",
    "plink",
    "mobaxterm",
    "docker-desktop",
    "docker",
    "winscp",
    "sftp",
    "gpg",
    "vault",
    "op",
    "aws",
    "az",
    "gcloud",
    "kubectl",
    "pageant",
    "scp",
    "openssl",
    "age",
];

const EXACT_VPN_CORPORATE: &[&str] = &[
    "vpn",
    "vpnui",
    "vpnagent",
    "csc_ui",
    "openvpn",
    "wireguard",
    "cisco",
    "anyconnect",
    "forticlient",
    "globalprotect",
    "pangpa",
    "pangps",
    "zsatray",
    "tailscale",
    "tailscale-ipn",
    "zerotier",
    "citrix",
    "cdviewer",
    "selfservice",
    "wfica32",
    "vmware",
    "vmware-view",
    "nordvpn",
    "protonvpn",
    "mullvad",
    "pulse",
    "juniper",
];

const EXACT_REMOTE_DESKTOP: &[&str] = &[
    "mstsc",
    "msrdc",
    "msrdcw",
    "quickassist",
    "mremoteng",
    "rdcman",
    "rdp",
    "anydesk",
    "teamviewer",
    "parsec",
    "rustdesk",
    "vncviewer",
    "tvnviewer",
    "tightvnc",
    "realvnc",
    "nomachine",
    "splashtop",
    "strwinclt",
    "moonlight",
];

const EXACT_ADMIN_TOOL: &[&str] = &[
    "regedit",
    "regedt32",
    "taskmgr",
    "mmc",
    "services",
    "eventvwr",
    "perfmon",
    "resmon",
    "msconfig",
    "powershell_ise",
    "cmd_admin",
    "uac",
    "consent",
    "runas",
    "secpol",
    "gpedit",
    "diskmgmt",
    "compmgmt",
    "netplwiz",
    "lusrmgr",
    "procexp",
    "procexp64",
    "procexp64a",
    "procmon",
    "procmon64",
    "procmon64a",
    "systeminformer",
    "processhacker",
    "autoruns",
    "autoruns64",
    "psexec",
    "psexec64",
    "wireshark",
];

const SENSITIVE_PREFIXES: &[(&str, HardDenyCategory)] = &[
    ("browser_", HardDenyCategory::Browser),
    ("chrome", HardDenyCategory::Browser),
    ("firefox", HardDenyCategory::Browser),
    ("msedge", HardDenyCategory::Browser),
    ("edge_", HardDenyCategory::Browser),
    ("email_", HardDenyCategory::Email),
    ("mail_", HardDenyCategory::Email),
    ("discord", HardDenyCategory::Messaging),
    ("password_", HardDenyCategory::PasswordManager),
    ("keepass", HardDenyCategory::PasswordManager),
    ("bitwarden", HardDenyCategory::PasswordManager),
    ("1password", HardDenyCategory::PasswordManager),
    ("lastpass", HardDenyCategory::PasswordManager),
    ("dashlane", HardDenyCategory::PasswordManager),
    ("proton", HardDenyCategory::PasswordManager),
    ("itau", HardDenyCategory::Finance),
    ("bancodo", HardDenyCategory::Finance),
    ("bank_", HardDenyCategory::Finance),
    ("banco_", HardDenyCategory::Finance),
    ("finance_", HardDenyCategory::Finance),
    ("vpn_", HardDenyCategory::VpnCorporate),
    ("openvpn", HardDenyCategory::VpnCorporate),
    ("wireguard", HardDenyCategory::VpnCorporate),
    ("anyconnect", HardDenyCategory::VpnCorporate),
    ("forticlient", HardDenyCategory::VpnCorporate),
    ("globalprotect", HardDenyCategory::VpnCorporate),
    ("msrdc", HardDenyCategory::RemoteDesktop),
    ("rdp_", HardDenyCategory::RemoteDesktop),
    ("anydesk", HardDenyCategory::RemoteDesktop),
    ("teamviewer", HardDenyCategory::RemoteDesktop),
    ("admin_", HardDenyCategory::AdminTool),
    ("powershell", HardDenyCategory::AdminTool),
    ("cmd_admin", HardDenyCategory::AdminTool),
    ("procexp", HardDenyCategory::AdminTool),
    ("procmon", HardDenyCategory::AdminTool),
    ("autoruns", HardDenyCategory::AdminTool),
    ("ssh_", HardDenyCategory::SensitiveTerminal),
    ("vault_", HardDenyCategory::SensitiveTerminal),
];

/// Lista fixa e imutável de exclusões rígidas (`AC28`).
pub struct HardDenyList;

impl HardDenyList {
    fn classify_exact(token: &str) -> Option<HardDenyCategory> {
        if EXACT_BROWSER.contains(&token) {
            return Some(HardDenyCategory::Browser);
        }
        if EXACT_EMAIL.contains(&token) {
            return Some(HardDenyCategory::Email);
        }
        if EXACT_MESSAGING.contains(&token) {
            return Some(HardDenyCategory::Messaging);
        }
        if EXACT_PASSWORD_MANAGER.contains(&token) {
            return Some(HardDenyCategory::PasswordManager);
        }
        if EXACT_FINANCE.contains(&token) {
            return Some(HardDenyCategory::Finance);
        }
        if EXACT_SENSITIVE_TERMINAL.contains(&token) {
            return Some(HardDenyCategory::SensitiveTerminal);
        }
        if EXACT_VPN_CORPORATE.contains(&token) {
            return Some(HardDenyCategory::VpnCorporate);
        }
        if EXACT_REMOTE_DESKTOP.contains(&token) {
            return Some(HardDenyCategory::RemoteDesktop);
        }
        if EXACT_ADMIN_TOOL.contains(&token) {
            return Some(HardDenyCategory::AdminTool);
        }
        None
    }

    /// Classifica uma chave (bruta ou normalizada) em uma categoria bloqueada, se houver.
    ///
    /// Aplica folding ASCII de diacríticos latinos e compara o nome completo,
    /// a forma hifenizada e cada segmento separado por espaço, `-`, `_` ou `.`.
    #[must_use]
    pub fn classify(key: &str) -> Option<HardDenyCategory> {
        let folded = fold_for_hard_deny(key);
        if folded.is_empty() {
            return None;
        }

        if let Some(category) = Self::classify_exact(&folded) {
            return Some(category);
        }

        for (prefix, category) in SENSITIVE_PREFIXES {
            if folded.starts_with(prefix) {
                return Some(*category);
            }
        }

        let hyphenated: String = folded
            .chars()
            .map(|c| match c {
                ' ' | '_' | '.' => '-',
                other => other,
            })
            .collect();
        if let Some(category) = Self::classify_exact(&hyphenated) {
            return Some(category);
        }

        for segment in folded
            .split([' ', '-', '_', '.', '~', '(', ')'])
            .filter(|s| !s.is_empty())
        {
            if let Some(category) = Self::classify_exact(segment) {
                return Some(category);
            }
        }

        None
    }

    /// Indica se uma chave (bruta ou normalizada) pertence à lista de exclusões rígidas.
    #[must_use]
    pub fn is_denied(key: &str) -> bool {
        Self::classify(key).is_some()
    }
}

/// Catálogo positivo de aplicativos explicitamente classificados como seguros
/// para observação de metadados mínimos (`SPEC.md` §3.1, `ADR-003` item 4).
///
/// Qualquer aplicativo ausente deste catálogo é tratado como [`AppClassification::Uncertain`]
/// e **negado por padrão** (*default deny*), impedindo que novos executáveis
/// sensíveis contornem a [`HardDenyList`] mesmo quando adicionados à allowlist.
pub const KNOWN_SAFE_APP_KEYS: &[&str] = &[
    "editor",
    "explorer",
    "terminal_fixture",
    "fixture_editor",
    "fixture_explorer",
    "fixture_notes",
    "code",
    "notepad",
    "notepad++",
    "devenv",
    "idea64",
    "clion64",
    "rustrover64",
    "rider64",
    "pycharm64",
    "webstorm64",
    "goland64",
    "zed",
    "sublime_text",
    "obsidian",
    "figma",
    "blender",
    "winword",
    "excel",
    "powerpnt",
    "calc",
    "calculatorapp",
    "mspaint",
];

/// Resultado da classificação fail-closed de um aplicativo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppClassification {
    /// Aplicativo conhecido seguro e não bloqueado.
    KnownSafe,
    /// Aplicativo pertence a uma das 9 categorias de exclusão rígida (`AC28`).
    HardDenied(HardDenyCategory),
    /// Chave inválida, ambígua ou fora do catálogo positivo (`default deny`).
    Uncertain,
}

/// Consulta ao catálogo positivo de aplicativos seguros (`ADR-003` item 4).
pub struct KnownSafeCatalog;

impl KnownSafeCatalog {
    /// Indica se uma chave já normalizada pertence ao catálogo positivo.
    #[must_use]
    pub fn is_known_safe(normalized_key: &str) -> bool {
        KNOWN_SAFE_APP_KEYS.contains(&normalized_key)
    }
}

/// Classifica uma chave de aplicativo de forma fail-closed:
/// 1. Se cair na [`HardDenyList`] (bruta ou normalizada), retorna [`AppClassification::HardDenied`].
/// 2. Se `normalize_app_key` falhar, retorna [`AppClassification::Uncertain`].
/// 3. Se constar no [`KnownSafeCatalog`], retorna [`AppClassification::KnownSafe`].
/// 4. Caso contrário, retorna [`AppClassification::Uncertain`] (= bloqueado).
#[must_use]
pub fn classify_app(raw: &str) -> AppClassification {
    if let Some(category) = HardDenyList::classify(raw) {
        return AppClassification::HardDenied(category);
    }
    let Some(normalized) = normalize_app_key(raw) else {
        return AppClassification::Uncertain;
    };
    if let Some(category) = HardDenyList::classify(&normalized) {
        return AppClassification::HardDenied(category);
    }
    if KnownSafeCatalog::is_known_safe(&normalized) {
        AppClassification::KnownSafe
    } else {
        AppClassification::Uncertain
    }
}

/// Configuração de política protegida por checksum SHA-256 de integridade.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyConfig {
    pub policy_version: String,
    pub schema_version: u32,
    pub allowed_app_keys: BTreeSet<String>,
    pub integrity_sha256: String,
}

impl PolicyConfig {
    /// Cria uma nova configuração válida usando a versão padrão de política e schema.
    #[must_use]
    pub fn new(allowed_app_keys: BTreeSet<String>) -> Self {
        Self::new_versioned(POLICY_VERSION, SCHEMA_VERSION, allowed_app_keys)
    }

    /// Cria uma configuração válida com versão explícita de política e schema.
    #[must_use]
    pub fn new_versioned(
        policy_version: impl Into<String>,
        schema_version: u32,
        allowed_app_keys: BTreeSet<String>,
    ) -> Self {
        let policy_version = policy_version.into();
        let integrity_sha256 =
            Self::compute_checksum(&policy_version, schema_version, &allowed_app_keys);
        Self {
            policy_version,
            schema_version,
            allowed_app_keys,
            integrity_sha256,
        }
    }

    /// Cria uma configuração propositalmente corrompida para testes de fail-closed (`AC20`).
    #[must_use]
    pub fn corrupted() -> Self {
        let mut cfg = Self::new(BTreeSet::new());
        cfg.integrity_sha256 = "0".repeat(64);
        cfg
    }

    fn compute_checksum(
        policy_version: &str,
        schema_version: u32,
        allowed_app_keys: &BTreeSet<String>,
    ) -> String {
        let mut canonical = String::new();
        canonical.push_str("v=");
        canonical.push_str(&schema_version.to_string());
        canonical.push_str(";p=");
        canonical.push_str(&policy_version.len().to_string());
        canonical.push(':');
        canonical.push_str(policy_version);
        canonical.push_str(";k=");
        for k in allowed_app_keys {
            canonical.push_str(&format!("{}:{};", k.len(), k));
        }
        sha256_hex(canonical.as_bytes())
    }

    /// Verifica versão e integridade criptográfica da configuração.
    pub fn verify_integrity(&self) -> Result<(), DomainError> {
        if self.schema_version != SCHEMA_VERSION || self.policy_version != POLICY_VERSION {
            return Err(DomainError::policy_unavailable(
                "versão de política ou schema incompatível",
            ));
        }
        let expected = Self::compute_checksum(
            &self.policy_version,
            self.schema_version,
            &self.allowed_app_keys,
        );
        if self.integrity_sha256 != expected {
            return Err(DomainError::policy_unavailable(
                "falha na verificação de integridade da política",
            ));
        }
        Ok(())
    }

    /// Hash determinístico do escopo efetivo (usado para detectar mudança de escopo).
    #[must_use]
    pub fn scope_hash(&self) -> String {
        Self::compute_checksum(
            &self.policy_version,
            self.schema_version,
            &self.allowed_app_keys,
        )
    }

    /// Conjunto de `OpaqueAppId` efetivamente permitidos (exclui inválidos, `HardDenyList` e incertos fora de `KnownSafeCatalog`).
    #[must_use]
    pub fn allowed_app_ids(&self) -> BTreeSet<OpaqueAppId> {
        self.allowed_app_keys
            .iter()
            .filter_map(|raw| {
                if classify_app(raw) == AppClassification::KnownSafe {
                    normalize_app_key(raw).map(|n| OpaqueAppId::from_normalized_key(&n))
                } else {
                    None
                }
            })
            .collect()
    }

    /// Verifica se uma chave já normalizada está explicitamente listada na allowlist.
    #[must_use]
    pub fn allows_normalized_key(&self, normalized_key: &str) -> bool {
        self.allowed_app_keys
            .iter()
            .filter_map(|raw| normalize_app_key(raw))
            .any(|k| k == normalized_key)
    }
}

/// Decisão redigida do [`PolicyEngine`].
///
/// Quando negada, **nunca** carrega o nome ou chave do aplicativo bloqueado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyDecision {
    Allow { app_id: OpaqueAppId },
    Deny { reason: ErrorCode },
}

/// Avalia autorização de observação de forma pura sobre uma `PolicyConfig`.
#[must_use]
pub fn evaluate_policy(
    config: &PolicyConfig,
    snapshot: &SessionSnapshot,
    app_key: &str,
    mode: ConsentMode,
    os_state: OsState,
    now_ms: u64,
) -> PolicyDecision {
    if config.verify_integrity().is_err() {
        return PolicyDecision::Deny {
            reason: ErrorCode::PolicyUnavailable,
        };
    }

    match os_state {
        OsState::Active => {}
        OsState::Unavailable => {
            return PolicyDecision::Deny {
                reason: ErrorCode::PolicyUnavailable,
            };
        }
        OsState::Locked | OsState::Suspended | OsState::LoggedOff | OsState::Disconnected => {
            return PolicyDecision::Deny {
                reason: ErrorCode::Locked,
            };
        }
    }

    if mode != ConsentMode::Metadata {
        return PolicyDecision::Deny {
            reason: ErrorCode::DeniedScope,
        };
    }

    if snapshot.state != SessionState::ActiveMetadata {
        return PolicyDecision::Deny {
            reason: ErrorCode::ConsentRequired,
        };
    }

    if now_ms >= snapshot.expires_at_ms {
        return PolicyDecision::Deny {
            reason: ErrorCode::SessionExpired,
        };
    }

    let Some(normalized) = normalize_app_key(app_key) else {
        return PolicyDecision::Deny {
            reason: ErrorCode::DeniedScope,
        };
    };

    if classify_app(app_key) != AppClassification::KnownSafe {
        return PolicyDecision::Deny {
            reason: ErrorCode::DeniedScope,
        };
    }

    let app_id = OpaqueAppId::from_normalized_key(&normalized);
    if !snapshot.allowed_app_ids.contains(&app_id) || !config.allows_normalized_key(&normalized) {
        return PolicyDecision::Deny {
            reason: ErrorCode::DeniedScope,
        };
    }

    PolicyDecision::Allow { app_id }
}

/// Avaliador puro de [`PolicyEngine`] para testes e composição.
///
/// **Aviso:** esta implementação **não** valida snapshot obsoleto contra o
/// estado autoritativo de sessão nem combina `os_flags` do ciclo de vida do SO;
/// portanto, **não pode ser usada diretamente como gate de produção** sem
/// [`crate::consent::ConsentManager`].
pub struct DefaultPolicyEngine {
    config: Mutex<PolicyConfig>,
}

impl DefaultPolicyEngine {
    /// Cria um motor de política com a configuração fornecida.
    #[must_use]
    pub fn new(config: PolicyConfig) -> Self {
        Self {
            config: Mutex::new(config),
        }
    }

    /// Atualiza a configuração de política mantida pelo motor.
    pub fn set_config(&self, config: PolicyConfig) {
        let mut guard = self
            .config
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = config;
    }

    /// Obtém uma cópia da configuração atual.
    #[must_use]
    pub fn config(&self) -> PolicyConfig {
        self.config
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl PolicyEngine for DefaultPolicyEngine {
    fn can_observe(
        &self,
        snapshot: &SessionSnapshot,
        app_key: &str,
        mode: ConsentMode,
        os_state: OsState,
        now_ms: u64,
    ) -> PolicyDecision {
        let Ok(guard) = self.config.lock() else {
            return PolicyDecision::Deny {
                reason: ErrorCode::PolicyUnavailable,
            };
        };
        evaluate_policy(&guard, snapshot, app_key, mode, os_state, now_ms)
    }
}
