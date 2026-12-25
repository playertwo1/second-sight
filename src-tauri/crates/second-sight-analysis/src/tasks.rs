//! Tarefas voluntárias declaradas pelo usuário (`R03` e `R04`).
//!
//! - `R03`: ação declarada manualmente com `>= 3` ensaios gera sugestão de
//!   treino/atalho ou plano revisável.
//! - `R04`: categoria de erro declarada `>= 2` vezes gera checklist diagnóstico
//!   neutro, sem presumir causa raiz.

use std::collections::BTreeMap;
use std::sync::Mutex;

use second_sight_core::{DomainError, OpportunityConfidence, UserTask};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Mínimo de ensaios para disparar `R03`.
pub const R03_MIN_TRIALS: u64 = 3;

/// Mínimo de ocorrências declaradas da mesma categoria de erro para disparar `R04`.
pub const R04_MIN_ERROR_OCCURRENCES: u64 = 2;

/// Versão atual das regras `R03`/`R04`.
pub const TASK_RULE_VERSION: u32 = 1;

/// Tamanho máximo permitido para título de tarefa declarada.
pub const MAX_TASK_TITLE_LEN: usize = 200;

/// Tamanho máximo permitido para categoria ou nota voluntária curta.
pub const MAX_CATEGORY_LEN: usize = 120;

/// Registro voluntário de uma ocorrência de categoria de erro declarada pelo usuário.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorOccurrence {
    #[serde(with = "second_sight_core::domain::uuid_serde")]
    pub id: Uuid,
    #[serde(with = "second_sight_core::domain::uuid_serde")]
    pub task_id: Uuid,
    pub category: String,
    pub note: Option<String>,
    pub created_at: String,
}

/// Tipo de sugestão derivada de tarefas voluntárias (`R03`/`R04`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskSuggestionKind {
    TrainingOrShortcut,
    DiagnosticChecklist,
}

/// Sugestão explicável gerada pelas regras `R03` ou `R04`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskSuggestion {
    pub rule_key: String,
    pub rule_version: u32,
    #[serde(with = "second_sight_core::domain::uuid_serde")]
    pub task_id: Uuid,
    pub kind: TaskSuggestionKind,
    pub title: String,
    pub hypothesis: String,
    pub evidence_count: u64,
    pub confidence: OpportunityConfidence,
    pub checklist: Vec<String>,
    pub limitation: String,
    pub next_action: String,
}

fn fold_category_char(c: char) -> Option<char> {
    if ('\u{0300}'..='\u{036F}').contains(&c) {
        return None;
    }
    let folded = match c {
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
    Some(folded)
}

fn normalize_error_category(raw: &str) -> String {
    let mut folded = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if let Some(c) = fold_category_char(ch) {
            for lc in c.to_lowercase() {
                folded.push(lc);
            }
        }
    }
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Registro em memória de tarefas declaradas e ocorrências de erro (`R03`/`R04`).
#[derive(Debug, Default)]
pub struct VoluntaryTaskRegistry {
    state: Mutex<RegistryState>,
}

#[derive(Debug, Default)]
struct RegistryState {
    tasks: Vec<UserTask>,
    errors: Vec<ErrorOccurrence>,
}

impl VoluntaryTaskRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Declara uma nova tarefa voluntária do usuário.
    pub fn declare_task(
        &self,
        title: &str,
        intent_category: &str,
        created_at: &str,
    ) -> Result<UserTask, DomainError> {
        let title_trim = title.trim();
        let intent_trim = intent_category.trim();
        if title_trim.is_empty() || title_trim.chars().count() > MAX_TASK_TITLE_LEN {
            return Err(DomainError::invalid_input(
                "título da tarefa inválido ou acima do limite",
            ));
        }
        if intent_trim.is_empty() || intent_trim.chars().count() > MAX_CATEGORY_LEN {
            return Err(DomainError::invalid_input(
                "categoria de intenção inválida ou acima do limite",
            ));
        }

        let task = UserTask {
            id: Uuid::new_v4(),
            title: title_trim.to_owned(),
            intent_category: intent_trim.to_owned(),
            created_at: created_at.to_owned(),
            archived: false,
        };

        let mut guard = self
            .state
            .lock()
            .map_err(|_| DomainError::policy_unavailable("registro de tarefas indisponível"))?;
        guard.tasks.push(task.clone());
        Ok(task)
    }

    /// Registra uma categoria de erro declarada manualmente para uma tarefa.
    pub fn record_error_category(
        &self,
        task_id: Uuid,
        category: &str,
        note: Option<&str>,
        created_at: &str,
    ) -> Result<ErrorOccurrence, DomainError> {
        let category_trim = category.trim();
        if category_trim.is_empty() || category_trim.chars().count() > MAX_CATEGORY_LEN {
            return Err(DomainError::invalid_input(
                "categoria de erro inválida ou acima do limite",
            ));
        }
        let sanitized_note = match note {
            Some(n) => {
                let t = n.trim();
                if t.is_empty() {
                    None
                } else if t.chars().count() > MAX_TASK_TITLE_LEN {
                    return Err(DomainError::invalid_input(
                        "nota voluntária acima do limite permitido",
                    ));
                } else {
                    Some(t.to_owned())
                }
            }
            None => None,
        };

        let mut guard = self
            .state
            .lock()
            .map_err(|_| DomainError::policy_unavailable("registro de tarefas indisponível"))?;
        if !guard.tasks.iter().any(|t| t.id == task_id) {
            return Err(DomainError::invalid_input("tarefa não encontrada"));
        }

        let occurrence = ErrorOccurrence {
            id: Uuid::new_v4(),
            task_id,
            category: normalize_error_category(category_trim),
            note: sanitized_note,
            created_at: created_at.to_owned(),
        };
        guard.errors.push(occurrence.clone());
        Ok(occurrence)
    }

    /// Avalia `R03`: ação declarada com `>= 3` ensaios gera sugestão de treino/atalho
    /// ou plano revisável.
    pub fn evaluate_r03(
        &self,
        task_id: Uuid,
        trial_count: u64,
    ) -> Result<Option<TaskSuggestion>, DomainError> {
        let guard = self
            .state
            .lock()
            .map_err(|_| DomainError::policy_unavailable("registro de tarefas indisponível"))?;
        let task = guard
            .tasks
            .iter()
            .find(|t| t.id == task_id)
            .ok_or_else(|| DomainError::invalid_input("tarefa não encontrada"))?;

        if trial_count < R03_MIN_TRIALS {
            return Ok(None);
        }

        Ok(Some(TaskSuggestion {
            rule_key: "R03".to_owned(),
            rule_version: TASK_RULE_VERSION,
            task_id,
            kind: TaskSuggestionKind::TrainingOrShortcut,
            title: format!("Treino de atalho ou plano revisável: {}", task.title),
            hypothesis: "A ação foi praticada em múltiplos ensaios; um atalho verificado ou plano manual revisável pode reduzir etapas repetidas.".to_owned(),
            evidence_count: trial_count,
            confidence: OpportunityConfidence::Medium,
            checklist: vec![
                "Confirmar a versão e o layout do aplicativo antes de escolher um atalho.".to_owned(),
                "Revisar se um plano Markdown manual cobre os passos repetidos sem automação oculta.".to_owned(),
                "Registrar novos ensaios pareados somente se o fluxo for comparável.".to_owned(),
            ],
            limitation: "A contagem de ensaios vem de declaração voluntária e não mede frequência diária real.".to_owned(),
            next_action: "Consultar o catálogo verificado de atalhos ou gerar um rascunho de plano MD.".to_owned(),
        }))
    }

    /// Avalia `R04`: cada categoria de erro declarada `>= 2` vezes gera um
    /// checklist diagnóstico neutro, sem presumir causa raiz.
    pub fn evaluate_r04(&self, task_id: Uuid) -> Result<Vec<TaskSuggestion>, DomainError> {
        let guard = self
            .state
            .lock()
            .map_err(|_| DomainError::policy_unavailable("registro de tarefas indisponível"))?;
        let task = guard
            .tasks
            .iter()
            .find(|t| t.id == task_id)
            .ok_or_else(|| DomainError::invalid_input("tarefa não encontrada"))?;

        let mut counts: BTreeMap<String, u64> = BTreeMap::new();
        for err in guard.errors.iter().filter(|e| e.task_id == task_id) {
            let key = normalize_error_category(&err.category);
            *counts.entry(key).or_insert(0) += 1;
        }

        let mut suggestions = Vec::new();
        for (category, count) in counts {
            if count >= R04_MIN_ERROR_OCCURRENCES {
                suggestions.push(TaskSuggestion {
                    rule_key: "R04".to_owned(),
                    rule_version: TASK_RULE_VERSION,
                    task_id,
                    kind: TaskSuggestionKind::DiagnosticChecklist,
                    title: format!("Checklist diagnóstico ({category}) — {}", task.title),
                    hypothesis: format!(
                        "A categoria de erro \"{category}\" foi declarada {count} vezes; revisar etapas de diagnóstico pode ajudar a identificar o ponto de falha sem presumir causa raiz."
                    ),
                    evidence_count: count,
                    confidence: OpportunityConfidence::Medium,
                    checklist: vec![
                        "Verificar se os pré-requisitos da tarefa estavam atendidos antes da tentativa.".to_owned(),
                        "Comparar o resultado esperado com o resultado observado de forma isolada.".to_owned(),
                        "Confirmar se houve mudança recente de versão, configuração ou layout.".to_owned(),
                        "Reproduzir apenas o menor passo necessário em ambiente seguro, sem assumir a causa raiz.".to_owned(),
                    ],
                    limitation: "O sistema não observou o erro interno nem inspecionou conteúdo; não há causa raiz presumida.".to_owned(),
                    next_action: "Percorrer o checklist manualmente e confirmar se o item é útil.".to_owned(),
                });
            }
        }
        Ok(suggestions)
    }
}
