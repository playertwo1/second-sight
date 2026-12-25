# S08 — UI Fluxo: Telas `05–09`

**Estado:** Não iniciada. **Checkpoint:** `CP8`. **PR:** `PR-07`. **Índice:** [MVP](../MVP.md).

**Resultado:** Telas `05` (Oportunidades), `06` (Revisão), `07` (Atalhos), `08` (Automações) e `09` (Relatórios) ligadas ao motor de análise e exportação reais sobre fixture.

**Pré-requisito:** `CP5`, `CP6` e `CP7` aprovados. *(Executa em paralelo com [S09](S09-UI-CONTROLE-DOCTOR-PACKAGE.md).)*

## Subfases
- [ ] **S08.1** Implementar **Tela `05 — Oportunidades`** (`05-oportunidades.png` / `.gif`): mestre-detalhe (*inbox split*), prova visual de transições, metadados (`Regra`, `Janela`, `Cobertura`) e bloco explícito *"O que não sabemos"* (`AC11`).
- [ ] **S08.2** Implementar **Tela `06 — Revisão de oportunidade`** (`06-detalhe.png` / `.gif`): gráfico *dumbbell* SVG de ensaios pareados (`n ≥ 3`), painel de auditoria estatística e vereditos (`Útil · salvar`, `Não se aplica`, nota voluntária — `AC12`, `AC14`).
- [ ] **S08.3** Implementar **Tela `07 — Atalhos`** (`07-atalhos.png` / `.gif`): busca no catálogo versionado, link para documentação oficial verificada, teclado mecânico ilustrativo e marcação manual *Aprendido* (`AC13`).
- [ ] **S08.4** Implementar **Tela `08 — Automações`** (`08-automacoes.png` / `.gif`): lista de planos `.md`, checklist de passos manuais, prévia textual somente leitura e ações `Pré-visualizar .md` / `Exportar` / `Descartar` (**sem botão Executar** — `AC15`).
- [ ] **S08.5** Implementar **Tela `09 — Relatórios`** (`09-relatorios.png` / `.gif`): KPIs semanais, gráfico duplo SVG (colunas + linha de cobertura `%`) com leitor flutuante e fluxo completo de preview + confirmação de exportação `.md`/`.json`/`.csv` (`AC16`).
- [ ] **S08.6** Executar testes Vitest + fluxo sintético fim-a-fim `oportunidade → revisão → ensaio → plano → export preview`.

## Aceite (`CP8`)
- `npm run lint`, `npm run typecheck`, `npm run test` e `npm run build` com `PASS`.
- Telas `05–09` operando com dados reais de fixture, sem botões inertes e sem extrapolar ganho medido sem frequência declarada (`AC11`–`AC16`, `AC22` parcial).
- Zero botão "Executar" em `08 — Automações`; zero captura de teclas em `07 — Atalhos`.
