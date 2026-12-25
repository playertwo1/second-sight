# Prompt de Implementação — Claude Code com Swarm (Second Sight)

Copie e cole o bloco abaixo no **Claude Code** aberto na pasta `C:\Users\notefael\projetos\second-sight`.

```text
Implemente o Second Sight para Windows 11 x64 em https://github.com/playertwo1/second-sight, de F0 (PR-01) até o MVP 1.0 (PR-09), mantendo PR-10 (spike visual) isolado com feature flag OFF e sem iniciar funcionalidades pós-MVP.

Antes de alterar qualquer arquivo, execute git status, confirme branch main e remote origin, e preserve trabalho alheio. Leia integralmente README.md, AGENTS.md, CONTRIBUTING.md, ROADMAP.md, design.md, docs/SPEC.md, docs/TELAS.md e todos os arquivos em docs/adr/, docs/research/, docs/security/ e docs/qa/. Inspecione visualmente docs/design/v2/prancha-v2.png, as referências V2 em docs/design/v2/telas/ e docs/design/v2/etapas/ (além das referências originais preservadas em docs/referencias/).

Respeite a decisão aprovada em docs/adr/ADR-001-stack-tauri-rust-react.md:
- Shell Desktop: Tauri v2 (WebView2 nativo Windows 11, single-instance, tray nativo, IPC tipado via tauri::command, ZERO servidor HTTP e ZERO porta aberta).
- Frontend: React + TypeScript + Tailwind CSS (Vite), seguindo design.md e docs/design/v2/.
- Backend (Core local): Rust em workspace modular (src-tauri/crates/: second-sight-core, second-sight-platform com crate oficial `windows`, second-sight-storage com SQLite WAL via `rusqlite`, second-sight-analysis, second-sight-export e second-sight-visual-spike com feature flag `visual_spike` desligada).
- Nunca alterar docs/SPEC.md nem docs/referencias/. Em caso de conflito, registre nova ADR antes de alterar contratos.

Atue como coordenador do Swarm do Claude Code. Use múltiplos agentes reais em paralelo com fila compartilhada (se o modo de equipes não estiver disponível, use subagentes paralelos disponíveis e informe a limitação). Para cada PR (PR-01 a PR-09), registre responsável, dependências, arquivos exclusivos, critérios de aceite (ACxx), estado e evidência. Reserve Cargo.toml raiz, package.json, tauri.conf.json, capabilities/, contratos IPC compartilhados e integração ao coordenador. Use worktrees isolados para edições concorrentes e limpe todos os worktrees ao integrar.

Siga rigorosamente a ordem e ondas do ROADMAP.md:
1. Onda 0 (PR-01): em paralelo, (a) audite referências §14 + crates Tauri/Rust e registre evidências/licenças em docs/research/, (b) crie app fixture sintético e gerador de sessões rotuladas em tests/fixtures/, (c) valide spike mínimo de consentimento, GetLastInputInfo, lock/sleep e benchmark baseline CPU/RAM. Finalize ADRs 002–004. Não inicie UI avançada antes de provar OFF, pause, lock e persistência zero.
2. Onda 1 (PR-02 + PR-03 em paralelo após congelar contratos de domínio): PR-02 implementa second-sight-core (ConsentManager, PolicyEngine fail-closed) + second-sight-platform + tray/single-instance; PR-03 implementa second-sight-storage (18 tabelas SQLite WAL/FK, migrações, Intervalizer, retenção, exclusão em cascata, backup opt-in).
3. Onda 2 (PR-04 + PR-05 + PR-06 em paralelo): PR-04 implementa regras R01/R02, evidências e deduplicação; PR-05 implementa catálogo versionado de atalhos, tarefas declaradas, ensaios pareados, planos MD sem executor e export preview/confirm; PR-06 implementa design system V2 em React/TS/Tailwind, navegação lateral, telas 01–04 e integração real com tray.
4. Onda 3 (PR-07 + PR-08 em paralelo): PR-07 implementa telas 05–09 com fluxo real sobre fixtures; PR-08 implementa telas 10–11, IHealthService.Doctor, scripts PowerShell (bootstrap, doctor, run, package) e empacotamento Windows sem admin.
5. Onda 4 (PR-09): execute bateria completa de testes unitários, integração, privacidade (strings-canário em DB/WAL/SHM/logs/cache/exports), prompt injection (AC27), carga sintética de 30 dias, acessibilidade (teclado, leitor de tela, DPI 100–200%, alto contraste, prefers-reduced-motion), benchmarks reais (CPU ≤ 2%, RAM ≤ 250 MiB, p95 pause ≤ 1s, dashboard ≤ 500ms) e gere SBOM + checklist do piloto de 7 dias.
6. Não execute PR-10 (spike visual) nem habilite integrações externas (Lúmen, Segundamente, Command) sem gate e autorização explícita.

Regras invioláveis:
- Default deny: abertura sempre OFF; nenhuma captura antes de consentimento explícito.
- UI nunca é autoridade de permissão; PolicyEngine em Rust valida toda leitura.
- Proibido persistir títulos de janelas, URLs, caminhos de documentos, linhas de comando, teclas, clipboard, frames, vídeo, áudio ou identidade de app bloqueado.
- Automações nunca têm botão Executar nem executam scripts/injeção de teclas.
- Toda hipótese exibe evidência, janela, cobertura, confiança qualitativa, limitação ("O que não sabemos") e pergunta de confirmação.
- Zero upload externo por padrão.

Por unidade (PR-01 a PR-09), faça revisão independente dos diffs, integre localmente em ordem, execute cargo fmt --check, cargo clippy -D warnings, cargo test --workspace, npm run lint, npm run typecheck, npm run test, npm run build e testes de privacidade canário, repetindo após integração. Registre PASS, FAIL, NOT_RUN ou BLOCKED com comandos e resultados reais. Nunca afrouxe testes para obter verde. Preserve revisão humana para política, plataforma, IPC, migrações, CI e release. Não execute git push, não abra PR remota, não faça merge em main remota, não assine nem publique instalador sem autorização explícita. Entregue commits locais organizados, matriz AC01–AC28, métricas medidas, riscos, pendências e próxima ação desbloqueadora.
```
