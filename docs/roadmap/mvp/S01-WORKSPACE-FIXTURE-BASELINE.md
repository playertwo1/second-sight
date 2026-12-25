# S01 — Workspace, Fixture Sintético e Spike Baseline

**Estado:** Em auditoria `CP1` (Onda 0). **Checkpoint:** `CP1`. **PR:** `PR-01b`. **Índice:** [MVP](../MVP.md).

**Resultado:** Workspace modular Tauri v2 + Rust + React/TS compilando limpo, app fixture sintético com strings-canário funcional e spike mínimo provando `OFF`, `pause`, `lock` e baseline de CPU/RAM.

**Pré-requisito:** nenhum. *(Executa em paralelo com [S00](S00-PESQUISA-LICENCAS-ADRS.md).)*

## Subfases
- [x] **S01.1** Criar esqueleto do workspace Rust (`src-tauri/Cargo.toml` + crates vazios `core`, `platform`, `storage`, `analysis`, `export`, `visual-spike` atrás da feature `visual_spike`) e frontend Vite/React/TS/Tailwind com `Cargo.lock` e `package-lock.json` pinados (`ADR-001`).
- [x] **S01.2** Configurar `tauri.conf.json` e `src-tauri/capabilities/` com CSP estrita (zero rede externa), zero porta HTTP e permissões mínimas.
- [x] **S01.3** Criar app fixture sintético (`tests/fixtures/`) com janelas simuladas (apps permitidos + apps bloqueados contendo strings-canário e campo de senha) e gerador de dataset rotulado com transições, idle, lock e lacunas (§18 PR-01).
- [x] **S01.4** Implementar spike mínimo em `second-sight-platform` lendo `GetLastInputInfo`, evento de lock/sleep (`WTS_SESSION_LOCK` / `PBT_APMSUSPEND` via `HWND_MESSAGE` + `WTSRegisterSessionNotification`) e processo permitido normalizado sem ler título/URL/caminho.
- [x] **S01.5** Executar medição baseline de 10 min no Windows 11 registrando CPU média, RAM (Rust + WebView2 aberto e minimizado na bandeja) e latência de corte em `docs/research/baseline-f0.md`.
- [x] **S01.6** Configurar workflow CI Windows inicial (`.github/workflows/ci.yml`: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test --workspace`, `npm run lint/typecheck/build`).

## Aceite (`CP1`)
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` e `npm run build` com `PASS`.
- Spike comprova boot em `OFF`, parada imediata em `pause` e `lock`, e `0` ocorrências de strings-canário ou títulos/URLs em saída/logs.
- Baseline real de CPU e RAM registrado em `docs/research/baseline-f0.md` (meta alvo `CPU ≤ 2%`, `RAM ≤ 250 MiB`; se WebView2 estourar memória, registrar mitigação obrigatória de suspensão na bandeja).
- Nenhuma UI avançada nem captura visual iniciada nesta fatia.

## Evidências (`CP1` — aguardando auditoria `claude-opus-5-6` high)
- Commit da fatia integrado: `f645ee6` (`feat(s01): criar workspace Tauri/Rust/React, fixture canario, spike baseline e CI`).
- Licença alinhada para `MIT` em `Cargo.toml` e `package.json`; listener Win32 `HWND_MESSAGE` + `WTSRegisterSessionNotification` adicionado em `second-sight-platform/src/session_events.rs`.
- `cargo fmt --all -- --check` → `PASS`
- `cargo clippy --workspace --all-targets -- -D warnings` → `PASS`
- `cargo test --workspace` → `PASS` (32 testes: `second-sight-core` 1, `second-sight-platform` 17, `synthetic-fixture` 14)
- `cargo tree -p second-sight` → `PASS` (`second-sight-visual-spike` ausente no grafo padrão)
- `npm ci` (0 vulnerabilidades), `npm run lint`, `npm run typecheck`, `npm run test` (4/4), `npm run build` (`vite build` 1,59s) → `PASS`
- Baseline medido em `docs/research/baseline-f0.md`: spike 600,46 s (`CPU 0,001%`, `WS 5,6 MiB`, `0` eventos após `pause`/`lock`/`stop`); shell Tauri (`WS ~359 MiB`, mitigação obrigatória de destruição/suspensão do WebView2 na bandeja registrada para `S03`).
- `git diff 17d84a5..HEAD -- docs/SPEC.md docs/referencias/` → vazio (`PASS`).
