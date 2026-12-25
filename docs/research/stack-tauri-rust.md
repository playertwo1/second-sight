# Auditoria da Stack Adotada — `ADR-001` (`S00.3`)

- **Data da verificação:** 2026-12-25 (UTC)
- **Fonte dos metadados:** API pública do `crates.io` (`crates.io/api/v1/crates/*`) e `npm view` no registro oficial npm em `2026-12-25`.
- **Licença do projeto:** **MIT** ([`LICENSE`](../../LICENSE)) — compatível com todas as dependências diretas abaixo (`MIT`, `Apache-2.0` e `Apache-2.0 OR MIT`) e transitivas auditadas na §3.

> **Nota sobre benchmarks de runtime:** consumo de CPU/RAM combinado (processo Rust + WebView2) e acessibilidade com NVDA/Narrator serão medidos sobre o workspace executável e fixture sintética em `S01` (`baseline-f0.md`, `10 min` em `S01.5`), `S07–S09` (UI e acessibilidade) e `S10` (`benchmarks-mvp.md`, `30 min` em `S10.4` e validação final `S10.5`). Nenhum número de runtime é fabricado neste documento.

---

## 1. Crates Rust Centrais (`crates.io`, verificado em 2026-12-25)

| Crate | Versão estável verificada | Licença | Repositório | Decisão |
|---|---|---|---|---|
| `tauri` | `2.13.1` *(alpha `3.0.0-alpha.7` ignorada)* | `Apache-2.0 OR MIT` | `github.com/tauri-apps/tauri` | **ADOTAR** |
| `tauri-plugin-single-instance` | `2.5.5` *(alpha `3.0.0-alpha.3` ignorada)* | `Apache-2.0 OR MIT` | `github.com/tauri-apps/plugins-workspace` | **ADOTAR** |
| `windows` | `0.101.0` | `MIT OR Apache-2.0` | `github.com/microsoft/windows-rs` | **ADOTAR** |
| `rusqlite` | `0.44.0` | `MIT` | `github.com/rusqlite/rusqlite` | **ADOTAR** |
| `libsqlite3-sys` *(transitiva de `rusqlite`)* | `0.41.0` | `MIT` | `github.com/rusqlite/rusqlite` | **ADOTAR** |

*Versões efetivamente travadas no `Cargo.lock` em `S01`: `tauri 2.13.1`, `windows 0.62.2` (escolhida por estabilidade de API Win32 frente à `0.101.0` disponível; `second-sight-platform` habilita apenas features mínimas de `GetLastInputInfo`, `QueryFullProcessImageNameW`, `WTSRegisterSessionNotification`, `RegisterSuspendResumeNotification`, `Win32_Graphics_Gdi` e `HWND_MESSAGE`). `rusqlite` + amalgamation SQLite entrarão no `Cargo.lock` em `S04` e `tauri-plugin-single-instance` em `S03`.*

### Auditoria por crate
- **`tauri` v2 (`2.13.1`) e `tauri-plugin-single-instance` (`2.5.5`):**
  - **Windows 11 sem admin:** Sim; utiliza o **WebView2 Runtime** já presente no sistema (`159.0.4402.78` verificado em [`ambiente.md`](ambiente.md)).
  - **Superfície de privilégio e capabilities mínimas:**
    - **Zero servidor HTTP / zero porta aberta:** IPC interno via `tauri::command`.
    - **Zero shell genérico:** não instalar `tauri-plugin-shell` nem permitir execução de comandos arbitrários.
    - **Zero filesystem irrestrito:** não conceder `fs:allow-*` genérico ao frontend; leitura/escrita passa pelo backend Rust (`PolicyEngine` + `second-sight-export` com preview/consentimento).
    - **Capabilities mínimas em `src-tauri/capabilities/`:** apenas comandos explicitamente declarados e eventos de janela/tray necessários.
  - **Risco RAM / WebView2:** risco principal para o orçamento `≤ 250 MiB`. Mitigação planejada: fechar/ocultar janela para o tray mantendo apenas o backend Rust ativo durante observação prolongada, validar no baseline de `10 min` em `S01.5` (`baseline-f0.md`) e confirmar na sessão completa de `30 min` em `S10.4` (`benchmarks-mvp.md`).
  - **Single instance:** garante uma única instância por usuário interativo (`AC06` / §5).

- **`windows` (`0.101.0`):**
  - **Windows 11 sem admin:** Sim; bindings oficiais mantidos pela Microsoft.
  - **Features mínimas:** habilitar apenas módulos estritamente necessários para `GetLastInputInfo`, eventos de sessão (`WM_WTSSESSION_CHANGE` / `WTS_SESSION_LOCK` / `WTS_SESSION_LOGOFF`), energia (`WM_POWERBROADCAST` / `PBT_APMSUSPEND`) e obtenção de identificador normalizado de app permitido (sem ler título, caminho, URL ou linha de comando).
  - **Spike visual (`PR-10`):** features de `Windows.Graphics.Capture` ficam confinadas exclusivamente ao crate `second-sight-visual-spike` atrás da feature flag `visual_spike` desligada por padrão (`ADR-004`).
  - **Comportamento fail-closed:** qualquer retorno de erro da API Win32/WinRT deve resultar em transição para `SAFE_OFF` / `unobserved`, nunca elevação de privilégio.

- **`rusqlite` (`0.44.0`, feature `bundled`):**
  - **Windows 11 sem admin:** Sim; SQLite compilado estaticamente sem depender de DLL externa.
  - **Segurança e retenção:** `PRAGMA journal_mode = WAL`, `foreign_keys = ON`, `secure_delete = ON`, `busy_timeout = 5000`, `wal_checkpoint(TRUNCATE)` e `VACUUM` após exclusão (`ADR-002`).
  - **Performance:** validar consultas de dashboard (`p95 ≤ 500 ms`) em `S04` e na carga sintética de 30 dias em `S10` (`S10.3`).

---

## 2. Pacotes Frontend e Testes (`npm`, verificado em 2026-12-25)

| Pacote | Versão verificada | Licença | Papel | Decisão |
|---|---|---|---|---|
| `react` | `19.3.1` | `MIT` | UI declarativa desktop-first | **ADOTAR** |
| `react-dom` | `19.3.1` | `MIT` | Renderer DOM para WebView2 | **ADOTAR** |
| `typescript` | `7.1.2` | `Apache-2.0` | Tipagem estrita dos DTOs e UI | **ADOTAR** |
| `tailwindcss` | `4.3.5` | `MIT` | Design tokens Obsidian Mica | **ADOTAR** |
| `@tailwindcss/vite` | `4.3.5` | `MIT` | Integração Tailwind v4 com Vite | **ADOTAR** |
| `vite` | `8.4.6` | `MIT` | Build frontend e HMR local | **ADOTAR** |
| `@tauri-apps/api` | `2.13.0` | `Apache-2.0 OR MIT` | Bindings tipados IPC Tauri v2 | **ADOTAR** |
| `@tauri-apps/cli` | `2.13.1` | `Apache-2.0 OR MIT` | CLI dev/build Tauri v2 | **ADOTAR** |
| `vitest` | `5.1.2` | `MIT` | Testes unitários de UI/componentes | **ADOTAR** |
| `@playwright/test` | `1.66.1` | `Apache-2.0` | Testes E2E apenas em fixture sintética | **ADOTAR** |

### Restrições obrigatórias para frontend e testes
- Fixar todas as versões exatas via `package-lock.json` em `S01` (sem scripts de instalação não revisados).
- Avaliar compatibilidade de `typescript 7.1.2` e `vite 8.4.6` com plugins do ecossistema React/Tailwind/Vitest durante o bootstrap de `S01` (se houver incompatibilidade de peer dependency, registrar pin estável no `package-lock.json` e atualizar este doc).
- `Playwright` e `Vitest` executam **exclusivamente** contra fixtures sintéticas locais — nunca tocar no desktop real do usuário.
- Garantir acessibilidade (teclado, foco, alto contraste, `prefers-reduced-motion`, DPI 100–200%, NVDA/Narrator) no WebView2 durante `S07–S09`, com validação final em `S10.5`.

---

## 3. Verificação de Compatibilidade de Licenças

- Projeto Second Sight: **`MIT`** ([`LICENSE`](../../LICENSE)).
- **Dependências diretas auditadas em `S00` e travadas em `S01`:** apenas **`MIT`**, **`Apache-2.0`** e dual **`Apache-2.0 OR MIT`**.
- **Pins reais do `package-lock.json` em `S01`:** `react`/`react-dom 19.3.1`, `tailwindcss 3.4.19` (selecionada pela compatibilidade imediata com `tailwind.config.js`), `typescript 5.9.3`, `vite 8.4.6`, `vitest 5.1.2`, `@tauri-apps/api 2.13.0`, `@tauri-apps/cli 2.13.1`.
- **Dependências transitivas `MPL-2.0` conferidas nos lockfiles de `S01`:**
  - `Cargo.lock` (grafo do Tauri `2.13.1`): `cssparser 0.38.0`, `cssparser-macros 0.7.1`, `selectors 0.41.0`, `dtoa-short 0.3.5` e `option-ext 0.2.0`.
  - `package-lock.json` (grafo de desenvolvimento do `vite 8.4.6`): `lightningcss 1.33.0` (`MPL-2.0`, e seus binários por plataforma).
  - Todos os pacotes `MPL-2.0` são copyleft fraco por arquivo, sem modificação de fonte, compatíveis com `MIT`, e entrarão formalmente na SBOM (`docs/security/sbom-mvp.json`, `S10.6`).
- **Nenhuma** dependência GPL/AGPL ou licença restritiva incompatível foi aprovada.

---

## 4. Comandos de verificação reproduzíveis

```powershell
# npm registry
@('react','react-dom','tailwindcss','@tailwindcss/vite','vite','vitest','@playwright/test','typescript','@tauri-apps/api','@tauri-apps/cli') | ForEach-Object {
  npm view $_ version license
}

# crates.io API
$headers = @{ 'User-Agent' = 'SecondSightResearch/1.0' }
@('tauri','tauri-plugin-single-instance','windows','rusqlite','libsqlite3-sys') | ForEach-Object {
  $r = Invoke-RestMethod -Uri "https://crates.io/api/v1/crates/$_" -Headers $headers
  "$_ -> $($r.crate.max_stable_version) ($($r.versions[0].license))"
}
```
