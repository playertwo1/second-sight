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

/// Normaliza uma chave bruta de aplicativo para comparação segura.
///
/// Extrai apenas o nome-base (remove prefixos `/` e `\`), rejeita strings
/// vazias, com caracteres de controle, espaços nas extremidades ou `..`,
/// converte para lowercase e remove o sufixo final `.exe`.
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
    if raw.chars().any(char::is_control) {
        return None;
    }
    if raw.contains("..") {
        return None;
    }

    let basename = raw.rsplit(['/', '\\']).next()?;
    if basename.is_empty() || basename == "." {
        return None;
    }
    if basename.trim() != basename {
        return None;
    }

    let lower = basename.to_ascii_lowercase();
    let stripped = lower.strip_suffix(".exe").unwrap_or(&lower);
    if stripped.is_empty() || stripped == "." {
        return None;
    }

    Some(stripped.to_owned())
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
    "chromium",
    "msedge",
    "edge",
    "firefox",
    "brave",
    "opera",
    "vivaldi",
    "safari",
    "arc",
    "browser_bank_fixture",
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
];

const EXACT_MESSAGING: &[&str] = &[
    "teams",
    "ms-teams",
    "slack",
    "discord",
    "whatsapp",
    "telegram",
    "signal",
    "zoom",
    "skype",
    "element",
    "mattermost",
    "webex",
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
];

const EXACT_FINANCE: &[&str] = &[
    "itau",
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
    "finances",
    "quicken",
    "gnucash",
    "metatrader",
    "profit",
    "tryd",
];

const EXACT_SENSITIVE_TERMINAL: &[&str] = &[
    "ssh",
    "putty",
    "winscp",
    "sftp",
    "gpg",
    "vault",
    "op",
    "aws",
    "az",
    "gcloud",
    "kubectl",
    "docker-desktop",
    "pageant",
    "scp",
    "openssl",
    "age",
];

const EXACT_VPN_CORPORATE: &[&str] = &[
    "vpn",
    "openvpn",
    "wireguard",
    "cisco",
    "anyconnect",
    "forticlient",
    "globalprotect",
    "tailscale",
    "zerotier",
    "citrix",
    "vmware",
    "nordvpn",
    "protonvpn",
    "mullvad",
    "pulse",
    "juniper",
];

const EXACT_REMOTE_DESKTOP: &[&str] = &[
    "mstsc",
    "rdp",
    "anydesk",
    "teamviewer",
    "parsec",
    "rustdesk",
    "vncviewer",
    "tightvnc",
    "realvnc",
    "nomachine",
    "splashtop",
    "moonlight",
];

const EXACT_ADMIN_TOOL: &[&str] = &[
    "regedit",
    "taskmgr",
    "mmc",
    "services",
    "eventvwr",
    "perfmon",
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
    "procmon",
    "wireshark",
];

const SENSITIVE_PREFIXES: &[(&str, HardDenyCategory)] = &[
    ("browser_", HardDenyCategory::Browser),
    ("chrome_", HardDenyCategory::Browser),
    ("firefox_", HardDenyCategory::Browser),
    ("edge_", HardDenyCategory::Browser),
    ("email_", HardDenyCategory::Email),
    ("mail_", HardDenyCategory::Email),
    ("password_", HardDenyCategory::PasswordManager),
    ("keepass", HardDenyCategory::PasswordManager),
    ("bitwarden", HardDenyCategory::PasswordManager),
    ("1password", HardDenyCategory::PasswordManager),
    ("lastpass", HardDenyCategory::PasswordManager),
    ("dashlane", HardDenyCategory::PasswordManager),
    ("bank_", HardDenyCategory::Finance),
    ("banco_", HardDenyCategory::Finance),
    ("finance_", HardDenyCategory::Finance),
    ("vpn_", HardDenyCategory::VpnCorporate),
    ("openvpn", HardDenyCategory::VpnCorporate),
    ("wireguard", HardDenyCategory::VpnCorporate),
    ("anyconnect", HardDenyCategory::VpnCorporate),
    ("forticlient", HardDenyCategory::VpnCorporate),
    ("globalprotect", HardDenyCategory::VpnCorporate),
    ("rdp_", HardDenyCategory::RemoteDesktop),
    ("anydesk", HardDenyCategory::RemoteDesktop),
    ("teamviewer", HardDenyCategory::RemoteDesktop),
    ("admin_", HardDenyCategory::AdminTool),
    ("powershell_ise", HardDenyCategory::AdminTool),
    ("cmd_admin", HardDenyCategory::AdminTool),
    ("ssh_", HardDenyCategory::SensitiveTerminal),
    ("vault_", HardDenyCategory::SensitiveTerminal),
];

/// Lista fixa e imutável de exclusões rígidas (`AC28`).
pub struct HardDenyList;

impl HardDenyList {
    /// Classifica uma chave já normalizada em uma categoria bloqueada, se houver.
    #[must_use]
    pub fn classify(normalized_key: &str) -> Option<HardDenyCategory> {
        if EXACT_BROWSER.contains(&normalized_key) {
            return Some(HardDenyCategory::Browser);
        }
        if EXACT_EMAIL.contains(&normalized_key) {
            return Some(HardDenyCategory::Email);
        }
        if EXACT_MESSAGING.contains(&normalized_key) {
            return Some(HardDenyCategory::Messaging);
        }
        if EXACT_PASSWORD_MANAGER.contains(&normalized_key) {
            return Some(HardDenyCategory::PasswordManager);
        }
        if EXACT_FINANCE.contains(&normalized_key) {
            return Some(HardDenyCategory::Finance);
        }
        if EXACT_SENSITIVE_TERMINAL.contains(&normalized_key) {
            return Some(HardDenyCategory::SensitiveTerminal);
        }
        if EXACT_VPN_CORPORATE.contains(&normalized_key) {
            return Some(HardDenyCategory::VpnCorporate);
        }
        if EXACT_REMOTE_DESKTOP.contains(&normalized_key) {
            return Some(HardDenyCategory::RemoteDesktop);
        }
        if EXACT_ADMIN_TOOL.contains(&normalized_key) {
            return Some(HardDenyCategory::AdminTool);
        }

        for (prefix, category) in SENSITIVE_PREFIXES {
            if normalized_key.starts_with(prefix) {
                return Some(*category);
            }
        }

        None
    }

    /// Indica se uma chave já normalizada pertence à lista de exclusões rígidas.
    #[must_use]
    pub fn is_denied(normalized_key: &str) -> bool {
        Self::classify(normalized_key).is_some()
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
        canonical.push_str(policy_version);
        canonical.push_str(";k=");
        for (i, key) in allowed_app_keys.iter().enumerate() {
            if i > 0 {
                canonical.push(',');
            }
            canonical.push_str(key);
        }
        sha256_hex(canonical.as_bytes())
    }

    /// Verifica a integridade criptográfica da configuração.
    pub fn verify_integrity(&self) -> Result<(), DomainError> {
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

    /// Conjunto de `OpaqueAppId` efetivamente permitidos (exclui inválidos e `HardDenyList`).
    #[must_use]
    pub fn allowed_app_ids(&self) -> BTreeSet<OpaqueAppId> {
        self.allowed_app_keys
            .iter()
            .filter_map(|raw| normalize_app_key(raw))
            .filter(|normalized| !HardDenyList::is_denied(normalized))
            .map(|normalized| OpaqueAppId::from_normalized_key(&normalized))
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

    if HardDenyList::is_denied(&normalized) {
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

/// Implementação padrão thread-safe de [`PolicyEngine`].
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
