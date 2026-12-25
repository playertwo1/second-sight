# Baseline F0 — Spike de plataforma e shell (S01 / PR-01b / CP1)

**Estado:** medição executada em 24/12/2026 (hardware e comandos abaixo). Escopo: spike mínimo `OFF`/`pause`/`lock` e shell Tauri sem UI avançada. **Não** é o benchmark final de `CP10` (AC24/AC25), que exige sessão de 30 min com dados sintéticos e perfis adicionais.

## 1. Hardware e sistema (medido)

| Item | Valor |
|---|---|
| CPU | AMD Ryzen 5 5600X — 6 núcleos físicos / 12 lógicos |
| RAM física | 17 078 198 272 bytes (≈ 15,9 GiB) |
| Placa-mãe | B550M GAMING |
| GPU presente | NVIDIA GeForce RTX 4060 Ti (não usada pelo core) |
| SO | Microsoft Windows 11 Pro, versão 10.0.26300, build 26300 |
| Toolchain | rustc/cargo 1.101.0, MSVC 14.51.36231, WinSDK 10.0.26100.0, Node 24.18.1, npm 12.0.2 |
| Plano de energia / bateria | não registrado nesta medição (AC24 pede dois perfis em F4/CP10) |

## 2. Resultados medidos

### 2.1 Spike mínimo (`baseline_spike`, release, sem WebView2)

Comando: `baseline_spike.exe --duration-secs 600 --interval-ms 500 --cut-cycles 200` (executado em segundo plano, saída em JSON). `run_id`: `e6166ab0-7c3a-4cf7-9acb-14f5bd776c74`.

| Métrica | Resultado |
|---|---|
| Duração medida da fase contínua | **600,46 s** (meta: 600 s) |
| Amostras emitidas em `Running` | 1 199 (intervalo 500 ms) |
| Amostras com nome-base do app em primeiro plano | 1 199 (sem título, URL ou caminho) |
| Falhas de sensor | 0 |
| Amostras emitidas em `OFF` no boot | **0** |
| CPU média do processo | **0,001 %** (normalizado por 12 lógicos) |
| Working Set do spike (início / fim / pico) | 5,578 / 5,641 / 5,656 MiB |
| Latência de `pause` (p50 / p95 / máx., 200 ciclos) | < 0,1 µs (resolução do timer) |
| Latência de `lock` (p50 / p95 / máx., 200 ciclos) | < 0,1 µs (resolução do timer) |
| Latência de `stop` (p50 / p95 / máx., 200 ciclos) | < 0,1 µs (resolução do timer) |
| Eventos emitidos após `pause`/`lock`/`stop` | **0** |
| Anomalias de transição de estado | **0** |

**Interpretação honesta:** a latência medida é a da transição interna do `SpikeMonitor`, que é síncrona e não consulta o sensor fora de `Running`. Ela **não** mede o tempo entre o usuário bloquear/suspender a sessão no SO e a entrega da mensagem ao processo. O listener Win32 real (`session_events.rs`: `HWND_MESSAGE` + `WTSRegisterSessionNotification` + `RegisterSuspendResumeNotification` com `DEVICE_NOTIFY_WINDOW_HANDLE`) foi implementado e testado em registro e despacho direto ao `HWND` sem admin na integração de `S01`, mas a entrega física pelo SO (suspensão/lock reais) e a integração com System Tray ficam para `S03` (ver §4).

### 2.2 Shell Tauri (`second-sight.exe`, release, `--no-bundle`)

Medido com o processo e seus filhos (`msedgewebview2` etc.), 12 s após o boot, amostragens a cada 10 s, 60 s por fase.

| Fase | Duração | Processos na árvore | Working Set médio | Working Set máximo | CPU média da árvore |
|---|---|---|---|---|---|
| Janela visível | 61,3 s | 7 | **359,3 MiB** | 362,7 MiB | 0,030 % |
| Janela minimizada (`SW_MINIMIZE`) | 60,7 s | 7 | **359,7 MiB** | 360,2 MiB | 0,024 % |

Detalhamento em um boot (20 s após o início), por processo:

| Processo | Working Set (MiB) | Private (MiB) |
|---|---|---|
| `second-sight` (host Rust) | 25,9 | 5,8 |
| `msedgewebview2` (6 processos) | 120,5 + 14,2 + 67,5 + 38,7 + 24,1 + 57,7 | 34,8 + 3,6 + 78,3 + 11,8 + 7,5 + 22,1 |
| `vctip` (processo não identificado na árvore) | 59,1 | 38,0 |
| **Soma (8 processos)** | **407,7** | **201,9** |

Observações:
- **Working Set da soma supera o alvo de 250 MiB** em qualquer fase medida. Working Set soma páginas compartilhadas entre processos do WebView2, então superestima; a soma de *Private* (201,9 MiB, incluindo `vctip`) é a referência mais conservadora do uso exclusivo. Sem `vctip`, *Private* ≈ 163,9 MiB.
- O host Rust sozinho ocupa ~26 MiB de Working Set. O custo dominante é o WebView2.
- Minimizar a janela **não** reduziu a memória, porque ainda não existe bandeja nem suspensão do WebView2 (S03).
- O processo `vctip.exe` aparece como filho da árvore do app. Não foi investigada a origem; deve ser verificado em S03 e excluído se não pertencer ao produto.

## 3. Mitigação obrigatória (registrada para S03 / CP3)

Como o alvo de RAM (≤ 250 MiB) não foi atingido com a janela aberta, fica registrado como **requisito obrigatório** antes de `CP3`:

1. Fechar a janela principal **para a bandeja** deve **destruir ou suspender** o WebView2 (`ICoreWebView2_3::TrySuspend` e/ou reduzir `MemoryUsageTargetLevel` para `Low`). Ao reabrir, recarregar a UI a partir do estado do backend.
2. Enquanto estiver na bandeja, a árvore medida precisa ficar ≤ 250 MiB de *Private* e ≤ 250 MiB de Working Set. Repetir esta medição com tray ativo antes de liberar CP3.
3. Se a suspensão não bastar, reduzir a UI (menos componentes, sem gráficos pesados) ou reavaliar a stack (ADR-001, risco 1). Não aceitar a violação em silêncio.

## 4. Itens não concluídos nesta fatia (NOT_RUN / BLOCKED)

| Item | Status | Motivo |
|---|---|---|
| Registro Win32 WTS + `RegisterSuspendResumeNotification` e despacho no `HWND` | **PASS** (integração `S01`) | Implementado em `session_events.rs` (`WTSRegisterSessionNotification` + `RegisterSuspendResumeNotification(DEVICE_NOTIFY_WINDOW_HANDLE)`), testado sem admin em `windows_session_listener_registers_and_stops_cleanly` e `windows_session_listener_dispatches_wts_and_power_messages`. |
| Corte ponta a ponta por lock/sleep **físicos** do SO | **NOT_RUN** | Depende de teste com bloqueio/suspensão reais do SO e integração completa do lifecycle + `PolicyEngine` + System Tray em `S03`. |
| Medição com janela minimizada **na bandeja** | **NOT_RUN** | Tray é `S03`. A medição de §2.2 é com janela minimizada na barra de tarefas. |
| `tauri build` com instalador NSIS | **NOT_RUN** | Compilação `tauri build --no-bundle` em release passou; o instalador depende de download das ferramentas NSIS e fica para `S09`. |
| Latência ponta a ponta de corte (SO → sensor parado) | **NOT_RUN** | Depende da integração completa com lifecycle e tray em `S03`. |
| Benchmark de 30 min e 2 perfis de energia | **NOT_RUN** | Escopo de `CP10` (`AC24`/`AC25`). |

## 5. Comandos executados (resultado)

Todos a partir da raiz do repositório, com `CARGO_TARGET_DIR=G:\t3\scratch\second-sight-target`:

- `cargo fmt --all -- --check` → **PASS**
- `cargo check --locked -p second-sight-platform --all-targets` → **PASS**
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → **PASS**
- `cargo test --workspace --locked` → **PASS** (platform: 19; synthetic-fixture: 14; core: 1)
- `npm ci`, `npm run lint`, `npm run typecheck`, `npm run test` (4 testes), `npm run build` → **PASS**
- `npm run tauri -- build --no-bundle` → **PASS** (release)
- `cargo run -p synthetic-fixture --bin synthetic-dataset -- --seed 42 --segments 120` → **PASS**; sem canários nem nomes de apps bloqueados na saída.
- Medições: `baseline_spike --duration-secs 600` (§2.1) e árvore do shell (§2.2).

## 6. Limitações desta medição

- Uma única execução de 600 s do spike e duas fases de 60 s do shell, em uma máquina; não há variância entre execuções.
- Sessão do usuário com outros apps abertos (uso real); não há perfil controlado.
- O spike mede apenas o próprio processo; não inclui o impacto de outras sessões de WebView2 de outros apps.
