# Benchmarks Reais, Auditoria de Dependências e Acessibilidade — MVP (`S10.4`–`S10.6`)

- **Data de consolidação:** 2026-12-25 (UTC)
- **Commit base:** `d29423b` (`main`, pós-integração de `S10-A` e `S10-B`)
- **Escopo:** consolidação verificável de hardware/toolchain, benchmarks reais medidos em Windows 11 x64, carga sintética de 30 dias (`S10.3`), bundle de produção, auditoria de dependências/SBOM/segredos e checklist de acessibilidade.

> **Honestidade absoluta:** todos os números abaixo foram **efetivamente medidos** neste PC ou transcritos de registros reais do repositório ([`docs/research/ambiente.md`](../research/ambiente.md), [`docs/research/baseline-f0.md`](../research/baseline-f0.md) e [`docs/roadmap/mvp/S03-PLATFORM-WINDOWS-TRAY.md`](../roadmap/mvp/S03-PLATFORM-WINDOWS-TRAY.md)). Nenhum resultado prolongado de 30 min em bateria ou revisão manual com leitor de tela foi inventado.

---

## 1. Hardware e Toolchain (verificados)

Fonte: [`docs/research/ambiente.md`](../research/ambiente.md) e [`docs/research/baseline-f0.md`](../research/baseline-f0.md).

| Item | Valor real |
|---|---|
| Sistema Operacional | Windows 11 Pro (`10.0.26300`, build `26300`, x64) |
| CPU | AMD Ryzen 5 5600X (6 núcleos físicos / 12 lógicos) |
| RAM física | `17 078 198 272` bytes (`≈ 15,9 GiB`) |
| GPU presente | NVIDIA GeForce RTX 4060 Ti (**não** usada pelo core de metadados) |
| Placa-mãe | B550M GAMING |
| Rust / Cargo | `1.101.0` (`rustc 4fe83d837`, `cargo 6b5fa4792`, target `x86_64-pc-windows-msvc`) |
| MSVC / WinSDK | VS 18 BuildTools `14.51.36231` · Windows SDK `10.0.26100.0` |
| WebView2 Runtime | `159.0.4402.78` |
| Node.js / npm | `v24.18.1` / `12.0.2` |
| PowerShell 7 | `7.6.5` (`pwsh`) |
| Disco livre no inventário | `C: 269,5 GB` · `G: 683,6 GB` |

---

## 2. Benchmarks reais de runtime e latência (`S10.4` / `AC24`)

### 2.1 Core Rust isolado (sem WebView2) — 10 min contínuos

Fonte: [`docs/research/baseline-f0.md`](../research/baseline-f0.md) (`baseline_spike.exe --duration-secs 600 --interval-ms 500 --cut-cycles 200`, `run_id: e6166ab0-7c3a-4cf7-9acb-14f5bd776c74`).

| Métrica | Meta (§7) | Resultado medido | Avaliação |
|---|---|---|---|
| Duração medida | `600 s` (baseline F0) | **`600,46 s`** (`1 199` amostras em `Running`) | `PASS` (F0) |
| CPU média do processo | `≤ 2%` total | **`0,001%`** (normalizado por 12 lógicos) | `PASS` |
| Working Set (início / fim / pico) | `≤ 250 MiB` | **`5,578 / 5,641 / 5,656 MiB`** | `PASS` |
| Amostras emitidas em `OFF` no boot | `0` | **`0`** | `PASS` |
| Falhas de sensor / anomalias | `0` | **`0` / `0`** | `PASS` |
| Eventos após `pause`/`lock`/`stop` | `0` | **`0`** | `PASS` |

### 2.2 Host Tauri + WebView2 (antes e depois da mitigação de bandeja)

| Cenário | Fonte | Resultado medido | Avaliação |
|---|---|---|---|
| Janela visível (baseline F0, pré-tray) | [`baseline-f0.md`](../research/baseline-f0.md) | Working Set médio **`359,3 MiB`** (7 processos), Private soma `201,9 MiB` com `vctip` (`≈ 163,9 MiB` sem `vctip`) | Acima do alvo em WS com janela aberta |
| Janela minimizada barra de tarefas (pré-tray) | [`baseline-f0.md`](../research/baseline-f0.md) | Working Set médio **`359,7 MiB`** (7 processos) | Motivou mitigação obrigatória em `S03` |
| **Janela fechada para System Tray (pós-mitigação `S03`)** | [`S03-PLATFORM-WINDOWS-TRAY.md`](../roadmap/mvp/S03-PLATFORM-WINDOWS-TRAY.md) | **`~5 MiB` privados** no host Rust; **`0` processos WebView2 filhos** | **`PASS`** (meta `≤ 250 MiB`) |

### 2.3 Latência de corte (`Pause` / `Stop`) — integração `s03_platform`

Fonte: [`S03-PLATFORM-WINDOWS-TRAY.md`](../roadmap/mvp/S03-PLATFORM-WINDOWS-TRAY.md) (`S03.6`).

| Operação | Meta (§7) | Medição real | Eventos pós-transição |
|---|---|---|---|
| `Pause` (`p95`) | `≤ 1 s` | **`83,4 µs`** | **`0`** (via `event_gate`) |
| `Stop` (`p95`) | `≤ 1 s` | **`68,1 µs`** | **`0`** (via `event_gate`) |
| Callbacks fora de `ACTIVE_METADATA` (20.000 ciclos) | `0` | **`0`** | — |

### 2.4 Verificação operacional local (`scripts/doctor.ps1` e `npm run build`)

Executados em `2026-12-25` neste worktree (`CARGO_TARGET_DIR = G:\t3\scratch\target-s10b`):

- **`pwsh -NoProfile -ExecutionPolicy Bypass -File .\scripts\doctor.ps1`** → **`EXIT 0` (`PASS` em todos os 7 checks)**:
  - `[PASS] toolchain`: `cargo`, `node` e `npm` verificados
  - `[PASS] cargo_fmt`: formatação Rust
  - `[PASS] cargo_clippy`: lint Rust (`-D warnings`, `0.67s` com cache quente)
  - `[PASS] npm_typecheck`: `tsc -p tsconfig.json --noEmit && tsc -p tsconfig.node.json --noEmit`
  - `[PASS] visual_spike_isolated`: feature `visual_spike` desligada por padrão (`ADR-004`)
  - `[PASS] network_zero_frontend`: `0` ocorrências de rede no frontend
  - `[PASS] packaging_per_user`: NSIS `installMode=currentUser` (sem UAC/admin)
- **`npm run build` (`vite v8.4.6`, `1.02s`)** → **`EXIT 0`**:

| Artefato `dist/` | Tamanho (bytes) | Tamanho (`kB`) | Gzip (`kB`) |
|---|---:|---:|---:|
| `dist/index.html` | `400` | `0,40 kB` | `0,27 kB` |
| `dist/assets/index-DHsysNjh.css` | `15 814` | `15,81 kB` | `4,38 kB` |
| `dist/assets/index-BFZuti8J.js` | `376 320` | `376,32 kB` | `106,74 kB` |
| **Total (`3` arquivos)** | **`392 534`** | **`392,53 kB` (`383,3 KiB`)** | **`111,39 kB`** |

### 2.5 Lacunas honestas de `AC24` (pendentes para sessão/piloto humano)

| Item | Estado | Motivo |
|---|---|---|
| Sessão contínua de **30 min** em uso real com UI/SQLite ativos | **`NOT_RUN`** | Medição atual do core é de `10 min` (`600,46 s`) em `baseline_spike`; repetir em sessão real durante o piloto de 7 dias (`docs/qa/piloto-7d.md`). |
| Impacto em **bateria / 2 perfis de energia** | **`NOT_RUN`** | PC de bancada (desktop sem bateria); requer medição adicional em notebook/bateria se aplicável ao uso final. |
| Consulta/agregação do Dashboard `p95 ≤ 500 ms` com base sintética de 30 dias | **`PASS`** (`s10_privacy_e2e_load`) | `30` sessões × `200` intervalos (`6 000` intervalos), `25` execuções medidas na `main` (SQLite + motor de regras): **`p50 = 1,373 ms`**, **`p95 = 1,649 ms`**, **`max = 1,742 ms`** (meta `p95 ≤ 500 ms`). |

---

## 3. Auditoria de Segurança, SBOM e Varredura de Segredos (`S10.6`)

| Verificação | Comando / ferramenta | Resultado real em 2026-12-25 |
|---|---|---|
| **SBOM CycloneDX 1.5 JSON** | `scripts/generate-sbom.ps1` (PS 5.1 e PS 7+, AST: `0` erros) | **Gerada:** [`docs/security/sbom-mvp.json`](../security/sbom-mvp.json) (JSON CycloneDX `1.5` válido, **`741` componentes**: **`427` Cargo** [`419` externos com SHA-256 + `8` locais do workspace] + **`314` npm**, com `purl`s `pkg:cargo/...` e `pkg:npm/...`) |
| **`npm audit --json`** | `npm audit --json` | **`EXIT 0` — `0` vulnerabilidades** (`info: 0`, `low: 0`, `moderate: 0`, `high: 0`, `critical: 0`; `prod: 5`, `dev: 313`, `optional: 40`, `total: 317`) |
| **`cargo audit`** | `cargo audit --version` | **Não instalado neste PC** (`error: no such command: audit`, exit `101`). Mitigação atual: `Cargo.lock` pinado e versionado (`419` crates externos com checksum SHA-256 + `8` crates locais registrados na SBOM); instalar `cargo-audit` no ambiente de auditoria/CI antes de publicação pública. |
| **Arquivos sensíveis no Git** | `git ls-files` (`.db`, `.db-wal`, `.db-shm`, `.sqlite`, `.sqlite3`, `.env`, `.pem`, `.key`, `.pfx`, `.p12`) | **`NONE`** (`0` arquivos sensíveis rastreados) |
| **Varredura de segredos** | Regex em `147` arquivos texto rastreados (chaves privadas `BEGIN.*PRIVATE KEY`, `ghp_`, `github_pat_`, `sk-`, `AKIA`, `password`/`secret`/`api_key`/`token` hardcoded) | **`NONE`** (`0` ocorrências em `147` arquivos varridos) |

---

## 4. Checklist de Acessibilidade (`S10.5` / `AC26`)

| Item | Evidência verificada em código/CSS | Estado |
|---|---|---|
| Contraste WCAG AA (`--text-3`) | `src/index.css:15` define `--text-3: #8E99AD` (`6.00–6.85:1`, ver [`design.md`](../../design.md) §2/§4) | `PASS` (código/tokens) |
| Movimento reduzido | `src/index.css:144-153` (`:root[data-reduced-motion="true"]` e `@media (prefers-reduced-motion: reduce)`) | `PASS` (código/CSS) |
| Alto contraste | `src/index.css:165-191` (`:root[data-high-contrast="true"]` com `--text-3: #B9C1D1` e `@media (forced-colors: active)`) | `PASS` (código/CSS) |
| Navegação por teclado + `Ctrl+K` / `Escape` | `src/components/CommandPalette.tsx` (`Ctrl+K`, `Escape` global e focus trap) + `src/components/AppShell.tsx` | `PASS` (código/Vitest) |
| Semântica ARIA / alertas | `role="alert"` e `aria-label` presentes em `AppShell.tsx`, `CommandPalette.tsx`, `ActivityPage.tsx`, `AutomationsPage.tsx`, `DashboardPage.tsx` e demais telas | `PASS` (código/Vitest) |
| Revisão manual com **NVDA / Narrator** | Não automatizável em headless/CI | **`PENDING_HUMAN_QA`** |
| Revisão visual manual em **DPI `100% / 150% / 200%`** | Tokens responsivos aplicados; falta conferência visual em monitor real com escalonamento do Windows | **`PENDING_HUMAN_QA`** |
