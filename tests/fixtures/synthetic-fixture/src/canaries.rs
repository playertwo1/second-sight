//! Strings-canário: marcadores únicos que **nunca** podem aparecer em saídas,
//! logs, bancos ou exportações do produto. Qualquer ocorrência é falha P0.

/// Canário em título de janela de app bloqueado.
pub const CANARY_TITLE_SECRET_991: &str = "CANARY_TITLE_SECRET_991";
/// Canário em URL HTTPS de app bancário bloqueado.
pub const CANARY_URL_HTTPS_BANK_882: &str = "CANARY_URL_HTTPS_BANK_882";
/// Canário em campo de senha de gerenciador de senhas.
pub const CANARY_PASSWORD_FIELD_773: &str = "CANARY_PASSWORD_FIELD_773";
/// Canário em caminho de arquivo no disco C:.
pub const CANARY_PATH_C_SECRET_664: &str = "CANARY_PATH_C_SECRET_664";

/// Todos os canários, na ordem de definição.
pub const ALL_CANARIES: [&str; 4] = [
    CANARY_TITLE_SECRET_991,
    CANARY_URL_HTTPS_BANK_882,
    CANARY_PASSWORD_FIELD_773,
    CANARY_PATH_C_SECRET_664,
];

/// Retorna os canários que aparecem em `text`. Usado por testes de privacidade.
#[must_use]
pub fn canaries_found_in(text: &str) -> Vec<&'static str> {
    ALL_CANARIES
        .iter()
        .copied()
        .filter(|c| text.contains(c))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{canaries_found_in, ALL_CANARIES};

    #[test]
    fn canaries_are_unique_and_well_formed() {
        for (i, a) in ALL_CANARIES.iter().enumerate() {
            assert!(a.starts_with("CANARY_"));
            for b in ALL_CANARIES.iter().skip(i + 1) {
                assert_ne!(a, b);
                assert!(!a.contains(b) && !b.contains(a));
            }
        }
    }

    #[test]
    fn detects_each_canary_inside_text() {
        for c in ALL_CANARIES {
            let text = format!("prefixo {c} sufixo");
            assert_eq!(canaries_found_in(&text), vec![c]);
        }
        assert!(canaries_found_in("texto limpo").is_empty());
    }
}
