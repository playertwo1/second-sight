# S06 — Atalhos, Ensaios Pareados, Planos MD e Exportação

**Estado:** Não iniciada. **Checkpoint:** `CP6`. **PR:** `PR-05`. **Índice:** [MVP](../MVP.md).

**Resultado:** Catálogo versionado de atalhos (`R05`), tarefas declaradas (`R03`/`R04`), cálculo auditável de ensaios pareados, gerador de planos MD sem executor (`R06`) e `second-sight-export` com preview + SHA-256.

**Pré-requisito:** `CP4` aprovado. *(Executa em paralelo com [S05](S05-REGRAS-EVIDENCIAS.md) e [S07](S07-UI-BASE-01-04.md).)*

## Subfases
- [ ] **S06.1** Implementar `ShortcutCatalog` versionado (`app_id`, `version_range`, `layout`, `action`, `chord`, `docs_url`, `verified_at`) com seed inicial verificado (Windows 11, Editor, Explorer, Terminal) e estado de treino 100% manual (`AC13`).
- [ ] **S06.2** Implementar tarefas voluntárias (`R03`: ação declarada `≥ 3` ensaios; `R04`: categoria de erro `≥ 2` vezes → checklist diagnóstico sem presumir causa raiz).
- [ ] **S06.3** Implementar `TrialService::record` com cálculo pareado (`baseline_ms - alternative_ms`, mínimo `n ≥ 3` pares comparáveis, mediana + soma sem duplicação, piora explícita quando negativo, ganho potencial somente se frequência declarada — §7, `AC14`, etapa `E03`).
- [ ] **S06.4** Implementar `PlanService::draft` (`R06`) gerando planos Markdown revisáveis (objetivo, pré-requisitos, passos manuais, risco, rollback) estritamente sem executor, sem rede, sem comandos destrutivos (`AC15`).
- [ ] **S06.5** Implementar `second-sight-export` (`Preview` gerando `preview_id` + payload mínimo + `SHA-256`; `Confirm` gravando arquivo local em `.md`, `.json` ou `.csv` somente após aprovação explícita — `AC16`, `AC19`, etapa `E04`).
- [ ] **S06.6** Testar auditoria estática garantindo zero chamadas a execução de shell/processos (`Command::new`) ou injeção de teclado (`SendInput`) em `analysis` e `export`.

## Aceite (`CP6`)
- `cargo test -p second-sight-analysis -p second-sight-export` com `PASS` validando o caso numérico da §7 (`[11,12,13]` vs `[4,5,6]` → mediana `7 s`, soma `21 s`) e `AC13`, `AC14`, `AC15`, `AC16`, `AC19`.
- Exportação bloqueada se não existir `preview_id` válido; zero nomes de apps bloqueados ou contexto visual no payload exportado.
- Zero executor automático ou botão/endpoint de execução.
