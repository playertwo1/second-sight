//! Erros discriminados e redigidos do núcleo de domínio (`SPEC.md` §10).
//!
//! Mensagens de erro são sempre curtas e genéricas: nunca carregam nomes de
//! aplicativos bloqueados, caminhos de arquivo, URLs ou dados do usuário.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Códigos discriminados de erro definidos em `docs/SPEC.md` §10.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    ConsentRequired,
    SessionExpired,
    DeniedScope,
    Unsupported,
    Locked,
    PolicyUnavailable,
    StorageFull,
    ModelUnavailable,
    InvalidInput,
    Canceled,
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::ConsentRequired => "CONSENT_REQUIRED",
            Self::SessionExpired => "SESSION_EXPIRED",
            Self::DeniedScope => "DENIED_SCOPE",
            Self::Unsupported => "UNSUPPORTED",
            Self::Locked => "LOCKED",
            Self::PolicyUnavailable => "POLICY_UNAVAILABLE",
            Self::StorageFull => "STORAGE_FULL",
            Self::ModelUnavailable => "MODEL_UNAVAILABLE",
            Self::InvalidInput => "INVALID_INPUT",
            Self::Canceled => "CANCELED",
        };
        f.write_str(label)
    }
}

/// Erro de domínio estruturado e redigido.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainError {
    pub code: ErrorCode,
    pub message: String,
}

impl DomainError {
    /// Cria um erro de domínio com código discriminado e mensagem redigida.
    #[must_use]
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    #[must_use]
    pub fn consent_required(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::ConsentRequired, message)
    }

    #[must_use]
    pub fn session_expired(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::SessionExpired, message)
    }

    #[must_use]
    pub fn denied_scope(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::DeniedScope, message)
    }

    #[must_use]
    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Unsupported, message)
    }

    #[must_use]
    pub fn locked(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Locked, message)
    }

    #[must_use]
    pub fn policy_unavailable(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::PolicyUnavailable, message)
    }

    #[must_use]
    pub fn storage_full(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::StorageFull, message)
    }

    #[must_use]
    pub fn model_unavailable(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::ModelUnavailable, message)
    }

    #[must_use]
    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidInput, message)
    }

    #[must_use]
    pub fn canceled(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Canceled, message)
    }
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for DomainError {}
