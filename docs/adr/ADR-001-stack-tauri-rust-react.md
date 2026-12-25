# ADR-001: Stack Desktop Híbrida — Tauri v2 + Rust (Backend) + React/TypeScript/Tailwind CSS (Frontend)

- **Estado:** Aprovada pelo proprietário (24/12/2026)
- **Divergência registrada em relação a:** [`docs/SPEC.md`](../SPEC.md) §4 (*"Stack proposta: C# / .NET LTS + WinUI 3/XAML"*)

## Contexto

A especificação original (§4) propôs uma aplicação desktop Windows-first em C# / .NET LTS com WinUI 3/XAML (e WPF como fallback). Durante o planejamento e confirmação de arquitetura com o proprietário, avaliou-se a adoção de uma stack híbrida desktop com frontend React/TypeScript moderno para acelerar o design visual, animações acessíveis e iteração de interface, preservando rigorosamente todas as garantias de segurança, privacidade e orçamento de recursos da §7 (CPU média ≤ 2%, RAM ≤ 250 MiB sem visão/LLM, instalação padrão sem admin, sem servidor HTTP).

## Decisão

Adotar **Tauri v2** como shell desktop para **Windows 11 x64**, dividido em:

1. **Frontend (UI):**
   - **React + TypeScript + Tailwind CSS (Vite)** rodando sobre o **WebView2 nativo** do Windows 11.
   - Sem empacotar um runtime Chromium completo (diferente do Electron), mantendo o consumo de memória dentro do orçamento `≤ 250 MiB` e o instalador compacto.
   - Tipagem compartilhada com o backend via contratos versionados (DTOs JSON estritos) sobre IPC interno do Tauri (`invoke`).

2. **Backend (Core local in-process em Rust):**
   - Workspace modular em `src-tauri/crates/`:
     - `second-sight-core`: `ConsentManager`, `PolicyEngine` fail-closed, modelos de domínio, enums de erro discriminados (§10).
     - `second-sight-platform`: adaptadores Windows 11 via crate oficial `windows` (Microsoft) para `GetLastInputInfo`, eventos de sessão (lock, logoff, troca de usuário, sleep/resume), identificador normalizado de app permitido (sem ler título, caminho, URL ou linha de comando) e System Tray nativo.
     - `second-sight-storage`: SQLite local com `rusqlite` (`bundled`), WAL, foreign keys, migrações versionadas, retenção, exclusão transacional e backup opt-in.
     - `second-sight-analysis`: `Intervalizer` com relógio monotônico e debounce, motor de regras determinísticas `R01–R06`, catálogo versionado de atalhos, estatísticas de ensaios pareados e gerador de planos MD revisáveis (sem executor).
     - `second-sight-export`: preview com hash SHA-256 e exportação manual em MD/JSON/CSV.
     - `second-sight-visual-spike`: crate isolado, compilado atrás da feature flag `visual_spike` (desligada por padrão), usando `Windows.Graphics.Capture` exclusivamente em janela sintética.

3. **Comunicação e segurança:**
   - **Zero servidor HTTP e zero porta aberta:** toda comunicação frontend ↔ backend ocorre via IPC interno do Tauri v2 (`tauri::command`) com *capabilities* mínimas declaradas em `src-tauri/capabilities/`.
   - **Zero execução remota ou de shell:** a UI nunca tem acesso a APIs de plataforma ou filesystem irrestrito; toda leitura passa pelo `PolicyEngine` no backend Rust.
   - **Sem serviço administrativo:** executa estritamente como usuário interativo padrão do Windows, com single-instance por usuário.

## Mapeamento de contratos (§10 e §17)

| Especificação original (.NET / WinUI 3) | Equivalente adotado (Tauri v2 / Rust / React) |
|---|---|
| `src/SecondSight.App` (WinUI 3) | `src/` (React + TypeScript + Tailwind) + `src-tauri/src/` (shell Tauri) |
| `src/SecondSight.Core` | `src-tauri/crates/second-sight-core` |
| `src/SecondSight.Platform` | `src-tauri/crates/second-sight-platform` (`windows` crate) |
| `src/SecondSight.Storage` (`Microsoft.Data.Sqlite`) | `src-tauri/crates/second-sight-storage` (`rusqlite` bundled, WAL) |
| `src/SecondSight.Analysis` | `src-tauri/crates/second-sight-analysis` |
| `src/SecondSight.Export` | `src-tauri/crates/second-sight-export` |
| `src/SecondSight.VisualSpike` | `src-tauri/crates/second-sight-visual-spike` (feature flag OFF) |
| Interfaces C# (`IConsentService`, `IPolicyEngine`, ...) | Traits Rust + comandos IPC tipados (`tauri::command`) |
| `xUnit` | `cargo test --workspace` + Vitest (UI) + Playwright/WebDriver em fixture |
| `dotnet build/test` | `cargo build/test/clippy/fmt` + `npm run build/lint/typecheck/test` + `tauri build` |
| Instalador EXE / MSIX | Instalador Windows (NSIS/WiX via Tauri bundler, instalação per-user sem admin) |

## Consequências e riscos a validar em F0 (`PR-01`)

- **Positivas:** UI moderna e altamente polida em React/Tailwind com animações acessíveis e `prefers-reduced-motion`; backend Rust com alta segurança de memória, baixo overhead de CPU/RAM e acesso oficial às APIs Win32/WinRT via `windows-rs`; IPC nativo tipado sem HTTP.
- **Riscos a medir no benchmark F0:**
  1. Memória residente combinada (processo Rust + WebView2) em sessão de 30 min deve permanecer **≤ 250 MiB** (com mitigação de suspender/minimizar WebView2 para a bandeja quando fechado para o tray).
  2. Comportamento de foco, leitor de tela (NVDA/Narrator) e alto contraste do Windows no WebView2 (DPI 100–200%).
  3. Interoperação de eventos de sessão Windows (`WM_WTSSESSION_CHANGE`, `WM_POWERBROADCAST`) dentro da thread de janela do Tauri/Win32.

## Alternativa descartada

- **Electron:** descartado por embarcar Chromium + Node completos, dificultando o cumprimento do orçamento `RAM ≤ 250 MiB` e aumentando a superfície de ataque e o tamanho do instalador.
- **WinUI 3 / C# (.NET):** preservado como especificação histórica em `docs/SPEC.md`, mas substituído por decisão do proprietário pela maior flexibilidade visual da stack React/TS + segurança e eficiência do backend Rust.
