# Design System e Diretrizes Visuais — Second Sight (V2)

Este documento estabelece o sistema visual do **Second Sight** para a implementação em **Tauri v2 + React + TypeScript + Tailwind CSS** no Windows 11 x64, fundamentado integralmente na §8 de [`docs/SPEC.md`](docs/SPEC.md) e refinado na direção visual **V2** ([`docs/design/v2/`](docs/design/v2/README.md)).

> As 12 telas originais da especificação permanecem preservadas em [`docs/referencias/`](docs/referencias/). Os arquivos em [`docs/design/v2/`](docs/design/v2/README.md) representam a evolução visual moderna (V2) com alta hierarquia, componentes interativos detalhados e animações demonstráveis para todas as 12 telas e 4 etapas críticas do fluxo.

---

## 1. Direção visual e personalidade ("Calma Analítica")

- **Modo de uso:** *Operate* (ferramenta de trabalho diário focada em escaneabilidade, transparência e controle imediato).
- **Tom:** consultor silencioso, objetivo e honesto. Nunca punitivo, nunca gamificado com "pontuação de produtividade" e nunca intrusivo.
- **Diferenciação explícita:** não copiar a linguagem visual de Recall, ActivityWatch ou PowerToys.
- **Hierarquia da verdade:** cada cartão separa visualmente **fato observado** (contagem, janela, cobertura), **hipótese/inferência** (etiqueta explícita) e **limitação / o que não sabemos**.

---

## 2. Tokens de cor (Tema Escuro Nativo V2)

Refinamento calibrado sobre a paleta definida na §8 (`#10121A` / `#171A24` / `#1F2432` / `#EDF0FA` / `#A0A9C0` / `#9DA9FF`), com contraste mínimo **WCAG AA ≥ 4.5:1** para texto e **≥ 3:1** para controles e gráficos:

| Token CSS / Tailwind | Hex | Uso |
|---|---|---|
| `--bg-canvas` | `#0E1118` | Fundo principal da janela |
| `--bg-sidebar` | `#141824` | Barra lateral de navegação fixa (`248px`) |
| `--bg-surface` | `#1A2030` | Cartões principais e painéis |
| `--bg-surface-elevated` | `#222A3F` | Cartões elevados, hover, badges, dropdowns |
| `--border-subtle` | `rgba(157, 169, 255, 0.14)` | Bordas estruturais de 1 px |
| `--border-focus` | `#9DA9FF` | Anel de foco de teclado (`2px solid` + `2px offset`) |
| `--text-primary` | `#EEF1FA` | Títulos, métricas e corpo principal |
| `--text-secondary` | `#9EA8C4` | Subtítulos, metadados, notas de limitação |
| `--text-muted` | `#6F7A99` | Eixos de gráficos, rótulos auxiliares |
| `--accent-primary` | `#9DA9FF` | Ação primária, item ativo, barras principais |
| `--accent-soft` | `rgba(157, 169, 255, 0.14)` | Fundo de destaque sutil e chips selecionados |
| `--status-active` | `#34D399` | Estado `ATIVO` / consentido / ganho positivo *(sempre acompanhado de rótulo textual)* |
| `--status-paused` | `#FBBF24` | Estado `PAUSADO` / atenção / aguardando confirmação *(sempre com rótulo)* |
| `--status-blocked` | `#F87171` | Estado `BLOQUEADO` / `SAFE_OFF` / ação destrutiva *(sempre com rótulo)* |
| `--status-neutral` | `#64748B` | Estado `OFF` / intervalo não observado / lacuna anônima |

> **Regra de acessibilidade de cor:** nunca comunicar estado exclusivamente por cor. Todo indicador de status combina **cor + ícone/forma + rótulo textual explícito** (`OFF`, `ATIVO`, `PAUSADO`, `SAFE_OFF`, `BLOQUEADO`, `DESLIGADO`).

---

## 3. Tipografia e escala

- **Família principal:** `'Segoe UI Variable', 'Segoe UI', system-ui, sans-serif` (nativa do Windows 11, renderização limpa no WebView2).
- **Família monoespaçada (números tabulares, timers, atalhos, hashes):** `'Cascadia Mono', 'Consolas', ui-monospace, monospace` com `font-variant-numeric: tabular-nums`.
- **Escala (12 px – 28 px conforme §8):**
  - Título da tela: `26–28 px` Semibold (`letter-spacing: -0.02em`)
  - KPI numérico: `28–32 px` Bold tabular
  - Título de cartão: `15–16 px` Semibold
  - Corpo / evidência: `13.5–14 px` Regular (`line-height: 1.5`)
  - Metadados / badges / rótulos: `11.5–12 px` Medium (`uppercase` com `0.06em` apenas em micro-rótulos)

---

## 4. Layout, espaçamento e ergonomia desktop

- **Janela padrão de referência:** `1440 × 900` (mínimo suportado: `1024 × 680` com reflow limpo; suporte obrigatório a DPI **100%, 125%, 150% e 200%**).
- **Estrutura mestre:**
  - **Sidebar esquerda (`248 px`):** marca Second Sight, navegação principal (9 itens), e **Cartão Persistente de Estado Real** fixo no rodapé (mostra `OFF` / `ATIVO` / `PAUSADO` / `SAFE_OFF`, tempo restante e botão rápido de pausa/encerramento).
  - **Topbar contextual:** título + subtítulo da tela à esquerda; selos `LOCAL · SEM REDE` e status da sessão à direita (em mockups: `EXEMPLO · LOCAL`).
  - **Grade de conteúdo:** espaçamento base de `8 px`, gutters de `16–20 px`, raios de `12–16 px` nos cartões e `8–10 px` nos botões/inputs.
- **Alvos clicáveis:** altura mínima de `36–40 px` para ações desktop e foco visível completo por teclado (`Tab`, `Shift+Tab`, `Enter`, `Esc`, atalhos de navegação).

---

## 5. Regras de conteúdo e honestidade visual

1. **Zero vigilância visual:** nunca exibir miniaturas de tela, títulos de janela, caminhos de arquivo, URLs ou trechos digitados nas telas de Atividade, Dashboard, Relatórios ou Oportunidades.
2. **Lacunas explícitas:** intervalos bloqueados ou fora de observação aparecem como `Intervalo não observado` / `Lacuna anônima` (com hachura sutil neutra), nunca com o nome do app bloqueado.
3. **Sem score de produtividade:** nenhum medidor de "0–100% produtivo", nenhum ranking, nenhuma seta vermelha acusando perda automática.
4. **Automações sem botão Executar:** a tela `08 — Automações` oferece exclusivamente `Pré-visualizar`, `Exportar plano .md` e `Descartar`, com aviso explícito *"Nenhum script foi executado"*.
5. **Visão experimental claramente isolada:** a tela `12 — Painel contextual` deixa explícito o rótulo `EXPERIMENTAL · FLAG DESLIGADA POR PADRÃO · JANELA SINTÉTICA`, sem streaming e com descarte imediato.
6. **Dados ausentes não simulados:** quando não houver cobertura mínima (ex.: `< 5 min` observados ou `< 3` ensaios pareados), mostrar estado `Indisponível — amostra insuficiente` com o motivo.

---

## 6. Sistema de movimento e acessibilidade (`prefers-reduced-motion`)

Cada animação do Second Sight tem função comunicativa clara — nunca decoração distrativa:

| Tipo de movimento | Duração / curva | Uso | Comportamento em `prefers-reduced-motion` |
|---|---|---|---|
| Transição de estado de sessão | `220 ms` `cubic-bezier(0.2, 0.8, 0.2, 1)` | Alternância `OFF → ATIVO → PAUSADO → OFF` no badge lateral e tray | Troca instantânea com atualização de texto/ícone |
| Pulso de atividade local | `2.4 s` `ease-in-out` suave | Ponto discreto no cartão de estado enquanto sessão está `ATIVO` | Ponto estático sólido (sem pulso) |
| Revelação de séries e barras | `380 ms` escalonado (`40 ms`) | Entrada das barras de distribuição, timeline e gráficos de ensaio | Renderização imediata no valor final |
| Foco em evidência / passo | `180 ms` `ease-out` | Seleção de intervalo, filtro de período, foco em atalho ou confirmação | Destaque de borda instantâneo |
| Diálogo / confirmação crítica | `160 ms` scale `0.98 → 1` | Abertura de preview de exportação ou confirmação de exclusão | Abertura direta sem deslocamento |

---

## 7. Referências visuais do repositório

- **Originais preservados (12 PNGs):** [`docs/referencias/`](docs/referencias/)
- **Nova galeria V2 (12 telas + 4 etapas críticas em PNG + GIF animado + Prancha Geral V2):** [`docs/design/v2/README.md`](docs/design/v2/README.md)
- **Inventário funcional completo:** [`docs/TELAS.md`](docs/TELAS.md)
