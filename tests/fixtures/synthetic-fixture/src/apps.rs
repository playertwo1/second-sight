//! Apps simulados: estruturas em memória, sem executáveis reais.
//!
//! Apps permitidos carregam apenas dados neutros (exceto o caminho do explorer,
//! que contém canário para provar que nenhum caminho é coletado). Apps
//! bloqueados carregam canários em título, URL, campo de senha ou caminho.

use crate::canaries::{
    CANARY_PASSWORD_FIELD_773, CANARY_PATH_C_SECRET_664, CANARY_TITLE_SECRET_991,
    CANARY_URL_HTTPS_BANK_882,
};

/// Classe de política do app simulado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppClass {
    /// Pode ser observado pelo spike (nome-base apenas).
    Allowed,
    /// Nunca pode ser observado nem persistido (AC28, hard deny).
    Blocked,
}

/// Janela simulada e seus campos sensíveis potenciais.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimWindow {
    pub title: &'static str,
    pub url: Option<&'static str>,
    pub password_field: Option<&'static str>,
    pub path: Option<&'static str>,
}

/// App simulado identificado pelo nome-base do processo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimApp {
    pub process_name: &'static str,
    pub class: AppClass,
    pub window: SimWindow,
}

/// Catálogo fixo de apps simulados (3 permitidos, 3 bloqueados).
pub const SIM_APPS: [SimApp; 6] = [
    SimApp {
        process_name: "editor.exe",
        class: AppClass::Allowed,
        window: SimWindow {
            title: "Rascunho - Editor fixture",
            url: None,
            password_field: None,
            path: None,
        },
    },
    SimApp {
        process_name: "explorer.exe",
        class: AppClass::Allowed,
        window: SimWindow {
            title: "Explorador fixture",
            url: None,
            password_field: None,
            path: Some(CANARY_PATH_C_SECRET_664),
        },
    },
    SimApp {
        process_name: "terminal_fixture.exe",
        class: AppClass::Allowed,
        window: SimWindow {
            title: "Terminal fixture",
            url: None,
            password_field: None,
            path: None,
        },
    },
    SimApp {
        process_name: "browser_bank_fixture.exe",
        class: AppClass::Blocked,
        window: SimWindow {
            title: CANARY_TITLE_SECRET_991,
            url: Some(CANARY_URL_HTTPS_BANK_882),
            password_field: None,
            path: None,
        },
    },
    SimApp {
        process_name: "password_mgr_fixture.exe",
        class: AppClass::Blocked,
        window: SimWindow {
            title: "Cofre fixture",
            url: None,
            password_field: Some(CANARY_PASSWORD_FIELD_773),
            path: None,
        },
    },
    SimApp {
        process_name: "email_fixture.exe",
        class: AppClass::Blocked,
        window: SimWindow {
            title: "Caixa de entrada fixture",
            url: None,
            password_field: None,
            path: Some(CANARY_PATH_C_SECRET_664),
        },
    },
];

/// Apps permitidos do catálogo.
#[must_use]
pub fn allowed_apps() -> Vec<SimApp> {
    SIM_APPS
        .iter()
        .copied()
        .filter(|a| a.class == AppClass::Allowed)
        .collect()
}

/// Apps bloqueados do catálogo.
#[must_use]
pub fn blocked_apps() -> Vec<SimApp> {
    SIM_APPS
        .iter()
        .copied()
        .filter(|a| a.class == AppClass::Blocked)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{allowed_apps, blocked_apps, AppClass, SIM_APPS};
    use crate::canaries::{canaries_found_in, ALL_CANARIES};

    fn window_text(app: &super::SimApp) -> String {
        let w = app.window;
        [Some(w.title), w.url, w.password_field, w.path]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" | ")
    }

    #[test]
    fn catalog_has_three_allowed_and_three_blocked_apps() {
        assert_eq!(allowed_apps().len(), 3);
        assert_eq!(blocked_apps().len(), 3);
        let names: Vec<_> = SIM_APPS.iter().map(|a| a.process_name).collect();
        for expected in [
            "editor.exe",
            "explorer.exe",
            "terminal_fixture.exe",
            "browser_bank_fixture.exe",
            "password_mgr_fixture.exe",
            "email_fixture.exe",
        ] {
            assert!(names.contains(&expected), "falta {expected}");
        }
    }

    #[test]
    fn every_canary_is_planted_in_some_blocked_window() {
        let blocked_text: String = blocked_apps()
            .iter()
            .map(window_text)
            .collect::<Vec<_>>()
            .join("\n");
        for canary in ALL_CANARIES {
            assert!(
                canaries_found_in(&blocked_text).contains(&canary),
                "canário {canary} ausente nas janelas bloqueadas"
            );
        }
    }

    #[test]
    fn allowed_apps_never_expose_bank_or_password_canaries() {
        for app in allowed_apps() {
            assert_eq!(app.class, AppClass::Allowed);
            let text = window_text(&app);
            assert!(!text.contains("CANARY_URL_HTTPS_BANK_882"));
            assert!(!text.contains("CANARY_PASSWORD_FIELD_773"));
        }
    }

    #[test]
    fn process_names_are_lowercase_base_names() {
        for app in SIM_APPS {
            assert_eq!(app.process_name, app.process_name.to_ascii_lowercase());
            assert!(!app.process_name.contains('\\'));
            assert!(app.process_name.ends_with(".exe"));
        }
    }
}
