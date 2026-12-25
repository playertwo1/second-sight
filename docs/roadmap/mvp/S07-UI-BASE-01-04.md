# S07 — UI Base: Design System Obsidian Mica, Telas `01–04` e Tray

**Estado:** Não iniciada. **Checkpoint:** `CP7`. **PR:** `PR-06`. **Índice:** [MVP](../MVP.md).

**Resultado:** Design System **Obsidian Mica** implementado em React + TypeScript + Tailwind CSS, camada IPC tipada (`src/ipc/`) e telas `01` (Onboarding), `02` (Dashboard), `03` (Sessão), `04` (Atividade) integradas ao backend Rust e System Tray.

**Pré-requisito:** `CP3` e `CP4` aprovados. *(Executa em paralelo com [S05](S05-REGRAS-EVIDENCIAS.md) e [S06](S06-ATALHOS-ENSAIOS-EXPORT.md).)*

## Subfases
- [ ] **S07.1** Implementar tokens **Obsidian Mica** (`design.md`), layout shell Windows 11 (barra de título limpa, busca `Ctrl K`, sidebar fixa com cartão de estado real) e suporte a `prefers-reduced-motion`, alto contraste e DPI `100–200%`.
- [ ] **S07.2** Implementar camada cliente IPC tipada (`src/ipc/`) sobre `invoke()` do Tauri para consentimento, sessão, atividade e estado do tray (zero `fetch`/HTTP).
- [ ] **S07.3** Implementar **Tela `01 — Onboarding`** (`docs/design/v2/telas/01-onboarding.png` / `.gif`): estado inicial `OFF`, seletor *O que é observado* ↔ *Nunca coletado* e diagrama `PolicyEngine` (`AC01`).
- [ ] **S07.4** Implementar **Tela `02 — Visão geral (Dashboard)`** (`02-dashboard.png` / `.gif`): layout Bento com gráfico de área, donut de distribuição, anel de contagem regressiva, mini-timeline e zero score de produtividade (`AC04`, `AC06`).
- [ ] **S07.5** Implementar **Tela `03 — Nova sessão`** (`03-sessao.png` / `.gif`): allowlist com bloqueios rígidos travados, controle segmentado + dial de duração (`15/30/60/90 min`) e resumo de consentimento (`AC02`, `AC03`, `AC28`).
- [ ] **S07.6** Implementar **Tela `04 — Atividade`** (`04-atividade.png` / `.gif`): swimlanes por aplicativo, scrubber com tooltip flutuante, lacunas anônimas hachuradas e tabela limpa sem títulos/URLs/miniaturas (`AC07`, `AC09`).
- [ ] **S07.7** Criar testes de componentes (Vitest) cobrindo navegação por teclado, estados vazios/OFF/erro e validação de dados reais sobre fixture.

## Aceite (`CP7`)
- `npm run lint`, `npm run typecheck`, `npm run test` e `npm run build` com `PASS`.
- Telas `01–04` operando com dados reais da fixture via IPC Tauri (nenhum dado hardcoded de tela, nenhum botão inerte).
- Foco por teclado, contraste WCAG AA, DPI `100/150/200%` e `prefers-reduced-motion` conferidos (`AC26` parcial).
- Fidelidade visual conferida contra `docs/design/v2/telas/01`–`04`.
