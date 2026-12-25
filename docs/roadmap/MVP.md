# Etapa: MVP 1.0 + Spike Visual (Second Sight)

**Estado:** **MVP 1.0 (Metadados) concluído nos portões automatizados (`CP0`–`CP10` aprovados em auditoria independente `claude-opus-5-6` `high`, commit `6076bc7`); piloto humano de 7 dias em `PENDING_HUMAN_PILOT` e `S11` (Spike Visual) bloqueada até aprovação humana explícita.** Atualizado em 25/12/2026.

**Objetivo:** Entregar o consultor individual local para Windows 11 (`Tauri v2 + Rust + React/TS`) validado com piloto de 7 dias e zero vazamento de privacidade. **Critério de abandono/redução:** se no `CP10` a coleta de metadados não agregar valor real (`< 70%` hipóteses úteis ou `< 2` melhorias confirmadas), remover a coleta em vez de ampliar intrusão.

**Decisões:** [`docs/SPEC.md`](../SPEC.md) · [`ADR-001`](../adr/ADR-001-stack-tauri-rust-react.md) · [`design.md`](../../design.md). **Princípio:** provar privacidade e integridade do core antes de construir UI avançada ou visão.

Este arquivo é só um índice. Para trabalhar numa fatia, leia apenas o documento dela.

| Fatia | PR | Resultado | Checkpoint | Estado | Documento |
|---|---|---|---|---|---|
| **S00** | `PR-01a` | Referências §14 e crates Tauri/Rust auditados; licença e ADRs 002–004 fechadas | **CP0** | **Concluída (`PASS`)** | [S00 — Pesquisa, Licenças e ADRs](mvp/S00-PESQUISA-LICENCAS-ADRS.md) |
| **S01** | `PR-01b` | Workspace Tauri/Rust/React, app fixture sintético e baseline CPU/RAM/lock medidos | **CP1** | **Concluída (`PASS`)** | [S01 — Workspace, Fixture e Baseline](mvp/S01-WORKSPACE-FIXTURE-BASELINE.md) |
| **S02** | `PR-02a` | `ConsentManager`, `PolicyEngine` fail-closed e blocklist rígida (`AC28`) provados | **CP2** | **Concluída (`PASS`)** | [S02 — Core: Consentimento e PolicyEngine](mvp/S02-CORE-CONSENTIMENTO-POLICY.md) |
| **S03** | `PR-02b` | Sensor Windows (`GetLastInputInfo`/app permitido), corte lock/sleep e System Tray real | **CP3** | **Concluída (`PASS`)** | [S03 — Platform Windows e System Tray](mvp/S03-PLATFORM-WINDOWS-TRAY.md) |
| **S04** | `PR-03` | 18 tabelas SQLite WAL/FK, `Intervalizer`, retenção, exclusão em cascata e backup | **CP4** | **Concluída (`PASS`)** | [S04 — Storage SQLite WAL e Intervalizer](mvp/S04-STORAGE-SQLITE-INTERVALIZER.md) |
| **S05** | `PR-04` | Motor determinístico `R01`/`R02`, evidências, deduplicação e feedback imutável | **CP5** | **Concluída (`PASS`)** | [S05 — Regras R01/R02 e Evidências](mvp/S05-REGRAS-EVIDENCIAS.md) |
| **S06** | `PR-05` | Catálogo de atalhos (`R05`), ensaios pareados, planos MD sem executor e export preview | **CP6** | **Concluída (`PASS`)** | [S06 — Atalhos, Ensaios, Planos e Export](mvp/S06-ATALHOS-ENSAIOS-EXPORT.md) |
| **S07** | `PR-06` | Design System Obsidian Mica + telas `01–04` e System Tray integrados via IPC | **CP7** | **Concluída (`PASS`)** | [S07 — UI Base: Telas 01–04 e Tray](mvp/S07-UI-BASE-01-04.md) |
| **S08** | `PR-07` | Telas `05–09` completas (Oportunidades, Revisão, Atalhos, Automações, Relatórios) | **CP8** | **Concluída (`PASS`)** | [S08 — UI Fluxo: Telas 05–09](mvp/S08-UI-FLUXO-05-09.md) |
| **S09** | `PR-08` | Telas `10–11`, `Doctor` redigido, scripts PowerShell e instalador Windows sem admin | **CP9** | **Concluída (`PASS`)** | [S09 — UI Controle, Doctor e Packaging](mvp/S09-UI-CONTROLE-DOCTOR-PACKAGE.md) |
| **S10** | `PR-09` | Portões P0 automatizados, canário, carga 30d, benchmarks, SBOM e protocolo piloto 7d | **CP10** | **Automatizados `PASS` · Piloto 7d `PENDING_HUMAN_PILOT`** | [S10 — QA, Segurança Canário e Piloto](mvp/S10-QA-SEGURANCA-PILOTO.md) |
| **S11** | `PR-10` | Spike visual one-shot (`12`) só em fixture, indicador nativo, `0 B` persistidos (`AC23`) | **CP11** | **Bloqueada (aguarda piloto 7d + aprovação humana)** | [S11 — Spike Visual Isolado](mvp/S11-SPIKE-VISUAL.md) |

## Regras da etapa
- **Ordem dos checkpoints:** nenhuma fatia avança sem o checkpoint pré-requisito fechado com evidência real (`PASS`).
- **Isolamento de dados:** usar exclusivamente fixtures sintéticas em código, testes e CI; nunca commitar `.db`, logs reais ou dados privados.
- **Limites invioláveis:** zero servidor HTTP, zero persistência de texto/título/URL/frame, zero executor automático de scripts e revisão humana obrigatória em política, plataforma, IPC, migrações e release.
- **Registro por marco:** ao fechar cada `CPn`, marcar `[x]` com comando/resultado no arquivo da fatia e atualizar o estado neste índice.
