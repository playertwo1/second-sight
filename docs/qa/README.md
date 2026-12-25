# QA, Critérios de Aceite, Benchmarks e Protocolo do Piloto

Consolidado verificável das §§7, 16 e 19 de [`docs/SPEC.md`](../SPEC.md).

> **Situação atual (25/12/2026 — `CP10` / `PR-09`):** os portões automatizados de domínio, plataforma, armazenamento, análise, exportação, UI e segurança (`AC01–AC22`, `AC27`, `AC28`) estão comprovados pelas suítes de `S02`–`S10` (`s10_privacy_e2e_load`, incluindo pipeline real via `AppState`), com exceções explicitamente declaradas onde há dependência de execução humana em desktop real: varredura de cache do WebView2/janelas reais com app fixture ao vivo (`AC07` parcial em cache WebView2), `AC24` (30 min contínuos / bateria), `AC25` (piloto de 7 dias = `PENDING_HUMAN_PILOT`), `AC26` (NVDA/Narrator e DPI 150%/200% manual) e `AC21` (upgrade/desinstalação limpa em máquina separada). O gate visual (`AC23`) permanece diferido para `S11` com flag `visual_spike` desligada por padrão.

Documentos relacionados:
- Benchmarks, auditoria de dependências/SBOM/segredos e acessibilidade: [`docs/qa/benchmarks-mvp.md`](benchmarks-mvp.md)
- SBOM CycloneDX 1.5 JSON (`741` componentes): [`docs/security/sbom-mvp.json`](../security/sbom-mvp.json)
- Protocolo e diário do piloto pessoal de 7 dias: [`docs/qa/piloto-7d.md`](piloto-7d.md)

---

## 1. Metas de desempenho e qualidade (§7)

| Indicador | Meta proposta | Condição de medição | Resultado real / Estado |
|---|---|---|---|
| Conteúdo proibido persistido | `0` ocorrências | Varredura canário em DB, WAL, SHM, backup e exports (cache WebView2/logs reais pendente no piloto) | **`0` ocorrências** em `.db`, `-wal`, `-shm`, backup e exports `.md`/`.json`/`.csv` (`s10_privacy_e2e_load` + `s04_storage`) — **`PARTIAL_PASS`** (varredura da pasta de dados do WebView2 e janela fixture ao vivo pendente no piloto) |
| Eventos com consentimento válido | `100%` | Auditoria sobre todas as sessões de teste | **`100%`** (`PolicyEngine` fail-closed em `s02_core`/`s03_platform`) — **`PASS`** |
| Sugestões com origem e limitações | `100%` | Validação de schema e UI | **`100%`** (`s05_rules` + Tela `05`/`06`) — **`PASS`** |
| Pertinência das hipóteses | `≥ 70%` | 30 revisões humanas registradas no piloto | **`PENDING_HUMAN_PILOT`** ([`piloto-7d.md`](piloto-7d.md)) |
| Latência de pause/stop (`p95`) | `≤ 1 s` e `0` eventos pós-transição | Cronômetro monotônico em fixture | **`pause p95 = 83,4 µs`, `stop p95 = 68,1 µs`, `0` eventos pós-transição** (`s03_platform`) — **`PASS`** |
| CPU média (core sem visão/LLM) | `≤ 2%` total | Baseline 10 min medido; 30 min pendente no piloto | **`0,001%`** em `600,46 s` (`baseline_spike`, F0) — **`PARTIAL_PASS`** (30 min real pendente) |
| Memória RAM (Rust + WebView2) | `≤ 250 MiB` | Core ativo e minimizado na bandeja (`System Tray`) | **Core `5,656 MiB` pico; tray pós-mitigação `~5 MiB` privados e `0` processos WebView2** (janela aberta WS `359,3 MiB` no F0) — **`PASS` (bandeja)** |
| Upload externo padrão | `0` requisições | Monitoramento/análise estática (`doctor.ps1` + CSP + IPC local) | **`0` ocorrências** (`network_zero_frontend: 0`, zero servidor HTTP) — **`PASS`** |
| Consulta/agregação do Dashboard (`p95`) | `≤ 500 ms` | Base sintética de 30 dias (`30` sessões, `6 000` intervalos, `25` execuções — SQLite + motor de regras) | **`p50 = 1,373 ms`, `p95 = 1,649 ms`, `max = 1,742 ms`** (`s10_privacy_e2e_load`) — **`PASS`** |

---

## 2. Matriz de critérios de aceite (`AC01–AC28`)

| ID | Prioridade | Critério resumido | PR alvo | Evidência real | Estado |
|---|---|---|---|---|---|
| `AC01` | **P0** | Primeira abertura `OFF`; nenhuma coleta antes de consentimento | `PR-02`, `PR-06` | `s02_core` (`b0e7e10`), `baseline_spike` (`0` amostras em `OFF`), Tela `01` (`S07`) | **`PASS`** |
| `AC02` | **P0** | Só observa apps aprovados; bloqueado gera lacuna anônima | `PR-02`, `PR-03` | `s02_core` (`PolicyEngine::can_observe`), `s03_platform`, `s04_storage` (`app_id = NULL`) | **`PASS`** |
| `AC03` | **P0** | Escopo/modo/duração explícitos; mudança exige reautorização | `PR-02`, `PR-06` | `s02_core` (reautorização + relógio monotônico), Tela `03` (`S07`) | **`PASS`** |
| `AC04` | **P0** | Pause/stop fecha intervalos e impede novos eventos (`p95 ≤ 1s`) | `PR-02`, `PR-09` | `s03_platform`: `pause p95 = 83,4 µs`, `stop p95 = 68,1 µs`, `0` eventos pós-transição | **`PASS`** |
| `AC05` | **P0** | Lock, sleep, troca de usuário, logoff e crash desativam sem retomada automática | `PR-02`, `PR-09` | `s03_platform` (`WM_WTSSESSION_CHANGE` + `WM_POWERBROADCAST`), `s04_storage` (recuperação de crash) | **`PASS`** |
| `AC06` | **P0** | Indicador/tray mostra estado real; falha resulta `OFF`/`SAFE_OFF` | `PR-02`, `PR-06` | `S03.4` System Tray nativo + watchdog 1s + fail-closed (`CP3` / `CP7`) | **`PASS`** |
| `AC07` | **P0** | Zero título, URL, caminho, tecla, campo ou clipboard persistido | `PR-03`, `PR-09` | `s03_platform` + `review.rs` (rejeita URLs/caminhos/canários em notas) + scan binário `s10_privacy_e2e_load` (`.db`/`-wal`/`-shm`/backup/exports). *Nota:* varredura de pasta de dados WebView2 com app fixture ao vivo pendente no piloto. | **`PARTIAL_PASS`** |
| `AC08` | **P0** | Zero screenshot, vídeo, áudio ou frame em DB/WAL/cache/log/backup/export | `PR-03`, `PR-09` | Schema 18 tabelas sem colunas de mídia (`S04.2`), `visual_spike` `OFF` (`doctor.ps1`) | **`PASS`** |
| `AC09` | **P0** | Intervalos ordenados sem sobreposição; lacunas não preenchidas | `PR-03` | `s04_storage` (`21/21 PASS`, `Intervalizer` debounce `1 s`, `end > start`) | **`PASS`** |
| `AC10` | **P0** | R01/R02 não cruzam bloqueio/idle/lacuna; nunca rotulam troca como perda | `PR-04` | `s05_rules` (`12/12 PASS`, commit `58553a2`, `CP5`) | **`PASS`** |
| `AC11` | **P0** | Toda hipótese exibe regra, evidência, confiança, limitação e pergunta | `PR-04`, `PR-07` | `s05_rules` + Tela `05` (*"O que não sabemos"*, `CP8`) | **`PASS`** |
| `AC12` | **P0** | Sugestão descartada não repete na sessão; feedback não altera fato bruto | `PR-04`, `PR-07` | `SuggestionService::review` com cooldown `2/4/8` (`bbfcd4b`) + Tela `06` (`CP8`) | **`PASS`** |
| `AC13` | **P0** | Atalho só com fonte/versão verificada; treino manual sem captura de teclas | `PR-05`, `PR-07` | `ShortcutCatalog` (`S06.1`, `10/10 PASS`) + Tela `07` sem captura de teclas (`CP8`) | **`PASS`** |
| `AC14` | **P0** | Ensaio pareado (`n ≥ 3`) calcula mediana/soma corretas; ganho potencial rotulado | `PR-05`, `PR-07` | `TrialService::record` (`[11,12,13]` vs `[4,5,6]` → mediana `7 s`, soma `21 s`) + Tela `06` (`CP6`/`CP8`) | **`PASS`** |
| `AC15` | **P0** | Plano/rascunho exportável sem executor nem escrita externa automática | `PR-05`, `PR-07` | `plans.rs` (21 testes de regressão `58553a2`) + Tela `08` sem botão Executar (`CP6`/`CP8`) | **`PASS`** |
| `AC16` | **P0** | Export MD/JSON/CSV com preview, seleção mínima e confirmação | `PR-05`, `PR-08` | `second-sight-export` (`7/7 PASS`, preview SHA-256, rejeita UNC/ADS) + Tela `09` (`CP6`/`CP8`) | **`PASS`** |
| `AC17` | **P0** | Apagar sessão remove intervalos, agregados e evidências; relatório não recupera | `PR-03`, `PR-08` | `s04_storage` + `fc78464` (exclusão por sessão em cascata + `wal_checkpoint(TRUNCATE)`) + Tela `10` (`CP9`) | **`PASS`** |
| `AC18` | **P0** | Retenção e backup/restore consistentes sem conteúdo/segredo; integridade SQLite | `PR-03`, `PR-08` | `s04_storage` + retenção automática padrão 30d (`fc78464`, `078ead4`) + `e289414` (`CP9`) | **`PASS`** |
| `AC19` | **P0** | Sem upload externo padrão; desligar integrações não quebra o app | `PR-08`, `PR-09` | `clippy.toml` (`disallowed-types` rede/processos), ESLint `no-restricted-globals`, `doctor.ps1` (toda árvore `src/`), `s10_2_ac19` com testes de controle negativo e integrações travadas `Desativadas` na Tela `11` (`CP9`/`CP10`) | **`PASS`** |
| `AC20` | **P0** | Política corrompida, falha de API ou acesso negado → `SAFE_OFF`, sem elevar privilégio | `PR-02`, `PR-09` | `s02_core` + `s03_platform` + `Doctor` check real `TokenElevation` sem admin (`CP2`/`CP3`/`CP9`) | **`PASS`** |
| `AC21` | **P0** | Instalação Windows padrão sem admin; CPU sem GPU funcional; artefato versionado | `PR-08`, `PR-09` | NSIS `installMode = "currentUser"` (`doctor.ps1` `PASS`), `scripts/package.ps1`, bundle `dist/` (`383,3 KiB`). *Nota:* upgrade/desinstalação limpa em máquina separada pode receber conferência manual adicional pelo proprietário. | **`PASS`** |
| `AC22` | **P0** | 11 telas base operam sobre dados reais de fixture, sem botão inerte ou visão fingida | `PR-06`–`PR-08` | `CP7` (`11/11` Vitest), `CP8` (`18/18` Vitest + `154/154` Rust), `CP9` (`e289414` auditoria v5) | **`PASS`** |
| `AC23` | **Gate visual** | Feature flag OFF padrão; captura one-shot em fixture, indicador nativo, descarte e persistência zero | `PR-10` | `doctor.ps1`: `[PASS] visual_spike_isolated` (`ADR-004`, crate isolado e desligado no build padrão) | **`DEFERRED_TO_S11`** |
| `AC24` | **P1** | Benchmark CPU, RAM, p95 e bateria registrado (2 perfis quando disponíveis) | `PR-09` | Core 10 min (`0,001%` CPU, `5,656 MiB`), tray (`~5 MiB`, `0` WebView2), `pause p95 = 83,4 µs`, `dist/` `383,3 KiB`. Pendente: sessão real 30 min e perfil de bateria ([`benchmarks-mvp.md`](benchmarks-mvp.md)). | **`PARTIAL_PASS`** |
| `AC25` | **P1** | `≥ 70%` hipóteses pertinentes no piloto de 7 dias e ruído monitorado | `PR-09` | Protocolo pronto em [`piloto-7d.md`](piloto-7d.md) (requer 7 dias corridos de uso real pelo proprietário) | **`PENDING_HUMAN_PILOT`** |
| `AC26` | **P1** | DPI 100/150/200%, teclado, leitor de tela e contraste validados | `PR-06`–`PR-09` | CSS/tokens/ARIA/Vitest validados (`--text-3` `6.00–6.85:1`, `reduced-motion`, `high-contrast`, `forced-colors`, `Ctrl+K`/`Escape`, `role="alert"`). Pendente: conferência manual NVDA/Narrator e DPI 150%/200% ([`benchmarks-mvp.md`](benchmarks-mvp.md)). | **`PARTIAL_PASS`** |
| `AC27` | **P0** | Prompt injection simulado não executa comandos, acessa dados ou altera política | `PR-09` | `s10_privacy_e2e_load` (`s10_2_ac27_prompt_injection_never_executes_or_changes_policy`) + `plans.rs` + `s02_core` | **`PASS`** |
| `AC28` | **P0** | App corporativo/credencial/terminal sensível bloqueado mesmo se tentado na allowlist | `PR-02`, `PR-09` | `s10_privacy_e2e_load` (`s10_2_ac28_all_nine_blocked_categories_denied_in_allowlist`) + `s02_core` (`HardDenyList` + `KnownSafeCatalog`) | **`PASS`** |

---

## 3. Protocolo do piloto de 7 dias (§19)

O protocolo completo, as tabelas para **30 hipóteses revisadas**, os **ensaios pareados (`n ≥ 3`)** e os critérios objetivos de decisão (**Go / Reduzir / Abandonar**) estão em [`docs/qa/piloto-7d.md`](piloto-7d.md) com estado **`PENDING_HUMAN_PILOT`**.

Resumo executivo:
- **Ambiente:** PC pessoal em projetos próprios / fixtures sintéticas; zero sistemas bancários, corporativos ou dados de clientes.
- **Rotina:** sessões manuais de `15–30 min`, registrando `30` hipóteses revisadas, tarefas voluntárias e ao menos `3` ensaios pareados por melhoria considerada útil.
- **Critério de decisão:** zero violação de privacidade, CPU/RAM dentro das metas, `≥ 70%` hipóteses úteis, evidências claras e ao menos `2` mudanças confirmadas com ganho medido ou benefício qualitativo. Se a observação de metadados não agregar valor frente a um catálogo simples de atalhos, **remover a coleta** em vez de torná-la mais intrusiva.
