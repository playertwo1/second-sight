# S05 — Motor de Regras (`R01`/`R02`) e Evidências

**Estado:** **Concluída (`PASS` — auditoria `claude-opus-5-6` `high` v4 em `58553a2`, 0 bloqueadores).** **Checkpoint:** `CP5`. **PR:** `PR-04`. **Índice:** [MVP](../MVP.md).

**Resultado:** Motor determinístico em `second-sight-analysis` gerando hipóteses auditáveis (`R01`, `R02`), evidência agregada, deduplicação por sessão, confiança qualitativa e feedback sem alterar fatos brutos.

**Pré-requisito:** `CP3` e `CP4` aprovados. *(Executa em paralelo com [S06](S06-ATALHOS-ENSAIOS-EXPORT.md) e [S07](S07-UI-BASE-01-04.md).)*

## Subfases
- [x] **S05.1** Implementar regra `R01@1` (par `A↔B ≥ 4` vezes em janela de `10 min` observados, mínimo `5 min` observados, sem cruzar sessão, bloqueio, idle ou lacuna — §6, `AC10`).
- [x] **S05.2** Implementar regra `R02@1` (`≥ 3` retornos curtos `< 30 s` ao mesmo app permitido, sem afirmar mesma operação nem cruzar lacunas — §6, `AC10`).
- [x] **S05.3** Anexar a toda oportunidade gerada: `rule_version`, evidência agregada (`count`, `window_ms`, `coverage`), confiança qualitativa (`low`/`medium`/`confirmed`), limitação explícita (*"O que não sabemos"*) e pergunta de confirmação (`AC11`).
- [x] **S05.4** Implementar deduplicação por `(session_id, regra, versão, alvo)`, limite máximo de `3` sugestões no resumo da sessão e ciclo de estados (`candidate → needs_confirmation → actionable/dismissed → trial → measured → archived`).
- [x] **S05.5** Implementar `SuggestionService::review` garantindo que sugestão descartada não repita na mesma sessão, reduza recorrência futura via cooldown exponencial (`2/4/8` sessões) e **nunca** altere registros de evidência bruta (`AC12`).
- [x] **S05.6** Validar sobre dataset sintético rotulado (`12/12 PASS` em `s05_rules.rs`, zero falsos positivos estruturais, zero dependência de LLM/GPU/rede).

## Aceite (`CP5`)
- `cargo test -p second-sight-analysis` com `PASS` cobrindo `AC10`, `AC11`, `AC12` e casos de borda (idle, lock, lacuna anônima, amostra `< 5 min`).
- Nenhuma mensagem de saída chama troca de aplicativo de "desperdício" ou "perda automática".
- Zero dependência de LLM, GPU ou rede no motor de regras.
