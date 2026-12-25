# Pesquisa e Auditoria Técnica — Fase F0 (`PR-01`)

Este documento orienta a auditoria de referências e dependências prevista na §14 de [`docs/SPEC.md`](../SPEC.md), atualizada para incluir os componentes centrais da stack **Tauri v2 + Rust + React/TypeScript** aprovada em [`ADR-001`](../adr/ADR-001-stack-tauri-rust-react.md).

> **Situação atual:** `NOT_RUN`. Os links da especificação são candidatos de estudo e **não** representam bibliotecas previamente auditadas, clonadas ou aprovadas. Na fase `F0 / PR-01`, o agente deverá pinar commit/tag, revisar `README`/`LICENSE`, testar em VM/fixture descartável e registrar as evidências nesta pasta.

---

## 1. Referências da especificação (§14)

| Referência | Uso proposto no estudo | Restrição obrigatória | Estado |
|---|---|---|---|
| ActivityWatch & docs watchers | Modelagem de intervalos, merge e heartbeat | Excluir explicitamente títulos, URLs e sinais de entrada | `NOT_RUN` |
| PowerToys & Shortcut Guide | UX de ensino e documentação de atalhos | Não clonar UI; sem remapeamento, hooks ou ações automáticas | `NOT_RUN` |
| Windows.UI.Composition-Win32-Samples | Referência para spike one-shot de captura (`PR-10`) | Não adaptar para captura contínua, display inteiro ou bypass | `NOT_RUN` |
| Microsoft Learn: Screen capture | Picker do usuário e preservação do indicador nativo | Não ocultar indicador nem assumir suporte universal | `NOT_RUN` |
| Microsoft Learn: GetLastInputInfo | Detecção de idle na sessão interativa | Não equivale a trabalho; não observar outras sessões | `NOT_RUN` |
| Microsoft Learn: UI Automation | Acessibilidade, testes em fixture e limites | Não coletar árvore/texto de apps reais | `NOT_RUN` |
| SQLite | WAL, foreign keys, checkpoint e `secure_delete` | Usar biblioteca estável sem fork | `NOT_RUN` |
| ONNX Runtime & Ollama | Inferência local opcional pós-gate | Não exigir servidor/GPU no MVP; auditar licenças de pesos | `NOT_RUN` |

## 2. Dependências centrais da stack adotada (`ADR-001`)

| Componente | Papel | Pontos obrigatórios de auditoria F0 | Estado |
|---|---|---|---|
| **Tauri v2** (`tauri`, `tauri-plugin-single-instance`) | Shell desktop Windows 11, tray nativo, IPC tipado | Versão estável, licença (MIT/Apache-2.0), modelo de *capabilities*, consumo RAM com WebView2 | `NOT_RUN` |
| **Microsoft `windows` crate (`windows-rs`)** | APIs Win32/WinRT (`GetLastInputInfo`, WTS lock/logoff, `Windows.Graphics.Capture`) | Features mínimas habilitadas, comportamento em lock/sleep/UAC, licença MIT/Apache-2.0 | `NOT_RUN` |
| **`rusqlite` (bundled SQLite)** | Persistência local SQLite WAL + FK | Versão SQLite embutida, `secure_delete`, migrações e performance em base de 30 dias | `NOT_RUN` |
| **React + TypeScript + Tailwind CSS + Vite** | Frontend desktop-first acessível | Versões LTS pinadas no `package-lock.json`, acessibilidade NVDA/Narrator no WebView2, bundle size | `NOT_RUN` |
| **Vitest + Playwright (em fixture)** | Testes de UI, teclado, DPI e fluxo sintético | Executar apenas contra fixtures sintéticas, sem tocar desktop real | `NOT_RUN` |

## 3. Checklist obrigatório por item auditado

Para cada item acima, criar/preencher registro em `docs/research/` contendo:
1. Versão exata / commit / tag avaliada.
2. Licença e requisitos de atribuição.
3. Suporte confirmado no Windows 11 x64 sem privilégios administrativos.
4. Impacto medido de CPU e RAM (baseline em idle e em sessão ativa de 30 min).
5. Superfície de privilégio e dados efetivamente acessados.
6. Comportamento sob lock, sleep, troca de usuário, crash e acesso negado.
7. Decisão final (`ADOTAR` / `REJEITAR` / `ADIAR`) e comandos de verificação reproduzíveis.
