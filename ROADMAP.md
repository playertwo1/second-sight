# ROADMAP — Second Sight (Windows 11 x64 · Tauri v2 + Rust + React/TS)

Este roadmap organiza a implementação do **Second Sight** da fase **F0 (Pesquisa e viabilidade)** até o **MVP 1.0 (F4)**, mantendo o **Spike Visual (`PR-10`)** isolado por feature flag e separando as evoluções pós-MVP.

> **Base de referência:** [`docs/SPEC.md`](docs/SPEC.md) (§§1–19) + [`ADR-001`](docs/adr/ADR-001-stack-tauri-rust-react.md) (stack confirmada: **Tauri v2 + Rust + React/TypeScript/Tailwind CSS**).  
> **Estimativa original da especificação:** 8 a 12 semanas equivalentes para um desenvolvedor experiente com agentes (a recalibrar após `PR-01`).  
> **Regra de ouro:** *não iniciar UI avançada antes de comprovar valor e privacidade do core.* Se metadados não gerarem utilidade no piloto, não compensar aumentando intrusão.

---

## Ordem de prioridade (inviolável)

1. **Controle de privacidade e consentimento** (`default deny`, `fail-closed`)
2. **Integridade dos intervalos e armazenamento** (relógio monotônico, zero sobreposição, zero conteúdo proibido)
3. **Utilidade das hipóteses** (regras R01–R06 com evidência mínima e limitações)
4. **Validação de ganho medido** (ensaios pareados e catálogo verificado de atalhos)
5. **Interface desktop acessível** (11 telas base + tray + diálogos)
6. **Empacotamento e piloto** (instalação limpa sem admin, benchmarks reais)
7. **Spike visual isolado e integrações opcionais** (somente após gates)

---

## Estrutura de repositório prevista para implementação

```text
second-sight/
├── src/                                  # Frontend React + TypeScript + Tailwind CSS (Vite)
│   ├── app/                              # Shell, navegação lateral, provedor de estado
│   ├── components/                       # Design system (cards, badges, timelines, diálogos)
│   ├── features/                         # Onboarding, Dashboard, Sessão, Atividade, Oportunidades, etc.
│   ├── ipc/                              # Cliente tipado sobre invoke() do Tauri (sem HTTP)
│   └── styles/                           # Tokens V2, alto contraste, prefers-reduced-motion
├── src-tauri/                            # Shell Tauri v2 + Backend Rust modular
│   ├── Cargo.toml                        # Workspace Rust
│   ├── tauri.conf.json                   # Permissões mínimas, single-instance, tray
│   ├── capabilities/                     # Capabilities Tauri v2 restritas
│   ├── src/                              # Comandos IPC finos (delegam para PolicyEngine/Core)
│   └── crates/
│       ├── second-sight-core/            # ConsentManager, PolicyEngine fail-closed, domínio, erros
│       ├── second-sight-platform/        # APIs Windows via crate `windows` (GetLastInputInfo, lock/sleep, app normalizado)
│       ├── second-sight-storage/         # SQLite WAL (`rusqlite`), migrações, retenção, exclusão, backup
│       ├── second-sight-analysis/        # Intervalizer, regras R01–R06, catálogo de atalhos, ensaios, planos MD
│       ├── second-sight-export/          # Preview + hash + exportação explícita MD/JSON/CSV
│       └── second-sight-visual-spike/    # Isolado, feature flag `visual_spike` OFF por padrão
├── tests/
│   ├── fixtures/                         # Apps sintéticos de teste + gerador de sessões rotuladas
│   ├── privacy/                          # Testes de strings-canário em DB/WAL/logs/cache/exports
│   └── e2e/                              # Fluxo completo sintético (consentimento → exclusão)
├── scripts/                              # bootstrap.ps1, doctor.ps1, run.ps1, package.ps1
└── docs/                                 # Especificação, ADRs, pesquisa, design, segurança, QA
```

---

## Matriz de fases, PRs, dependências e paralelismo

| Fase | PR | Escopo principal | Telas / Etapas | Dependência | Paralelizável com | Gate de saída (ACs) |
|---|---|---|---|---|---|---|
| **F0** | **PR-01** | Pesquisa de referências (§14 + crates Rust/Tauri), ADRs 001–004 finalizados, app fixture sintético, spike mínimo de intervalos/privacidade e benchmark inicial CPU/RAM | `E01` | Inicial | Pesquisa de referências + fixture sintético + scaffolding de workspace em paralelo | `OFF`, `pause` e `lock` comprovados; 0 conteúdo proibido; relatório F0 em `docs/research/` |
| **F1** | **PR-02** | `second-sight-core` (`ConsentManager`, `PolicyEngine` fail-closed), `second-sight-platform` (sessão Windows, `GetLastInputInfo`, lock/sleep/logoff, tray real) e shell Tauri single-instance | `E01`, `E02` | `PR-01` | `PR-03` (contratos de storage após traits do core fechados) | `AC01`, `AC02`, `AC03`, `AC04`, `AC05`, `AC06`, `AC20`, `AC28` |
| **F1** | **PR-03** | `second-sight-storage`: schema SQLite (18 tabelas §9), WAL, FK, migrações versionadas, `Intervalizer` (debounce, merge, lacunas), retenção, exclusão em cascata e backup opt-in | `E04` | `PR-01` (e traits de `PR-02`) | `PR-02` (após contratos de tipos/eventos congelados) | `AC07`, `AC08`, `AC09`, `AC17`, `AC18` |
| **F2** | **PR-04** | `second-sight-analysis` (parte 1): motor de regras determinísticas `R01`/`R02`, evidências agregadas, deduplicação por sessão, confiança qualitativa e feedback | `05`, `06` | `PR-02`, `PR-03` | `PR-05` (catálogo, ensaios e planos) | `AC10`, `AC11`, `AC12` |
| **F2** | **PR-05** | `second-sight-analysis` (parte 2) + `second-sight-export`: catálogo versionado de atalhos (`R05`), tarefas declaradas (`R03`/`R04`), ensaios pareados, planos MD revisáveis (`R06`, sem executor) e export preview/confirm | `07`, `08`, `E03`, `E04` | `PR-03` | `PR-04` | `AC13`, `AC14`, `AC15`, `AC16`, `AC19` |
| **F3** | **PR-06** | Frontend React/TS (parte 1): design system V2, navegação lateral, Onboarding (`01`), Dashboard (`02`), Nova Sessão (`03`), Atividade (`04`) e integração real com System Tray (`E02`) | `01`, `02`, `03`, `04`, `E02` | `PR-02`, `PR-03` | `PR-04`, `PR-05` (enquanto consome contratos IPC estáveis de sessão/atividade) | `AC01`–`AC06`, `AC22` (parcial), `AC26` |
| **F3** | **PR-07** | Frontend React/TS (parte 2): Oportunidades (`05`), Revisão (`06`), Atalhos (`07`), Automações (`08`), Relatórios (`09`) com preview de exportação e ensaios pareados reais | `05`, `06`, `07`, `08`, `09`, `E03` | `PR-04`, `PR-05`, `PR-06` | `PR-08` (Privacidade/Ajustes após shell pronto) | `AC11`–`AC16`, `AC22` (parcial) |
| **F3** | **PR-08** | Frontend React/TS (parte 3) + empacotamento: Privacidade (`10`), Ajustes (`11`), `IHealthService.Doctor`, scripts (`bootstrap`, `doctor`, `run`, `package`) e instalador Windows sem admin | `10`, `11`, `E04` | `PR-03`, `PR-06` | `PR-07` | `AC17`, `AC18`, `AC19`, `AC21`, `AC22` (11 telas base), `AC26` |
| **F4** | **PR-09** | Suíte completa de privacidade (canário), testes de carga (30 dias sintéticos), benchmarks em hardware real (CPU ≤ 2%, RAM ≤ 250 MiB, p95 pause ≤ 1 s, dashboard ≤ 500 ms), prompt injection (`AC27`), auditoria e preparação do piloto de 7 dias | Todas (1–11) + `E01`–`E04` | `PR-07`, `PR-08` | Preparação do protocolo de piloto + auditoria de dependências/SBOM | Todos **P0** (`AC01`–`AC22`, `AC27`, `AC28`) + `AC24`, `AC25`, `AC26` |
| **Opcional** | **PR-10** | `second-sight-visual-spike`: captura one-shot via `Windows.Graphics.Capture` exclusivamente em janela sintética + painel contextual (`12`), feature flag **OFF** em release | `12` | `PR-09` aprovado + gate humano | — (isolado; não bloqueia release de metadados) | `AC23` (persistência zero, cancelamento/lock, indicador nativo) |

---

## Mapa de paralelismo para execução com Swarm

```mermaid
flowchart LR
  PR01["F0 / PR-01<br/>Pesquisa, ADRs, Fixture"] --> PR02["F1 / PR-02<br/>Core, PolicyEngine, Platform, Tray"]
  PR01 --> PR03["F1 / PR-03<br/>Storage SQLite WAL, Intervalizer"]
  PR02 --> PR04["F2 / PR-04<br/>Regras R01/R02, Evidências"]
  PR03 --> PR04
  PR03 --> PR05["F2 / PR-05<br/>Atalhos, Ensaios, Planos, Export"]
  PR02 --> PR06["F3 / PR-06<br/>UI Base: 01–04 + Tray"]
  PR03 --> PR06
  PR04 --> PR07["F3 / PR-07<br/>UI Fluxo: 05–09"]
  PR05 --> PR07
  PR06 --> PR07
  PR06 --> PR08["F3 / PR-08<br/>UI Privacidade/Ajustes 10–11 + Package"]
  PR03 --> PR08
  PR07 --> PR09["F4 / PR-09<br/>QA, Segurança Canário, Benchmarks, Piloto"]
  PR08 --> PR09
  PR09 -. "Gate humano" .-> PR10["Opcional / PR-10<br/>Spike Visual Isolado (12, flag OFF)"]
```

### Ondas paralelas recomendadas
- **Onda 0 (`PR-01`):** 3 frentes paralelas — (a) auditoria de referências §14 + crates Tauri/Rust; (b) app fixture sintético + gerador de dataset rotulado; (c) spike de `GetLastInputInfo`/lock + benchmark baseline.
- **Onda 1 (`PR-02` + `PR-03`):** após congelar os tipos de domínio (`SessionState`, `ActivityEvent`, `ConsentScope`, `AppKey`), um worker implementa `Core` + `Platform` (`PR-02`) e outro implementa `Storage` + `Intervalizer` (`PR-03`).
- **Onda 2 (`PR-04` + `PR-05` + `PR-06`):** maior ganho de paralelismo — 3 workers independentes: (a) Regras R01/R02 (`PR-04`), (b) Atalhos/Ensaios/Planos/Export (`PR-05`) e (c) Shell React/TS + telas 01–04 (`PR-06`).
- **Onda 3 (`PR-07` + `PR-08`):** 2 workers de UI em paralelo — telas 05–09 (`PR-07`) e telas 10–11 + Doctor + Packaging (`PR-08`).
- **Onda 4 (`PR-09`):** integração final, bateria completa de privacidade/canário, carga de 30 dias, acessibilidade, SBOM e relatório de piloto.
- **Onda 5 (`PR-10`, somente com aprovação explícita):** spike visual isolado (`12`) com feature flag desligada por padrão.

---

## Evolução pós-MVP (fora da primeira execução)

| Horizonte | Capacidades previstas (condicionadas a gate) |
|---|---|
| **Pós-MVP 1** | Perfis reutilizáveis de sessão, catálogo ampliado de atalhos personalizados, comparação longitudinal voluntária |
| **Pós-MVP 2** | IA local opcional (Ollama / ONNX Runtime via `ort`) com schema JSON estrito (§11), sem tool calls |
| **Pós-MVP 3** | Integrações manuais opt-in com **Lúmen**, **Segundamente** e **Command** (§13), sempre com preview e consentimento por envio (Orbit/bancos permanecem fora) |
| **Pós-MVP 4** | Expansão controlada da análise visual sob demanda ou avaliação separada de automação em sandbox (somente com nova auditoria e aprovação humana) |
