# S10 — QA Final, Segurança Canário, Carga, Benchmarks e Piloto 7 Dias

**Estado:** Não iniciada. **Checkpoint:** `CP10` (**Gate do MVP 1.0**). **PR:** `PR-09`. **Índice:** [MVP](../MVP.md).

**Resultado:** Todos os critérios **P0** (`AC01–AC22`, `AC27`, `AC28`) comprovados com evidência real, benchmarks de hardware e carga de 30 dias registrados, SBOM gerada e piloto de 7 dias avaliado.

**Pré-requisito:** `CP8` e `CP9` aprovados.

## Subfases
- [ ] **S10.1** Executar suíte de segurança canário (`tests/privacy/`): rodar app fixture com strings-canário em títulos, URLs e campos de senha e provar **0 ocorrências** em `.db`, `-wal`, `-shm`, cache, logs, backup e exports (`AC07`, `AC08`).
- [ ] **S10.2** Executar testes de prompt injection simulado (`AC27`), política corrompida, bloqueio de apps corporativos/bancários mesmo na allowlist (`AC28`), lock/sleep/crash (`AC05`) e tráfego de rede zero (`AC19`).
- [ ] **S10.3** Executar teste E2E completo sobre fixture (`consentimento → sessão → transições → hipótese → revisão → 3 ensaios → export preview → exclusão em cascata`) e teste de carga sintética de **30 dias** validando dashboard `p95 ≤ 500 ms` (§7, §16).
- [ ] **S10.4** Medir e registrar benchmarks reais em hardware Windows 11 (`CPU média ≤ 2%`, `RAM ≤ 250 MiB` aberto e minimizado na bandeja, `p95 pause ≤ 1 s`, impacto de bateria — `AC24`) em `docs/qa/benchmarks-mvp.md`.
- [ ] **S10.5** Validar acessibilidade completa em DPI `100%`, `150%` e `200%`, teclado, contraste, `prefers-reduced-motion` e leitor de tela (NVDA/Narrator) (`AC26`).
- [ ] **S10.6** Executar `cargo audit`, `npm audit`, secret scan e gerar SBOM versionada em `docs/security/sbom-mvp.json`.
- [ ] **S10.7** Conduzir e documentar piloto pessoal de **7 dias** (§19: sessões de `15–30 min` só em projetos próprios/fixtures, `30` hipóteses revisadas, `≥ 3` ensaios pareados por melhoria útil) em `docs/qa/piloto-7d.md` e preencher toda a matriz em [`docs/qa/README.md`](../../qa/README.md).

## Aceite (`CP10` — Decisão Go / Reduzir / Abandonar)
- **100% dos P0 (`AC01–AC22`, `AC27`, `AC28`) = `PASS`** com comandos, logs e ambiente registrados.
- **0** violações de privacidade ou vazamentos canário; **0** requisições externas.
- `CPU ≤ 2%`, `RAM ≤ 250 MiB`, `p95 pause ≤ 1 s`, `p95 dashboard ≤ 500 ms` comprovados (ou desvios documentados com mitigação aprovada).
- **Decisão de valor (§19):** no piloto, `≥ 70%` hipóteses pertinentes (`AC25`) e `≥ 2` melhorias confirmadas. **Se falhar:** reduzir escopo para catálogo/ensaios voluntários ou abandonar coleta — nunca aumentar intrusão.
- Sem push, assinatura ou publicação de release sem autorização explícita do proprietário.
