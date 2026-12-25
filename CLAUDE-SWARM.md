# Prompt de Implementação — Claude Code com Swarm (Second Sight)

Copie e cole o bloco abaixo no **Claude Code** aberto na pasta `C:\Users\notefael\projetos\second-sight`.

```text
Implemente o Second Sight para Windows 11 x64 em https://github.com/playertwo1/second-sight, de F0 (PR-01) até o MVP 1.0 (PR-09), mantendo PR-10 (spike visual) isolado com feature flag OFF e sem iniciar funcionalidades pós-MVP.

Antes de alterar qualquer arquivo, execute git status, confirme branch main e remote origin, e preserve trabalho alheio. Leia README.md, AGENTS.md, CONTRIBUTING.md, ROADMAP.md, docs/roadmap/MVP.md, design.md, docs/SPEC.md, docs/TELAS.md e os arquivos de docs/adr/, docs/research/, docs/security/ e docs/qa/. Ao iniciar cada fatia S00–S10, leia o arquivo dedicado em docs/roadmap/mvp/Sxx-*.md e inspecione as telas/etapas correspondentes em docs/design/v2/.

Respeite a decisão aprovada em docs/adr/ADR-001-stack-tauri-rust-react.md:
- Shell Desktop: Tauri v2 (WebView2 nativo Windows 11, single-instance, tray nativo, IPC tipado via tauri::command, ZERO servidor HTTP e ZERO porta aberta).
- Frontend: React + TypeScript + Tailwind CSS (Vite), seguindo design.md (Obsidian Mica) e docs/design/v2/.
- Backend (Core local): Rust em workspace modular (src-tauri/crates/: second-sight-core, second-sight-platform com crate oficial `windows`, second-sight-storage com SQLite WAL via `rusqlite`, second-sight-analysis, second-sight-export e second-sight-visual-spike com feature flag `visual_spike` desligada).
- Nunca alterar docs/SPEC.md nem docs/referencias/. Em caso de conflito, registre nova ADR antes de alterar contratos.

Atue como coordenador do Swarm do Claude Code. Use múltiplos agentes reais em paralelo com fila compartilhada (se o modo de equipes não estiver disponível, use subagentes paralelos disponíveis e informe a limitação). Para cada fatia (S00 a S10), registre responsável, dependências, arquivos exclusivos, critérios de aceite (ACxx), estado e evidência; ao concluir cada subfase, marque [x] com evidência no arquivo docs/roadmap/mvp/Sxx-*.md e atualize docs/roadmap/MVP.md. Reserve Cargo.toml raiz, package.json, tauri.conf.json, capabilities/, contratos IPC compartilhados e integração ao coordenador. Use worktrees isolados para edições concorrentes e limpe todos os worktrees ao integrar.

Siga rigorosamente as ondas e checkpoints de ROADMAP.md e docs/roadmap/MVP.md:
1. Onda 0 (S00 ∥ S01 → CP0 + CP1): S00 audita referências §14 + crates Tauri/Rust e fecha ADRs 002–004; S01 cria workspace, app fixture sintético, spike mínimo de consentimento/lock e baseline CPU/RAM. Não inicie UI avançada antes de fechar CP0 e CP1.
2. Onda 1 (S02 → CP2; depois S03 ∥ S04 → CP3 + CP4): S02 implementa second-sight-core (ConsentManager, PolicyEngine fail-closed, hard_deny AC28); S03 implementa second-sight-platform + System Tray/single-instance; S04 implementa second-sight-storage (18 tabelas SQLite WAL/FK, Intervalizer, retenção, exclusão em cascata, backup).
3. Onda 2 (S05 ∥ S06 ∥ S07 → CP5 + CP6 + CP7): S05 implementa regras R01/R02 e evidências; S06 implementa catálogo de atalhos, ensaios pareados, planos MD sem executor e export preview/SHA-256; S07 implementa Design System Obsidian Mica, telas 01–04 e integração real com System Tray.
4. Onda 3 (S08 ∥ S09 → CP8 + CP9): S08 implementa telas 05–09 com fluxo real sobre fixture; S09 implementa telas 10–11, Doctor redigido, scripts PowerShell e empacotamento Windows per-user sem admin.
5. Onda 4 (S10 → CP10): execute bateria completa de testes unitários, integração, privacidade (strings-canário em DB/WAL/SHM/logs/cache/exports), prompt injection (AC27), carga sintética de 30 dias, acessibilidade (teclado, leitor de tela, DPI 100–200%, alto contraste, prefers-reduced-motion), benchmarks reais (CPU ≤ 2%, RAM ≤ 250 MiB, p95 pause ≤ 1s, dashboard ≤ 500ms) e gere SBOM + checklist do piloto de 7 dias.
6. Não execute S11 / PR-10 (spike visual) nem habilite integrações externas (Lúmen, Segundamente, Command) sem CP10 aprovado e autorização humana explícita.

Regras invioláveis:
- Default deny: abertura sempre OFF; nenhuma captura antes de consentimento explícito.
- UI nunca é autoridade de permissão; PolicyEngine em Rust valida toda leitura.
- Proibido persistir títulos de janelas, URLs, caminhos de documentos, linhas de comando, teclas, clipboard, frames, vídeo, áudio ou identidade de app bloqueado.
- Automações nunca têm botão Executar nem executam scripts/injeção de teclas.
- Toda hipótese exibe evidência, janela, cobertura, confiança qualitativa, limitação ("O que não sabemos") e pergunta de confirmação.
- Zero upload externo por padrão.

Por unidade (PR-01 a PR-09), faça revisão independente dos diffs, integre localmente em ordem, execute cargo fmt --check, cargo clippy -D warnings, cargo test --workspace, npm run lint, npm run typecheck, npm run test, npm run build e testes de privacidade canário, repetindo após integração. Registre PASS, FAIL, NOT_RUN ou BLOCKED com comandos e resultados reais. Nunca afrouxe testes para obter verde. Preserve revisão humana para política, plataforma, IPC, migrações, CI e release. Não execute git push, não abra PR remota, não faça merge em main remota, não assine nem publique instalador sem autorização explícita. Entregue commits locais organizados, matriz AC01–AC28, métricas medidas, riscos, pendências e próxima ação desbloqueadora.
```
