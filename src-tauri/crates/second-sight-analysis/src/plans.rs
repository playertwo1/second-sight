//! Gerador de planos revisáveis em Markdown (`R06`, `AC15`).
//!
//! Estritamente sem executor, sem rede e sem geração de comandos destrutivos.
//! O Second Sight apenas produz rascunhos revisáveis pelo usuário.

use second_sight_core::{AutomationPlan, DomainError, PlanService as CorePlanService};
use uuid::Uuid;

/// Tamanho máximo permitido para a descrição voluntária do usuário.
pub const MAX_PLAN_DESCRIPTION_LEN: usize = 500;

/// Templates seguros suportados pelo gerador de planos (`R06`).
pub const SAFE_TEMPLATE_IDS: &[&str] = &[
    "manual_checklist",
    "organize_synthetic_copies",
    "shortcut_practice_plan",
    "diagnostic_review",
];

/// Padrões destrutivos bloqueados em descrições voluntárias (`AC15`).
const DESTRUCTIVE_PATTERNS: &[&str] = &[
    "rm -rf",
    "rm -fr",
    "del /f",
    "del /s",
    "rd /s",
    "rmdir /s",
    "remove-item -recurse",
    "format c:",
    "diskpart",
    "bcdedit",
    "drop table",
    "truncate table",
    "reg delete",
    "shutdown /r",
    "shutdown /s",
    "taskkill /f",
];

/// Implementação determinística e sem executor de [`CorePlanService`].
#[derive(Debug, Default)]
pub struct MarkdownPlanService;

impl MarkdownPlanService {
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

fn contains_destructive_pattern(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    DESTRUCTIVE_PATTERNS
        .iter()
        .any(|pattern| lower.contains(pattern))
}

fn render_template(safe_template_id: &str, description: &str) -> (String, String, String) {
    let (title, risk, extra_steps) = match safe_template_id {
        "organize_synthetic_copies" => (
            "Plano revisável — Organizar cópias sintéticas",
            "low",
            "1. Criar uma pasta separada de destino contendo apenas cópias sintéticas de teste.\n\
             2. Conferir manualmente quais arquivos devem ser movidos antes de qualquer ação.\n\
             3. Mover um pequeno lote por vez e validar a contagem após cada etapa.",
        ),
        "shortcut_practice_plan" => (
            "Plano revisável — Treino manual de atalhos",
            "low",
            "1. Selecionar até 3 atalhos verificados para a versão e layout atuais.\n\
             2. Praticar manualmente cada combinação durante 5 minutos em tarefa real de baixo risco.\n\
             3. Registrar o resultado manualmente (aprendido / precisa revisar) no catálogo.",
        ),
        "diagnostic_review" => (
            "Plano revisável — Revisão diagnóstica",
            "low",
            "1. Confirmar pré-requisitos e versão do aplicativo antes de repetir a tarefa.\n\
             2. Isolar um único passo por vez para comparar esperado vs observado.\n\
             3. Documentar observações sem presumir causa raiz até validar em teste controlado.",
        ),
        _ => (
            "Plano revisável — Checklist manual",
            "low",
            "1. Revisar as entradas e saídas esperadas da tarefa declarada.\n\
             2. Executar cada etapa manualmente, conferindo o resultado intermediário.\n\
             3. Registrar o tempo gasto apenas se desejar comparar antes/depois.",
        ),
    };

    let markdown = format!(
        "# {title}\n\n\
         > **Aviso:** O Second Sight **não executa** este plano automaticamente. \
         Este documento é apenas um rascunho revisável para execução manual pelo usuário.\n\n\
         ## Objetivo\n\
         {description}\n\n\
         ## Pré-requisitos\n\
         - Confirmar que a tarefa envolve apenas arquivos e ambientes autorizados.\n\
         - Fazer revisão humana de cada passo antes de aplicar qualquer mudança.\n\
         - Confirmar existência de backup ou cópia de segurança quando aplicável.\n\n\
         ## Passos manuais\n\
         {extra_steps}\n\n\
         ## Riscos\n\
         - Nível estimado: `{risk}`.\n\
         - Mudanças manuais incorretas podem exigir reversão; nunca execute passos não revisados.\n\n\
         ## Rollback\n\
         - Interromper imediatamente se o resultado divergir do esperado.\n\
         - Reverter manualmente apenas os arquivos alterados utilizando a cópia de segurança.\n\
         - Remover ou arquivar este rascunho se deixar de ser aplicável.\n"
    );

    (title.to_owned(), risk.to_owned(), markdown)
}

impl CorePlanService for MarkdownPlanService {
    fn draft(
        &self,
        task_id: Uuid,
        voluntary_description: &str,
        safe_template_id: &str,
    ) -> Result<AutomationPlan, DomainError> {
        let description = voluntary_description.trim();
        let template_id = safe_template_id.trim();

        if description.is_empty() || description.chars().count() > MAX_PLAN_DESCRIPTION_LEN {
            return Err(DomainError::invalid_input(
                "descrição voluntária vazia ou acima do limite permitido",
            ));
        }

        if contains_destructive_pattern(description) {
            return Err(DomainError::denied_scope(
                "descrição contém padrão destrutivo não permitido",
            ));
        }

        if !SAFE_TEMPLATE_IDS.contains(&template_id) {
            return Err(DomainError::invalid_input(
                "template de plano não reconhecido",
            ));
        }

        let (title, risk, plan_markdown) = render_template(template_id, description);

        Ok(AutomationPlan {
            id: Uuid::new_v4(),
            task_id,
            title,
            plan_markdown,
            risk,
            status: "draft".to_owned(),
            created_at: "1970-01-01T00:00:00Z".to_owned(),
        })
    }
}
