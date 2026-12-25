# Design System e Diretrizes Visuais — Second Sight (Obsidian Mica)

Este documento estabelece o sistema visual do **Second Sight** para a implementação em **Tauri v2 + React + TypeScript + Tailwind CSS** no Windows 11 x64, fundamentado na §8 de [`docs/SPEC.md`](docs/SPEC.md) e refinado para uma estética desktop nativa de alta precisão (**Obsidian Mica**), com luz especular superior neutra (`inset 0 1px 0`), layouts Bento assimétricos, visualizações vetoriais ricas e microinterações a 20 FPS (`3,0 s` nos GIFs de referência).

> As 12 telas originais da especificação permanecem preservadas em [`docs/referencias/`](docs/referencias/). As novas referências de alta fidelidade e animações fluidas de todas as 12 telas e 4 etapas estão em [`docs/design/v2/`](docs/design/v2/README.md).

---

## 1. Direção visual ("A ferramenta desaparece na tarefa")

- **Modo de superfície:** *Operate* — precisão, calma tipográfica, densidade saudável e familiaridade nativa do Windows 11.
- **Anti-padrões proibidos:** sem fundos com glow roxo/neon, sem excesso de pílulas coloridas em cada cartão, sem cartões aninhados em múltiplos níveis e sem jargão técnico no cabeçalho da janela.
- **Layouts sob medida por tarefa:**
  - *Onboarding (`01`):* folha editorial em duas colunas com alternância limpa "O que é observado" vs. "Nunca coletado".
  - *Visão geral (`02`):* faixa contínua de métricas separada por filetes verticais (`1 px`), barras horizontais limpas com monogramas de app e bloco de ação discreto.
  - *Oportunidades (`05`):* layout mestre-detalhe (*inbox split*) com lista limpa à esquerda e revisão + nota marginal *"O que não sabemos"* à direita.
  - *Revisão (`06`):* gráfico vetorial pareado (*dumbbell chart*) antes/depois em vez de barras genéricas.
  - *Atalhos (`07`):* estética de paleta de comandos com teclas táteis discretas.
  - *Automações (`08`):* workspace de documento Markdown com frontmatter somente leitura e **zero botão Executar**.
  - *Privacidade (`10`) e Ajustes (`11`):* listas agrupadas por filetes (`1 px`) no padrão de ajustes nativos do sistema, acompanhadas de painel monospace de diagnóstico (`Doctor`).

---

## 2. Tokens de cor (Studio Graphite)

Base neutra em carbono/grafite com contraste **WCAG AA ≥ 4.5:1** e um único acento contido reservado a seleção ativa e séries principais de dados:

| Token CSS / Tailwind | Hex / RGBA | Uso |
|---|---|---|
| `--bg-root` | `#0A0B0D` | Fundo principal da área de trabalho |
| `--bg-sidebar` | `#0F1013` | Barra lateral fixa (`228 px`) e barra de título nativa |
| `--bg-surface` | `#131519` | Painéis, listas agrupadas e faixas de métricas |
| `--bg-surface-2` | `#181B21` | Controles elevados, tooltips, popovers e tray |
| `--border` | `rgba(255, 255, 255, 0.068)` | Filetes estruturais de `1 px` |
| `--border-strong` | `rgba(255, 255, 255, 0.13)` | Bordas de botões secundários e popovers |
| `--text-1` | `#F2F3F5` | Títulos, métricas, texto principal e fundo do CTA primário |
| `--text-2` | `#9298A6` | Subtítulos, descrições e metadados |
| `--text-3` | `#5D6370` | Rótulos auxiliares, eixos de gráfico e separadores |
| `--accent` | `#6C8CFF` | Série principal de gráficos, seleção ativa e foco de teclado |
| `--ok` | `#38C985` | Ponto semântico `Ativo` / ganho positivo *(sempre com rótulo textual)* |
| `--warn` | `#E5A93B` | Ponto semântico `Pausado` / nota editorial / indicador nativo de captura |
| `--danger` | `#E56B6F` | `Bloqueado` / `SAFE_OFF` / ação destrutiva |

> **Regra de cor e acessibilidade:** nunca comunicar estado apenas por cor. Todo indicador combina ponto/ícone + rótulo textual claro (`Ativo`, `Pausado`, `Desligado`, `Bloqueado`). O botão primário usa alto contraste monocromático (`#F2F3F5` sobre `#0A0B0D`), evitando competição visual com estados semânticos.

---

## 3. Tipografia e ergonomia desktop

- **Display / títulos:** `'Segoe UI Variable Display', 'Segoe UI', system-ui, sans-serif` (`22–28 px`, peso `600`, tracking `-0.02em`).
- **Corpo e controles:** `'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif` (`12.5–13.5 px`, `line-height: 1.45`).
- **Dados, timers, atalhos e hashes:** `'Cascadia Mono', 'Consolas', ui-monospace, monospace` com `font-variant-numeric: tabular-nums`.
- **Resolução e escala:** referência `1440 × 900`, reflow limpo até `1024 × 680`, DPI **100%, 125%, 150% e 200%**, navegação completa por teclado e suporte a leitores de tela e alto contraste do Windows 11.

---

## 4. Regras de honestidade visual

1. **Zero vigilância visual:** nunca exibir miniaturas, títulos de janelas, caminhos de arquivos, URLs ou teclas digitadas.
2. **Lacunas anônimas:** períodos bloqueados aparecem apenas com hachura neutra e rótulo `Intervalo não observado`, sem identificar o aplicativo.
3. **Sem índice de produtividade:** nenhuma pontuação arbitrária ou julgamento automático de trocas de app.
4. **Automações somente leitura:** sem botão Executar; aviso explícito *"Nenhum script foi executado"*.
5. **Spike visual isolado:** rotulado como experimental (`PR-10`), feature flag desligada por padrão e borda amarela representando o indicador nativo do Windows Graphics Capture.

---

## 5. Movimento proposital e `prefers-reduced-motion`

Movimento serve exclusivamente para **feedback, continuidade espacial e mudança de estado** — nunca para coreografias lentas de abertura:

| Interação | Duração / curva | Comportamento em `prefers-reduced-motion` |
|---|---|---|
| Controles segmentados (duração, retenção, abas) | `180–220 ms` `cubic-bezier(0.16, 1, 0.3, 1)` | Troca instantânea do item ativo sem deslize |
| Seleção na lista mestre-detalhe / filtros | `150 ms` fade sutil | Troca imediata preservando foco |
| Scrubber da linha do tempo e hover de gráficos | Direto ao ponteiro (0 lag) | Tooltip atualiza por foco/teclado sem deslocamento |
| Pausa / encerramento na barra lateral ou System Tray | `150 ms` transição de estado | Atualização imediata de ícone e texto |
| Teclas no treino manual de atalhos | `120 ms` depressão sutil (`1.5 px`) | Destaque de borda estático |

---

## 6. Galeria visual do repositório

- **Originais preservados (12 PNGs):** [`docs/referencias/`](docs/referencias/)
- **Nova galeria Studio Graphite (12 telas + 4 etapas em PNG + GIF fluido + Prancha Geral):** [`docs/design/v2/README.md`](docs/design/v2/README.md)
- **Inventário funcional:** [`docs/TELAS.md`](docs/TELAS.md)
