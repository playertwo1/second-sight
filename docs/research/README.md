# Pesquisa e Auditoria Técnica — Fase F0 (`PR-01`)

Este documento orienta a auditoria de referências e dependências prevista na §14 de [`docs/SPEC.md`](../SPEC.md), atualizada para incluir os componentes centrais da stack **Tauri v2 + Rust + React/TypeScript** aprovada em [`ADR-001`](../adr/ADR-001-stack-tauri-rust-react.md).

> **Situação atual:** Auditoria estática **concluída em 2026-12-25** (`S00` / `PR-01a` / Checkpoint `CP0`). Todos os repositórios e pacotes abaixo possuem versão/tag/commit verificado, licença e decisão explícita (`ADOTAR`, `REJEITAR` ou `ADIAR`); páginas vivas do Microsoft Learn são registradas como documentação viva não versionada por tag. Métricas de runtime (baseline de `10 min` em `S01.5` e sessão completa de `30 min` em `S10.4`) ficam referenciadas a `S01` (`baseline-f0.md`) e `S10` (`benchmarks-mvp.md`), sem fabricação de números.

Inventários detalhados:
- [`ambiente.md`](ambiente.md) — versões locais Windows 11 x64, Rust, MSVC, SDK, WebView2, Node/npm e lacunas de packaging.
- [`referencias-spec.md`](referencias-spec.md) — auditoria de todas as referências da §14 de `docs/SPEC.md`.
- [`stack-tauri-rust.md`](stack-tauri-rust.md) — auditoria de crates Rust e pacotes npm da `ADR-001`.

---

## 1. Referências da especificação (§14)

| Referência | Uso proposto no estudo | Restrição obrigatória | Decisão / Evidência (2026-12-25) |
|---|---|---|---|
| ActivityWatch & docs watchers | Modelagem de intervalos, merge e heartbeat | Excluir explicitamente títulos, URLs e sinais de entrada | **ADOTAR** (`v0.14.5`, `MPL-2.0`, estudo apenas) — [ficha](referencias-spec.md#21-activitywatch--docs-watchers) |
| PowerToys & Shortcut Guide | UX de ensino e documentação de atalhos | Não clonar UI; sem remapeamento, hooks ou ações automáticas | **ADOTAR** (`v0.103.3551`, `MIT`, UX apenas) — [ficha](referencias-spec.md#22-powertoys--shortcut-guide) |
| Windows.UI.Composition-Win32-Samples | Referência para spike one-shot de captura (`PR-10`) | Não adaptar para captura contínua, display inteiro ou bypass | **ADIAR** (`master@ee50e2ea137d`, `MIT`, `PR-10`) — [ficha](referencias-spec.md#23-windowsuicomposition-win32-samples) |
| Microsoft Learn: Screen capture | Picker do usuário e preservação do indicador nativo | Não ocultar indicador nem assumir suporte universal | **ADIAR** (docs vivas Microsoft, `PR-10`) — [ficha](referencias-spec.md#24-microsoft-learn-screen-capture) |
| Microsoft Learn: GetLastInputInfo | Detecção de idle na sessão interativa | Não equivale a trabalho; não observar outras sessões | **ADOTAR** (API Win32 via `windows`, `MIT OR Apache-2.0`) — [ficha](referencias-spec.md#25-microsoft-learn-getlastinputinfo) |
| Microsoft Learn: UI Automation | Acessibilidade, testes em fixture e limites | Não coletar árvore/texto de apps reais | **REJEITAR** coleta / **ADIAR** fixture — [ficha](referencias-spec.md#26-microsoft-learn-ui-automation) |
| SQLite | WAL, foreign keys, checkpoint e `secure_delete` | Usar biblioteca estável sem fork | **ADOTAR** (`3.55.0`, Public Domain, via `rusqlite`) — [ficha](referencias-spec.md#27-sqlite) |
| ONNX Runtime & Ollama | Inferência local opcional pós-gate | Não exigir servidor/GPU no MVP; auditar licenças de pesos | **ADIAR** (`v1.32.0` / `v0.40.26`, `MIT`, pós-gate) — [ficha](referencias-spec.md#28-onnx-runtime) |
| WindowsAppSDK, WindowsAppSDK-Samples, Microsoft Learn: Windows App SDK, FlaUI, CommunityToolkit, EF Core, xUnit | Legado da §14 (.NET / WinUI 3) | Substituídos pela `ADR-001` | **REJEITAR** *(16/16 itens da §14 cobertos)* — [tabela](referencias-spec.md#3-referências-da-14-rejeitadassubstituídas-pela-adr-001) |

## 2. Dependências centrais da stack adotada (`ADR-001`)

| Componente | Papel | Pontos obrigatórios de auditoria F0 | Decisão / Evidência (2026-12-25) |
|---|---|---|---|
| **Tauri v2** (`tauri`, `tauri-plugin-single-instance`) | Shell desktop Windows 11, tray nativo, IPC tipado | Versão estável, licença (MIT/Apache-2.0), modelo de *capabilities*, consumo RAM com WebView2 | **ADOTAR** (`2.13.1` / `2.5.5`, `Apache-2.0 OR MIT`; RAM em `S01`) — [ficha](stack-tauri-rust.md#1-crates-rust-centrais-cratesio-verificado-em-2026-12-25) |
| **Microsoft `windows` crate (`windows-rs`)** | APIs Win32/WinRT (`GetLastInputInfo`, WTS lock/logoff, `Windows.Graphics.Capture`) | Features mínimas habilitadas, comportamento em lock/sleep/UAC, licença MIT/Apache-2.0 | **ADOTAR** (`0.101.0`, `MIT OR Apache-2.0`) — [ficha](stack-tauri-rust.md#1-crates-rust-centrais-cratesio-verificado-em-2026-12-25) |
| **`rusqlite` (bundled SQLite)** | Persistência local SQLite WAL + FK | Versão SQLite embutida, `secure_delete`, migrações e performance em base de 30 dias | **ADOTAR** (`0.44.0`, `MIT`; perf em `S04`/`S10`) — [ficha](stack-tauri-rust.md#1-crates-rust-centrais-cratesio-verificado-em-2026-12-25) |
| **React + TypeScript + Tailwind CSS + Vite** | Frontend desktop-first acessível | Versões pinadas no `package-lock.json`, acessibilidade NVDA/Narrator no WebView2, bundle size | **ADOTAR** (`19.3.1` / `7.1.2` / `4.3.5` / `8.4.6`, `MIT`/`Apache-2.0`) — [ficha](stack-tauri-rust.md#2-pacotes-frontend-e-testes-npm-verificado-em-2026-12-25) |
| **Vitest + Playwright (em fixture)** | Testes de UI, teclado, DPI e fluxo sintético | Executar apenas contra fixtures sintéticas, sem tocar desktop real | **ADOTAR** (`5.1.2` / `1.66.1`, `MIT`/`Apache-2.0`) — [ficha](stack-tauri-rust.md#2-pacotes-frontend-e-testes-npm-verificado-em-2026-12-25) |

## 3. Checklist obrigatório por item auditado

Para cada item acima, criar/preencher registro em `docs/research/` contendo:
1. Versão exata / commit / tag avaliada.
2. Licença e requisitos de atribuição.
3. Suporte confirmado no Windows 11 x64 sem privilégios administrativos.
4. Impacto medido de CPU e RAM (baseline em idle e em sessão ativa de 30 min).
5. Superfície de privilégio e dados efetivamente acessados.
6. Comportamento sob lock, sleep, troca de usuário, crash e acesso negado.
7. Decisão final (`ADOTAR` / `REJEITAR` / `ADIAR`) e comandos de verificação reproduzíveis.
