# S01 — Workspace, Fixture Sintético e Spike Baseline

**Estado:** Concluída (`CP1` = `PASS` em 25/12/2026). **Checkpoint:** `CP1`. **PR:** `PR-01b`. **Índice:** [MVP](../MVP.md).

**Resultado:** Workspace modular Tauri v2 + Rust + React/TS compilando limpo, app fixture sintético com strings-canário funcional e spike mínimo provando `OFF`, `pause`, `lock` e baseline de CPU/RAM.

**Pré-requisito:** nenhum. *(Executa em paralelo com [S00](S00-PESQUISA-LICENCAS-ADRS.md).)*

## Subfases
- [x] **S01.1** Criar esqueleto do workspace Rust (`src-tauri/Cargo.toml` + crates vazios `core`, `platform`, `storage`, `analysis`, `export`, `visual-spike` atrás da feature `visual_spike`) e frontend Vite/React/TS/Tailwind com `Cargo.lock` e `package-lock.json` pinados (`ADR-001`).
- [x] **S01.2** Configurar `tauri.conf.json` e `src-tauri/capabilities/` com CSP estrita (zero rede externa), zero porta HTTP e permissões mínimas.
- [x] **S01.3** Criar app fixture sintético (`tests/fixtures/`) com janelas simuladas (apps permitidos + apps bloqueados contendo strings-canário e campo de senha) e gerador de dataset rotulado com transições, idle, lock e lacunas (§18 PR-01).
- [x] **S01.4** Implementar spike mínimo em `second-sight-platform` lendo `GetLastInputInfo`, listener de lock/sleep (`WTSRegisterSessionNotification` + `RegisterSuspendResumeNotification` com `DEVICE_NOTIFY_WINDOW_HANDLE`) e processo permitido normalizado sem ler título/URL/caminho *(entrega física pelo SO validada em `S03`)*.
- [x] **S01.5** Executar medição baseline de 10 min no Windows 11 registrando CPU média, RAM (Rust + WebView2 aberto e minimizado na barra de tarefas; medição na bandeja em `S03`) e latência interna de corte em `docs/research/baseline-f0.md`.
- [x] **S01.6** Configurar workflow CI Windows inicial (`.github/workflows/ci.yml`: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test --workspace`, `npm run lint/typecheck/build`).

## Aceite (`CP1`)
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` e `npm run build` com `PASS`.
- Spike comprova boot em `OFF`, parada imediata em `pause` e `lock`, e `0` ocorrências de strings-canário ou títulos/URLs em saída/logs.
- Baseline real de CPU e RAM registrado em `docs/research/baseline-f0.md` (meta alvo `CPU ≤ 2%`, `RAM ≤ 250 MiB`; se WebView2 estourar memória, registrar mitigação obrigatória de suspensão na bandeja).
- Nenhuma UI avançada nem captura visual iniciada nesta fatia.

## Evidências (`CP1` — aprovado na auditoria v3 `claude-opus-5-6` high)
- Commits integrados: `f645ee6` (S01), `59d34d2` (MIT + `session_events.rs`), `994d5a4` (B1/B2/B3), `58f01dc` (B4 — veredito **`APROVADO`**).
- Licença alinhada para `MIT` em `Cargo.toml`, `package.json` e `package-lock.json`.
- Listener Win32 corrigido pós-auditoria v1: `WTSRegisterSessionNotification` + `RegisterSuspendResumeNotification(DEVICE_NOTIFY_WINDOW_HANDLE)` com `WindowState` em stack e `catch_unwind`, e `Win32_Graphics_Gdi` + `Win32_System_Power` declaradas explicitamente em `second-sight-platform/Cargo.toml`.
- CSP reforçada com `base-uri 'none'; form-action 'none'`; CI atualizado com `--locked` e `cargo check --locked -p second-sight-platform --all-targets`.
- `cargo fmt --all -- --check` → `PASS`
- `cargo check --locked -p second-sight-platform --all-targets` → `PASS`
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → `PASS`
- `cargo test --workspace --locked` → `PASS` (34 testes: `second-sight-core` 1, `second-sight-platform` 19, `synthetic-fixture` 14)
- `cargo tree -p second-sight` → `PASS` (`second-sight-visual-spike` ausente no grafo padrão)
- `npm run lint`, `npm run typecheck`, `npm run test` (4/4), `npm run build` → `PASS`
- Baseline medido em `docs/research/baseline-f0.md`: spike 600,46 s (`CPU 0,001%`, `WS 5,6 MiB`, `0` eventos após `pause`/`lock`/`stop`); shell Tauri (`WS ~359 MiB`, mitigação obrigatória de destruição/suspensão do WebView2 na bandeja registrada para `S03`).
- `git diff 17d84a5..HEAD -- docs/SPEC.md docs/referencias/` → vazio (`PASS`).
