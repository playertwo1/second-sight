# S06 — Atalhos, Ensaios Pareados, Planos MD e Exportação

**Estado:** **Concluída (`PASS` — auditoria `claude-opus-5-6` `high` v4 em `58553a2`, 0 bloqueadores).** **Checkpoint:** `CP6`. **PR:** `PR-05`. **Índice:** [MVP](../MVP.md).

**Resultado:** Catálogo versionado de atalhos (`R05`), tarefas declaradas (`R03`/`R04`), cálculo auditável de ensaios pareados, gerador de planos MD sem executor (`R06`) e `second-sight-export` com preview + SHA-256.

**Pré-requisito:** `CP4` aprovado. *(Executa em paralelo com [S05](S05-REGRAS-EVIDENCIAS.md) e [S07](S07-UI-BASE-01-04.md).)*

## Subfases
- [x] **S06.1** Implementar `ShortcutCatalog` versionado (`app_id`, `version_range` com suporte a `YYH1`/`YYH2` e semver inclusivo, `layout`, `action`, `chord`, `docs_url`, `verified_at`) com seed inicial verificado (Windows 11, Editor, Explorer, Terminal) e estado de treino 100% manual (`AC13`).
- [x] **S06.2** Implementar tarefas voluntárias (`R03`: ação declarada `≥ 3` ensaios; `R04`: categoria de erro normalizada `≥ 2` vezes → checklist diagnóstico sem presumir causa raiz).
- [x] **S06.3** Implementar `TrialService::record` com cálculo pareado (`baseline_ms - alternative_ms`, mínimo `n ≥ 3` pares comparáveis, mediana `7 s` + soma `21 s` sem duplicação, piora explícita quando negativo, ganho potencial somente se frequência declarada — §7, `AC14`, etapa `E03`).
- [x] **S06.4** Implementar `PlanService::draft` (`R06`) gerando planos Markdown revisáveis (objetivo escapado, entradas/saídas, pré-requisitos, passos manuais, riscos, rollback) estritamente sem executor, sem rede e sem comandos destrutivos (`AC15`).
- [x] **S06.5** Implementar `second-sight-export` (`Preview` gerando `preview_id` + payload mínimo filtrado + `SHA-256`; `Confirm` gravando arquivo local em `.md`, `.json` ou `.csv` neutralizado somente após aprovação explícita, rejeitando UNC/ADS/canários/apps bloqueados — `AC16`, `AC19`, etapa `E04`).
- [x] **S06.6** Testar auditoria estática garantindo zero chamadas a execução de shell/processos (`Command::new`) ou injeção de teclado (`SendInput`) em `analysis` e `export` (`10/10` + `7/7` `PASS`).

## Aceite (`CP6`)
- `cargo test -p second-sight-analysis -p second-sight-export` com `PASS` validando o caso numérico da §7 (`[11,12,13]` vs `[4,5,6]` → mediana `7 s`, soma `21 s`) e `AC13`, `AC14`, `AC15`, `AC16`, `AC19`.
- Exportação bloqueada se não existir `preview_id` válido; zero nomes de apps bloqueados ou contexto visual no payload exportado.
- Zero executor automático ou botão/endpoint de execução.
