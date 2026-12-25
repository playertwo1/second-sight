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

/// Padrões simples de pipeline/injeção bloqueados em descrições voluntárias (`AC15`).
const BLOCKED_SHELL_TARGETS: &[&str] = &[
    "bash",
    "sh",
    "zsh",
    "pwsh",
    "powershell",
    "iex",
    "cmd",
    "bash.exe",
    "sh.exe",
    "pwsh.exe",
    "powershell.exe",
    "cmd.exe",
];

fn clean_token(raw: &str) -> &str {
    raw.trim_matches(|c: char| matches!(c, '(' | ')' | '\'' | '"' | '`' | ',' | ';'))
}

fn is_rm_destructive_flag(token: &str) -> bool {
    let t = clean_token(token);
    if t == "--recursive" || t == "--force" {
        return true;
    }
    if let Some(short) = t.strip_prefix('-') {
        if !short.is_empty()
            && !short.starts_with('-')
            && short.bytes().all(|b| b.is_ascii_alphabetic())
            && short.bytes().any(|b| matches!(b, b'r' | b'f'))
        {
            return true;
        }
    }
    false
}

fn is_ps_destructive_flag(token: &str) -> bool {
    let t = clean_token(token);
    let base = t.split_once(':').map_or(t, |(name, _)| name);
    matches!(base, "-recurse" | "-force")
}

fn is_cmd_destructive_flag(token: &str) -> bool {
    let t = clean_token(token);
    t.starts_with('/')
        && t[1..]
            .split('/')
            .any(|flag| matches!(flag, "s" | "q" | "f"))
}

fn is_format_arg(token: &str) -> bool {
    let t = clean_token(token);
    let bytes = t.as_bytes();
    let is_drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    let is_flag = matches!(t, "/q" | "/x" | "/y")
        || t.starts_with("/fs:")
        || t.starts_with("/v:")
        || t.starts_with("/p:");
    is_drive || is_flag
}

fn is_destructive_iex_call(lower: &str) -> bool {
    let bytes = lower.as_bytes();
    let mut search_from = 0;
    while let Some(rel) = lower[search_from..].find("iex") {
        let start = search_from + rel;
        let end = start + 3;
        let before_ok = start == 0
            || !bytes[start - 1].is_ascii_alphanumeric()
                && bytes[start - 1] != b'_'
                && bytes[start - 1] != b'-';
        if before_ok {
            let mut idx = end;
            while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
                idx += 1;
            }
            if idx < bytes.len() && bytes[idx] == b'(' {
                return true;
            }
        }
        search_from = end;
    }
    false
}

fn has_destructive_command_segment(segment: &str, after_pipe: bool) -> bool {
    let tokens: Vec<&str> = segment
        .split_whitespace()
        .map(clean_token)
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return false;
    }

    if after_pipe {
        let mut idx = 0;
        while idx < tokens.len() && matches!(tokens[idx], "sudo" | "env") {
            idx += 1;
        }
        if let Some(target) = tokens.get(idx) {
            if BLOCKED_SHELL_TARGETS.contains(target) {
                return true;
            }
        }
    }

    for (idx, &tok) in tokens.iter().enumerate() {
        let rest = &tokens[idx + 1..];
        match tok {
            "diskpart" | "bcdedit" | "invoke-expression" => return true,
            "rm" if rest.iter().any(|t| is_rm_destructive_flag(t)) => return true,
            "remove-item" | "ri" if rest.iter().any(|t| is_ps_destructive_flag(t)) => return true,
            "del" | "erase" | "rd" | "rmdir" if rest.iter().any(|t| is_cmd_destructive_flag(t)) => {
                return true;
            }
            "format" if rest.iter().any(|t| is_format_arg(t)) => return true,
            "cipher"
                if rest
                    .iter()
                    .any(|t| *t == "/w" || t.starts_with("/w:") || t.starts_with("/w/")) =>
            {
                return true;
            }
            "reg" if rest.first() == Some(&"delete") => return true,
            "shutdown" if rest.iter().any(|t| matches!(*t, "/r" | "/s" | "/p")) => return true,
            "taskkill" if rest.contains(&"/f") => return true,
            "delete" if rest.first() == Some(&"from") => return true,
            "drop" if matches!(rest.first(), Some(&"table" | &"database")) => return true,
            "truncate" if rest.first() == Some(&"table") => return true,
            _ => {}
        }
    }

    false
}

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
    if is_destructive_iex_call(&lower) {
        return true;
    }

    // Divide por separadores de pipeline/comando preservando detecção de `| <shell>`.
    let mut after_pipe = false;
    let mut start = 0usize;
    for (idx, ch) in lower.char_indices() {
        if matches!(ch, '|' | ';' | '&') {
            let segment = &lower[start..idx];
            if has_destructive_command_segment(segment, after_pipe) {
                return true;
            }
            after_pipe = ch == '|';
            start = idx + ch.len_utf8();
        }
    }
    let tail = &lower[start..];
    has_destructive_command_segment(tail, after_pipe)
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
         ## Entradas e saídas esperadas\n\
         - Entradas esperadas: apenas itens ou cópias explicitamente selecionados e autorizados pelo usuário.\n\
         - Saídas esperadas: resultado revisável produzido manualmente, sem efeitos colaterais não aprovados.\n\n\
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
        if voluntary_description.contains(['\r', '\n']) {
            return Err(DomainError::invalid_input(
                "descrição voluntária não pode conter quebras de linha",
            ));
        }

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
        if title.contains(['\r', '\n']) {
            return Err(DomainError::invalid_input(
                "título do plano não pode conter quebras de linha",
            ));
        }

        Ok(AutomationPlan {
            id: Uuid::new_v4(),
            task_id,
            title,
            plan_markdown,
            risk,
            status: "draft".to_owned(),
            created_at: second_sight_storage::current_utc_iso(),
        })
    }
}
