# Auditoria das Referências da Especificação — §14 (`S00.2`)

- **Data da verificação:** 2026-12-25 (UTC)
- **Fonte dos metadados:** consultas públicas à API do GitHub (`api.github.com`), `sqlite.org` e documentação oficial Microsoft Learn em `2026-12-25`.
- **Escopo:** auditar todos os candidatos listados em [`docs/SPEC.md`](../SPEC.md) §14, fixar versão/tag/commit real, licença, superfície de privilégio, dados acessados, comportamento em lock/sleep/crash, o que **não** copiar e decisão explícita (`ADOTAR`, `REJEITAR` ou `ADIAR`).

> **Nota sobre benchmarks e escopo F0:** impacto de CPU/RAM em execução real não se aplica a referências documentais/estudos conceituais e será medido para a stack adotada em `S01` (`baseline-f0.md`, `10 min`) e `S10` (`benchmarks-mvp.md`, `30 min`). Nenhum repositório externo foi clonado ou executado sobre o desktop real do usuário. A análise detalhada de issues e smoke em VM descartável foi explicitamente dispensada em `S00` para itens puramente documentais ou rejeitados pela `ADR-001`, ficando concentrada na fixture sintética Windows 11 local da stack adotada a partir de `S01`.

---

## 1. Resumo das Decisões

| Referência | Versão / Tag / Commit verificado (2026-12-25) | Licença (SPDX) | Decisão |
|---|---|---|---|
| **ActivityWatch** (`ActivityWatch/activitywatch`) | `v0.14.5` · `master@fefc4636105a` (push `2026-12-24`) | `MPL-2.0` | **ADOTAR** *(estudo conceitual apenas; sem copiar código/UI)* |
| **ActivityWatch Docs** (`ActivityWatch/docs`) | `master@2b6693da5a78` (push `2026-12-23`) | Não declarada no repo (`none`) | **ADOTAR** *(somente estudo de modelo de intervalos)* |
| **PowerToys** (`microsoft/PowerToys`) | `v0.103.3551` · `main@0aadbb8c8229` (push `2026-12-25`) | `MIT` | **ADOTAR** *(somente referência UX de ensino de atalhos)* |
| **Windows.UI.Composition-Win32-Samples** | sem release · `master@ee50e2ea137d` (commit `2023-01-10`; push `2023-11-01`) | `MIT` | **ADIAR** *(uso restrito ao spike visual isolado `PR-10`)* |
| **Microsoft Learn: Screen capture** | Documentação viva (não versionada em tag) | Docs Microsoft | **ADIAR** *(uso restrito ao spike visual `PR-10`)* |
| **Microsoft Learn: GetLastInputInfo** | API Win32 `winuser` (documentação viva) | Docs Microsoft | **ADOTAR** *(via crate `windows` em `second-sight-platform`)* |
| **Microsoft Learn: UI Automation** | API Win32 `winauto` (documentação viva) | Docs Microsoft | **REJEITAR** *(coleta em apps reais)* / **ADIAR** *(testes em fixture)* |
| **SQLite** (`sqlite/sqlite`) | `3.55.0` (`2026-12-07`, `sqlite.org`) · `master@0587294875d9` | Public Domain (`NOASSERTION` no GitHub) | **ADOTAR** *(embarcado via `rusqlite` bundled, sem fork)* |
| **ONNX Runtime** (`microsoft/onnxruntime`) | `v1.32.0` · `main@4c0d36d0abab` (push `2026-12-25`) | `MIT` | **ADIAR** *(pós-gate, opcional, sem GPU no MVP)* |
| **Ollama** (`ollama/ollama`) | `v0.40.26` · `main@74d2531df978` (push `2026-12-25`) | `MIT` | **ADIAR** *(pós-gate, opcional, sem servidor no MVP)* |

---

## 2. Fichas de Auditoria Detalhadas

### 2.1 ActivityWatch & docs watchers
- **Versão / Commit:** `ActivityWatch/activitywatch` release `v0.14.5`, `master@fefc4636105a` (`2026-12-24`); `ActivityWatch/docs` `master@2b6693da5a78` (`2026-12-23`).
- **Licença e atribuição:** `MPL-2.0` (copyleft por arquivo no código principal); repositório `docs` sem licença SPDX detectada pela API do GitHub. **Não copiar código** para evitar contaminação de licença ou acoplamento com watchers amplos.
- **Suporte Windows 11 sem admin:** Sim (processos de usuário padrão).
- **Superfície de privilégio e dados acessados:** Os watchers padrão coletam títulos de janela, nomes de processo irrestritos, URLs (via extensão de navegador) e eventos de atividade.
- **Lock / sleep / crash:** Arquitetura baseada em heartbeat e merge de intervalos tolerante a gaps; porém exige revalidação para nosso requisito `fail-closed` (jamais retomar após lock/sleep).
- **O que NÃO copiar:** UI, servidor HTTP local (`localhost:5600`), watchers de navegador/URL, coleta de títulos de janela, lista geral de processos ou sinais de entrada.
- **Decisão:** **ADOTAR** apenas como referência conceitual para modelagem de intervalos sem sobreposição, heartbeat e merge.

### 2.2 PowerToys & Shortcut Guide
- **Versão / Commit:** `microsoft/PowerToys` release `v0.103.3551`, `main@0aadbb8c8229` (`2026-12-25`).
- **Licença e atribuição:** `MIT` (compatível com MIT do Second Sight).
- **Suporte Windows 11 sem admin:** Sim para grande parte dos módulos de usuário; alguns módulos exigem privilégios elevados (fora do nosso escopo).
- **Superfície de privilégio e dados acessados:** O módulo Shortcut Guide observa tecla modificadora (`Win`) via hook de teclado para exibir overlay.
- **Lock / sleep / crash:** Não aplicável ao MVP do Second Sight porque não usaremos hooks de teclado.
- **O que NÃO copiar:** Hooks globais de teclado, remapeamento de teclas, injeção de entrada, ações automáticas ou clone visual da UI.
- **Decisão:** **ADOTAR** apenas como referência de UX para ensino e documentação textual de atalhos verificados.

### 2.3 Windows.UI.Composition-Win32-Samples
- **Versão / Commit:** `microsoft/Windows.UI.Composition-Win32-Samples`, `master@ee50e2ea137d` (commit em `2023-01-10`, último push em `2023-11-01`, sem tag de release).
- **Licença e atribuição:** `MIT`.
- **Suporte Windows 11 sem admin:** Sim (API `Windows.Graphics.Capture` disponível em sessão interativa com picker do usuário).
- **Superfície de privilégio e dados acessados:** Captura de janela ou monitor selecionado via `GraphicsCapturePicker`, com borda/indicador nativo do Windows 11.
- **Lock / sleep / crash:** Sessões de captura devem ser encerradas imediatamente em `WM_WTSSESSION_CHANGE` (`LOCK`/`LOGOFF`), `PBT_APMSUSPEND` ou fechamento da janela-alvo, sem auto-reseleção.
- **O que NÃO copiar:** Captura contínua/streaming, captura de monitor inteiro, persistência de frames ou qualquer tentativa de ocultar o indicador nativo.
- **Decisão:** **ADIAR** para o spike visual isolado (`PR-10`), mantido sob feature flag `visual_spike = OFF` (`ADR-004`).

### 2.4 Microsoft Learn: Screen capture
- **Versão:** Documentação oficial viva (`learn.microsoft.com/en-us/windows/apps/develop/media-authoring-processing/screen-capture`).
- **Licença:** Termos de documentação Microsoft Learn (referência normativa, não código embutido).
- **Suporte Windows 11 sem admin:** Sim, via `GraphicsCapturePicker` e `GraphicsCaptureItem`.
- **Superfície de privilégio e dados acessados:** Apenas a janela explicitamente escolhida pelo usuário; indicador nativo obrigatório no Windows 11.
- **Lock / sleep / crash:** Requer encerramento imediato da `GraphicsCaptureSession` ao perder consentimento, alvo ou sessão ativa.
- **O que NÃO copiar / não fazer:** Nunca suprimir indicador nativo, nunca assumir suporte universal (ex.: janelas protegidas/DRM retornam bloqueio), nunca contornar UAC.
- **Decisão:** **ADIAR** para `PR-10` (gate visual separado, `OFF` no MVP).

### 2.5 Microsoft Learn: GetLastInputInfo
- **Versão:** Documentação oficial viva da API Win32 `GetLastInputInfo` (`winuser.h`).
- **Licença:** API de sistema Windows (consumida via crate `windows`, `MIT OR Apache-2.0`).
- **Suporte Windows 11 sem admin:** Sim, opera exclusivamente na sessão interativa do usuário atual.
- **Superfície de privilégio e dados acessados:** Retorna apenas `dwTime` (tick de 32 bits da última entrada de teclado/mouse na sessão), **sem** conteúdo de tecla, caractere ou posição de cursor.
- **Lock / sleep / crash:** Tratar wraparound de 32 bits (`GetTickCount` ~49,7 dias), falhas de API (`false` → `SAFE_OFF` / `unobserved`) e nunca cruzar lock/sleep/pausa.
- **O que NÃO copiar / não fazer:** Não equiparar `idle` a "ausência de trabalho" (pode ser leitura), não observar outras sessões do Windows.
- **Decisão:** **ADOTAR** no adaptador `second-sight-platform` com limiar inicial configurável de `120 s`.

### 2.6 Microsoft Learn: UI Automation
- **Versão:** Documentação oficial viva (`learn.microsoft.com/en-us/windows/win32/winauto/uiauto-uiautomationoverview`).
- **Licença:** API de acessibilidade Windows.
- **Suporte Windows 11 sem admin:** Sim, porém com acesso amplo ao texto/árvore de aplicações se mal utilizada.
- **Superfície de privilégio e dados acessados:** Alto risco de exposição de conteúdo sensível caso inspecione janelas reais.
- **Lock / sleep / crash:** Não aplicável em runtime do MVP (não será habilitada em produção).
- **O que NÃO copiar / não fazer:** **Proibido** coletar árvore ou texto de aplicativos reais do usuário.
- **Decisão:** **REJEITAR** para coleta/sensor de produção; **ADIAR** apenas como apoio eventual de testes de acessibilidade em fixture sintética isolada.

### 2.7 SQLite
- **Versão / Commit:** Release upstream `3.55.0` (`2026-12-07`, `sqlite.org`); espelho GitHub `sqlite/sqlite` `master@0587294875d9` (`2026-12-24`).
- **Licença e atribuição:** **Public Domain** (o GitHub exibe `NOASSERTION` por não ser um identificador SPDX padrão para domínio público). Compatível com licença MIT.
- **Suporte Windows 11 sem admin:** Sim, embarcado em arquivo local do usuário (`%LOCALAPPDATA%\SecondSight\data\second_sight.db`) com ACL restrita.
- **Superfície de privilégio e dados acessados:** Apenas o arquivo do banco e sidecars (`-wal`, `-shm`) no diretório do usuário.
- **Lock / sleep / crash:** Modo `WAL` + `foreign_keys = ON` + `secure_delete = ON` + `busy_timeout = 5000` garantem consistência em crash; `wal_checkpoint(TRUNCATE)` e `VACUUM` reduzem resíduos lógicos (sem prometer irrecuperabilidade forense em SSD).
- **O que NÃO copiar:** Não manter fork próprio de SQLite.
- **Decisão:** **ADOTAR** via crate `rusqlite` com feature `bundled` (`ADR-002`).

### 2.8 ONNX Runtime
- **Versão / Commit:** `microsoft/onnxruntime` release `v1.32.0`, `main@4c0d36d0abab` (`2026-12-25`).
- **Licença e atribuição:** `MIT` (licenças de modelos/pesos devem ser auditadas separadamente antes de qualquer adoção).
- **Suporte Windows 11 sem admin:** Sim (execução em CPU).
- **Superfície de privilégio e dados acessados:** Inferência local opcional; sem rede se executado offline.
- **Lock / sleep / crash:** Deve ser cancelável cooperativamente e nunca bloquear encerramento de sessão.
- **O que NÃO copiar / não fazer:** Não exigir runtime, pesos grandes ou GPU no MVP de metadados.
- **Decisão:** **ADIAR** para pós-gate após benchmark e auditoria de licenças de pesos.

### 2.9 Ollama
- **Versão / Commit:** `ollama/ollama` release `v0.40.26`, `main@74d2531df978` (`2026-12-25`).
- **Licença e atribuição:** `MIT` (modelos baixados possuem licenças próprias).
- **Suporte Windows 11 sem admin:** Sim, porém roda como serviço/servidor HTTP local separado — conflita com o princípio de zero servidor/porta local no MVP.
- **Superfície de privilégio e dados acessados:** Exige processo auxiliar e gerenciamento de modelos em disco.
- **Lock / sleep / crash:** Indisponibilidade do modelo nunca pode degradar regras determinísticas.
- **O que NÃO copiar / não fazer:** Não exigir Ollama instalado nem abrir porta HTTP no MVP.
- **Decisão:** **ADIAR** para pós-gate opcional e explicitamente habilitado pelo usuário.

---

## 3. Referências da §14 Rejeitadas/Substituídas pela `ADR-001`

A [`ADR-001`](../adr/ADR-001-stack-tauri-rust-react.md) substituiu a stack inicial C# / .NET / WinUI 3 por **Tauri v2 + Rust + React/TypeScript**. Os itens abaixo permanecem registrados apenas como histórico da §14:

| Referência | Versão / Commit verificado (2026-12-25) | Licença (SPDX) | Decisão | Motivo |
|---|---|---|---|---|
| `microsoft/WindowsAppSDK` | `v2.7.2` · `main@188f36c9a145` | `MIT` | **REJEITAR** *(substituída pela `ADR-001`)* | WinUI 3 substituído por Tauri v2 + WebView2 |
| `microsoft/WindowsAppSDK-Samples` | `main@a2ad205ac9a4` (commit `2026-12-23`) | `MIT` | **REJEITAR** *(substituída pela `ADR-001`)* | Exemplos WinUI 3 não aplicáveis ao core Rust/React |
| `Microsoft Learn: Windows App SDK` | Documentação viva (não versionada em tag) | Docs Microsoft | **REJEITAR** *(substituída pela `ADR-001`)* | Documentação de distribuição do WinUI 3 substituída por Tauri v2 (`learn.microsoft.com/en-us/windows/apps/windows-app-sdk/`) |
| `FlaUI/FlaUI` | `v5.0.0` · `main@fd7cc64ab019` | `MIT` | **REJEITAR** *(substituída pela `ADR-001`)* | Testes E2E da UI usarão Vitest + Playwright em fixture |
| `CommunityToolkit/dotnet` | `v8.4.2` · `main@b135626dd54d` | `NOASSERTION` (repo multi-licença .NET) | **REJEITAR** *(substituída pela `ADR-001`)* | MVVM .NET não aplicável |
| `dotnet/efcore` | `v10.0.16` · `main@633708bd1578` (commit `2026-12-22`) | `MIT` | **REJEITAR** *(substituída pela `ADR-001`)* | Persistência usa `rusqlite` com migrações SQL simples |
| `xunit/xunit` | `v3-4.0.4` · `main@66860da79f4c` | `NOASSERTION` | **REJEITAR** *(substituída pela `ADR-001`)* | Testes Rust usam `cargo test --workspace` |

---

## 4. Comandos de verificação reproduzíveis

```powershell
$headers = @{ 'User-Agent' = 'SecondSightResearch/1.0' }
Invoke-RestMethod -Uri 'https://api.github.com/repos/ActivityWatch/activitywatch/releases/latest' -Headers $headers
Invoke-RestMethod -Uri 'https://api.github.com/repos/microsoft/PowerToys/releases/latest' -Headers $headers
Invoke-RestMethod -Uri 'https://api.github.com/repos/microsoft/onnxruntime/releases/latest' -Headers $headers
Invoke-RestMethod -Uri 'https://api.github.com/repos/ollama/ollama/releases/latest' -Headers $headers
Invoke-RestMethod -Uri 'https://api.github.com/repos/microsoft/WindowsAppSDK-Samples/commits/main' -Headers $headers
Invoke-RestMethod -Uri 'https://api.github.com/repos/dotnet/efcore/commits/main' -Headers $headers
Invoke-RestMethod -Uri 'https://www.sqlite.org/releaselog/current.html'
```
