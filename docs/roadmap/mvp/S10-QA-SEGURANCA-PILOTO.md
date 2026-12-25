# S10 — QA Final, Segurança Canário, Carga, Benchmarks e Piloto 7 Dias

**Estado:** **Portões automatizados concluídos (`PASS` em auditoria independente `claude-opus-5-6` `high` v3, commit `6076bc7`, 0 bloqueadores)**; piloto pessoal de 7 dias em **`PENDING_HUMAN_PILOT`**. **Checkpoint:** `CP10` (**Gate do MVP 1.0**). **PR:** `PR-09`. **Índice:** [MVP](../MVP.md).

**Resultado:** Todos os portões automatizados P0 (`AC01–AC22`, `AC27`, `AC28`), pipeline real via `AppState` (`WindowsActivitySource` → `ActivitySampler` → `SessionIntervalizer` → `Storage` + `recover_open_session`), carga sintética de 30 dias (`p95 = 1,692 ms`), SBOM CycloneDX 1.5 (`741` componentes), benchmarks reais e protocolo do piloto de 7 dias entregues e validados.

**Pré-requisito:** `CP8` e `CP9` aprovados (`52728e4`).

## Subfases
- [x] **S10.1** Suíte canário executada em [`src-tauri/tests/s10_privacy_e2e_load.rs`](../../../src-tauri/tests/s10_privacy_e2e_load.rs) (`tests/privacy/README.md`): varredura binária de `.db`, `-wal`, `-shm`, backup e exports `.md`/`.json`/`.csv` com **0 ocorrências** de canários e apps bloqueados + bloqueio de URLs/caminhos/canários em notas (`review.rs`) e planos (`plans.rs`). *(Nota honesta: varredura da pasta de dados WebView2 e janela fixture ao vivo pendente de execução humana no piloto — `AC07` marcado `PARTIAL_PASS`.)*
- [x] **S10.2** Testes de prompt injection (`AC27`), política corrompida, bloqueio das 9 categorias distintas da `HardDenyList` (`AC28`), lock/suspend/logoff/disconnect/crash (`AC05`, `AC20`) e rede zero (`AC19`: `src-tauri/clippy.toml` `disallowed-types`, ESLint `no-restricted-globals`, `scripts/doctor.ps1` em toda `src/`, controles negativos em `s10_2_ac19`) — **`PASS`**.
- [x] **S10.3** E2E completo sobre pipeline real (`AppState` com sensor injetável a `500 ms`, `confirm → coleta → pause → resume → stop → agregados → recover_open_session` + `AllData` deletion) e carga sintética de **30 dias** (`30` sessões, `6 000` intervalos, `25` execuções): **`p50 = 1,378 ms`, `p95 = 1,692 ms`, `max = 1,887 ms`** (meta `≤ 500 ms`).
- [x] **S10.4** Benchmarks reais registrados em [`docs/qa/benchmarks-mvp.md`](../../qa/benchmarks-mvp.md) (core 10 min `0,001%` CPU / `5,656 MiB`, tray `~5 MiB` / `0` WebView2, `pause p95 = 83,4 µs`, `dist/` `383,3 KiB`; pendências honestas: sessão real de 30 min e bateria — `AC24` `PARTIAL_PASS`).
- [x] **S10.5** Acessibilidade validada em código/CSS/Vitest (`--text-3` WCAG AA, `reduced-motion`, `high-contrast`, `forced-colors`, `Ctrl+K`/`Escape`, ARIA); conferência manual com NVDA/Narrator e DPI 150%/200% registrada como `PENDING_HUMAN_QA` (`AC26` `PARTIAL_PASS`).
- [x] **S10.6** `npm audit --json` (`EXIT 0`, `0` vulnerabilidades), varredura de segredos (`0` ocorrências em `147` arquivos) e SBOM CycloneDX 1.5 gerada por [`scripts/generate-sbom.ps1`](../../../scripts/generate-sbom.ps1) (compatível PS 5.1 e PS 7+) em [`docs/security/sbom-mvp.json`](../../security/sbom-mvp.json) (`741` componentes: `427` Cargo [`419` externos com SHA-256 + `8` locais] + `314` npm). *Nota:* `cargo audit` não instalado neste PC (documentado honestamente em `benchmarks-mvp.md`).
- [ ] **S10.7** **Piloto pessoal humano de 7 dias (`PENDING_HUMAN_PILOT`)**: protocolo, diário e critérios Go/Reduzir/Abandonar prontos em [`docs/qa/piloto-7d.md`](../../qa/piloto-7d.md) e matriz `AC01–AC28` consolidada em [`docs/qa/README.md`](../../qa/README.md). Aguarda execução de 7 dias corridos de uso real pelo proprietário.

## Evidências reais (`CP10` — 25/12/2026, commit `6076bc7`)
- `cargo fmt --all -- --check`: **`PASS`**
- `cargo check --locked -p second-sight --features tauri/custom-protocol`: **`PASS`**
- `cargo clippy --workspace --all-targets --locked -- -D warnings` (com `src-tauri/clippy.toml` `disallowed-types`): **`PASS`**
- `cargo test --workspace --locked`: **`163/163 PASS`** (incluindo **`9/9`** em `s10_privacy_e2e_load`)
- `npm run lint` (ESLint `no-restricted-globals`), `npm run typecheck`, `npm run test` (`18/18`), `npm run build`: **`PASS`**
- `scripts/doctor.ps1`: **`7/7 PASS`**
- Auditoria independente `claude-opus-5-6` (`effort: "high"`, v3): **`VEREDITO: APROVADO` (0 bloqueadores)**
- `docs/SPEC.md` e `docs/referencias/`: **0 alterações**; `second-sight-visual-spike`: **`OFF` (`default = []`)**; nenhum `git push`, assinatura ou release executado.
