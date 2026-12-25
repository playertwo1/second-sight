//! Núcleo de domínio do Second Sight.
//!
//! S01 entrega apenas o esqueleto do crate e o identificador de execução usado
//! pelo spike de baseline. `ConsentManager` e `PolicyEngine` chegam em S02.

use uuid::Uuid;

/// Identificador opaco de uma execução de medição (não contém dados do usuário).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RunId(Uuid);

impl RunId {
    /// Gera um identificador aleatório (UUID v4).
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    /// Representação textual canônica (forma hifenizada).
    #[must_use]
    pub fn as_hyphenated(&self) -> String {
        self.0.as_hyphenated().to_string()
    }
}

impl Default for RunId {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::RunId;

    #[test]
    fn run_ids_are_unique_and_hyphenated() {
        let a = RunId::new();
        let b = RunId::new();
        assert_ne!(a, b);
        let text = a.as_hyphenated();
        assert_eq!(text.len(), 36);
        assert_eq!(text.matches('-').count(), 4);
    }
}
