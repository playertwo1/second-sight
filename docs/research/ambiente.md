# Inventário do Ambiente Local — Windows 11 x64 (`S00.1`)

- **Data da verificação:** 2026-12-25 (UTC)
- **Fatia:** `S00` / `PR-01a` (Checkpoint `CP0`)
- **Escopo:** Levantamento das ferramentas e versões reais disponíveis na máquina de desenvolvimento Windows 11 x64 antes de iniciar o bootstrap (`S01`).

> **Nota:** Métricas de runtime (CPU média, RAM residente em idle/sessão e latência p95 de pause) **não** são medidas nesta fatia. Elas serão coletadas no baseline de `10 min` em `S01.5` (`baseline-f0.md`) e na sessão completa de `30 min` em `S10.4` (`benchmarks-mvp.md`).

---

## 1. Sistema Operacional e Hardware

| Item | Valor medido |
|---|---|
| SO | Microsoft Windows NT `10.0.26300.0` (Windows 11 x64) |
| CPU | AMD Ryzen 5 5600X 6-Core Processor |
| RAM | `15.9 GB` |
| Disco livre `C:` | `269.5 GB` |
| Disco livre `G:` | `683.6 GB` |
| PowerShell 7 | `PowerShell 7.6.5` (`pwsh`) |

## 2. Toolchain Rust / MSVC / Windows

| Ferramenta | Versão / detalhe verificado |
|---|---|
| `rustup` | `1.29.3 (edbc831ce 2026-11-02)` |
| `rustc` | `1.101.0 (4fe83d837 2026-12-22)` |
| `cargo` | `1.101.0 (6b5fa4792 2026-12-16)` |
| Target padrão | `x86_64-pc-windows-msvc` |
| Componentes instalados | `cargo`, `clippy`, `rust-docs`, `rust-std`, `rustc`, `rustfmt` (`x86_64-pc-windows-msvc`) |
| MSVC Build Tools | VS 18 BuildTools, `VC\Tools\MSVC\14.51.36231` (linker `Hostx64\x64\link.exe`) |
| Windows SDK | `10.0.26100.0` |
| Cargo target compartilhado | `G:\t3\scratch\second-sight-target` *(definido por sessão/script via `$env:CARGO_TARGET_DIR`, não persistido globalmente no perfil de usuário/máquina)* |

## 3. Runtime Desktop e Ecossistema Frontend

| Ferramenta | Versão verificada |
|---|---|
| WebView2 Runtime | `159.0.4402.78` |
| Node.js | `v24.18.1` |
| `npm` | `12.0.2` |

## 4. Lacunas de Packaging Identificadas

| Ferramenta | Estado em 2026-12-25 | Impacto e mitigação |
|---|---|---|
| `makensis` (NSIS) | **Ausente** | Necessário apenas no empacotamento Windows (`PR-08` / `S09`). O bundler do Tauri v2 pode baixar NSIS sob demanda ou o script de packaging pode validar/instalar em etapa explícita (sem instalação silenciosa no MVP core). |
| `wix` / `candle` (WiX Toolset) | **Ausente** | Alternativa MSI opcional; não bloqueia `S00`–`S08`. |

## 5. Comandos de verificação reproduzíveis (PowerShell)

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
rustup --version; rustc --version; cargo --version
rustup component list --installed
node --version; npm --version; pwsh --version
Get-ItemProperty "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" -ErrorAction SilentlyContinue | Select-Object pv
Get-ChildItem "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Tools\MSVC" -ErrorAction SilentlyContinue | Select-Object FullName
Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\Lib" -ErrorAction SilentlyContinue | Select-Object Name
(Get-CimInstance Win32_Processor).Name
[math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 1)
Get-PSDrive C, G | Select-Object Name, @{N='FreeGB';E={[math]::Round($_.Free/1GB,1)}}
Get-Command makensis, wix, candle -ErrorAction SilentlyContinue
```

## 6. Conformidade com a Spec (§17)

- Ambiente Windows 11 x64 compatível com execução em **usuário padrão sem privilégios administrativos**.
- CPU x64 sem dependência de GPU para o core de metadados.
- `rustfmt` e `clippy` disponíveis para lint/análise estática desde `S01`.
- Nenhuma ferramenta de captura invasiva, serviço administrativo ou servidor HTTP foi instalada.
