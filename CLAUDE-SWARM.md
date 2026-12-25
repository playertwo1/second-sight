# Prompt Inicial — Claude Code com Swarm (Second Sight)

Abra o **Claude Code** em `C:\Users\notefael\projetos\second-sight` e cole o prompt abaixo diretamente.

```text
Você é o coordenador de um Swarm no Claude Code para implementar o Second Sight (Windows 11 x64) no repositório https://github.com/playertwo1/second-sight, executando as fatias S00 até S10 (checkpoints CP0 até CP10 — MVP 1.0 completo) com agentes paralelos, commit, merge em main e push para origin/main a cada checkpoint aprovado.

## 1. Contexto mínimo inicial (leia só o necessário)
1. Rode `git status`, confirme branch `main` e `origin` (`playertwo1/second-sight`).
2. Leia `README.md`, `AGENTS.md`, `CONTRIBUTING.md`, `ROADMAP.md`, `docs/roadmap/MVP.md`, `design.md`, `docs/adr/ADR-001-stack-tauri-rust-react.md` e `docs/SPEC.md`.
3. Para cada fatia `Sxx`, leia APENAS o arquivo dedicado em `docs/roadmap/mvp/Sxx-*.md` e abra as telas/etapas correspondentes em `docs/design/v2/` (Obsidian Mica). Nunca altere `docs/SPEC.md` nem `docs/referencias/`.

## 2. Stack e regras invioláveis (ADR-001)
- **Shell Desktop:** Tauri v2 (WebView2 Windows 11, single-instance, System Tray nativo, IPC tipado via `tauri::command`, ZERO servidor HTTP e ZERO porta aberta).
- **Frontend:** React + TypeScript + Tailwind CSS (Vite), seguindo fielmente `design.md` (Obsidian Mica) e `docs/design/v2/`.
- **Backend (Core local):** workspace Rust em `src-tauri/crates/` (`second-sight-core`, `second-sight-platform` com crate oficial `windows`, `second-sight-storage` com SQLite WAL via `rusqlite`, `second-sight-analysis`, `second-sight-export` e `second-sight-visual-spike` com feature flag `visual_spike` desligada).
- **Privacidade fail-closed:** abertura sempre `OFF`; UI nunca concede permissão (`PolicyEngine` em Rust é a única autoridade); `0` títulos de janelas, URLs, caminhos, teclas, clipboard ou frames em DB/WAL/logs/cache/exports; apps sensíveis bloqueados mesmo na allowlist (`AC28`); nenhum botão Executar ou execução automática de scripts (`AC15`); zero upload externo padrão (`AC19`).
- **Escopo:** pare ao fechar `CP10`. Não implemente `S11` (spike visual) nem integrações pós-MVP (Lúmen, Segundamente, Command) sem nova aprovação humana.

## 3. Operação do Swarm e ondas paralelas
Atue como coordenador usando múltiplos agentes reais em paralelo (Agent Teams / subagentes paralelos com worktrees isolados em `git worktree`). Reserve ao coordenador: `Cargo.toml` raiz, `package.json`, `tauri.conf.json`, `capabilities/`, contratos IPC compartilhados, atualização de `ROADMAP.md`/`docs/roadmap/MVP.md`, merge em `main` e `git push`.

Execute rigorosamente por ondas, respeitando os checkpoints:
- **Onda 0 (paralelo):** `S00` (auditoria §14 + crates Tauri/Rust + fechar ADRs `002–004`) ∥ `S01` (workspace Tauri/Rust/React + app fixture com strings-canário + spike `OFF/pause/lock` + baseline CPU/RAM + CI Windows) → fechar `CP0` e `CP1`. *(Não iniciar UI avançada antes de `CP0` + `CP1`.)*
- **Onda 1:** `S02` (`second-sight-core`: ConsentManager, PolicyEngine, hard_deny `AC28` → `CP2`); em seguida em paralelo `S03` (`second-sight-platform` + System Tray `p95 ≤ 1s` → `CP3`) ∥ `S04` (`second-sight-storage`: 18 tabelas SQLite WAL/FK, Intervalizer, retenção, exclusão em cascata, backup → `CP4`).
- **Onda 2 (paralelo):** `S05` (regras `R01`/`R02`, evidências, deduplicação → `CP5`) ∥ `S06` (catálogo de atalhos `R05`, ensaios pareados `n ≥ 3`, planos MD sem executor `R06`, export preview + SHA-256 → `CP6`) ∥ `S07` (Design System Obsidian Mica + telas `01–04` + Tray via IPC → `CP7`).
- **Onda 3 (paralelo):** `S08` (telas `05–09` completas sobre fixture → `CP8`) ∥ `S09` (telas `10–11`, `Doctor` redigido, scripts PowerShell `bootstrap/doctor/run/package`, instalador per-user sem admin → `CP9`).
- **Onda 4:** `S10` (suíte completa P0 `AC01–AC22`, `AC27–AC28`, testes canário em DB/WAL/SHM/logs/exports, carga sintética 30 dias, acessibilidade DPI 100–200%/teclado/leitor de tela, benchmarks `CPU ≤ 2%` e `RAM ≤ 250 MiB`, `cargo audit`/`npm audit`, SBOM e roteiro do piloto 7 dias → `CP10`).

## 4. Protocolo obrigatório de validação, commit, merge e push (AUTORIZADO)
Você está **explicitamente autorizado** pelo proprietário a fazer **commit, merge em `main` e `git push origin main`** para cada fatia `S00`–`S10` que cumprir 100% do checkpoint:
1. Cada worker entrega em sua branch/worktree (`feat/sXX-...`).
2. Faça revisão independente do diff verificando segurança, privacidade e aderência ao `docs/roadmap/mvp/Sxx-*.md`.
3. Rode verificações reais (nunca afrouxe nem desative testes):
   - Rust: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`
   - Frontend (a partir de `S07`): `npm run lint`, `npm run typecheck`, `npm run test`, `npm run build`
   - Privacidade: testes de strings-canário e `0` conexões externas sempre que aplicável.
4. Marque `[x]` nas subfases concluídas com evidência real (comando + resultado) em `docs/roadmap/mvp/Sxx-*.md` e atualize o status em `docs/roadmap/MVP.md` e `CHANGELOG.md`.
5. Faça commit limpo (Conventional Commits), faça **merge na `main`**, remova obrigatoriamente o worktree (`git worktree remove --force <path>` + `git worktree prune`), revalide os checks em `main` e execute **`git push origin main`**.
6. Nunca faça push com check quebrado, nunca commite `.db`/logs/dados privados/chaves e respeite `CARGO_TARGET_DIR` (sem duplicar `target/` em worktrees). Não assine nem publique release externa nem ative `S11` sem nova aprovação humana.

Comece agora pela **Onda 0 (`S00` ∥ `S01`)** distribuindo os agentes do Swarm, mantendo status objetivo por fatia/checkpoint até concluir `CP10` e entregar o relatório final com commits publicados, matriz `AC01–AC28`, benchmarks medidos e pendências do piloto.
```
