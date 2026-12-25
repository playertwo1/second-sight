# ROADMAP — Second Sight

**Stack confirmada:** Windows 11 x64 · Tauri v2 + Rust (core local sem HTTP) + React/TypeScript/Tailwind CSS ([ADR-001](docs/adr/ADR-001-stack-tauri-rust-react.md)).  
**Base normativa:** [`docs/SPEC.md`](docs/SPEC.md) · **Design aprovado:** [`design.md`](design.md) (**Obsidian Mica**) · **Galeria:** [`docs/design/v2/README.md`](docs/design/v2/README.md).

> **Como ler este roadmap:** para trabalhar numa fatia, leia **apenas o índice da etapa** e o **arquivo da fatia atual** — não carregue o plano inteiro.

## Etapas do projeto

| Etapa | Escopo | Fatias / Checkpoints | Estado | Índice |
|---|---|---|---|---|
| **MVP 1.0 (Metadados)** | F0 a F4 (`PR-01` a `PR-09`) — treinador local sem visão/nuvem | `S00`–`S10` (`CP0`–`CP10`) | **Automatizados `PASS` (`CP0`–`CP10`) · Piloto 7d `PENDING_HUMAN_PILOT`** | [docs/roadmap/MVP.md](docs/roadmap/MVP.md) |
| **Spike Visual (Gate)** | `PR-10` — captura one-shot só em fixture, feature flag `OFF` | `S11` (`CP11`) | **Bloqueada (aguarda piloto 7d + aprovação humana)** | [docs/roadmap/mvp/S11-SPIKE-VISUAL.md](docs/roadmap/mvp/S11-SPIKE-VISUAL.md) |
| **Pós-MVP** | Perfis, IA local opcional (Ollama/`ort`), Lúmen/Segundamente/Command | Fora desta etapa | Condicional a `CP10` | [`docs/SPEC.md` §§2, 11, 13](docs/SPEC.md) |

---

## Mapa rápido de fatias e ondas paralelas (`S00`–`S11`)

```mermaid
flowchart LR
  S00["S00 · Pesquisa/ADRs<br/>CP0"] --> S02["S02 · Core/Policy<br/>CP2"]
  S01["S01 · Workspace/Fixture<br/>CP1"] --> S02
  S01 --> S04["S04 · SQLite/Intervalizer<br/>CP4"]
  S02 --> S03["S03 · Platform/Tray<br/>CP3"]
  S02 --> S04
  S03 --> S05["S05 · Regras R01/R02<br/>CP5"]
  S04 --> S05
  S04 --> S06["S06 · Atalhos/Ensaios/Export<br/>CP6"]
  S03 --> S07["S07 · UI 01–04 + Tray<br/>CP7"]
  S04 --> S07
  S05 --> S08["S08 · UI 05–09<br/>CP8"]
  S06 --> S08
  S07 --> S08
  S04 --> S09["S09 · UI 10–11/Doctor/Pkg<br/>CP9"]
  S07 --> S09
  S08 --> S10["S10 · QA/Canário/Piloto<br/>CP10"]
  S09 --> S10
  S10 -. "Aprovação humana" .-> S11["S11 · Spike Visual 12<br/>CP11"]
```

| Onda | Fatias em paralelo | Trava de entrada | Saída |
|---|---|---|---|
| **Onda 0** | [S00](docs/roadmap/mvp/S00-PESQUISA-LICENCAS-ADRS.md) + [S01](docs/roadmap/mvp/S01-WORKSPACE-FIXTURE-BASELINE.md) | Nenhuma | `CP0` + `CP1` |
| **Onda 1** | [S02](docs/roadmap/mvp/S02-CORE-CONSENTIMENTO-POLICY.md) → [S03](docs/roadmap/mvp/S03-PLATFORM-WINDOWS-TRAY.md) ∥ [S04](docs/roadmap/mvp/S04-STORAGE-SQLITE-INTERVALIZER.md) | `CP0` + `CP1` | `CP2` + `CP3` + `CP4` |
| **Onda 2** | [S05](docs/roadmap/mvp/S05-REGRAS-EVIDENCIAS.md) ∥ [S06](docs/roadmap/mvp/S06-ATALHOS-ENSAIOS-EXPORT.md) ∥ [S07](docs/roadmap/mvp/S07-UI-BASE-01-04.md) | `CP3` + `CP4` | `CP5` + `CP6` + `CP7` |
| **Onda 3** | [S08](docs/roadmap/mvp/S08-UI-FLUXO-05-09.md) ∥ [S09](docs/roadmap/mvp/S09-UI-CONTROLE-DOCTOR-PACKAGE.md) | `CP5` + `CP6` + `CP7` | `CP8` + `CP9` |
| **Onda 4** | [S10](docs/roadmap/mvp/S10-QA-SEGURANCA-PILOTO.md) | `CP8` + `CP9` | `CP10` (MVP 1.0 pronto) |
| **Onda 5** | [S11](docs/roadmap/mvp/S11-SPIKE-VISUAL.md) *(opcional)* | `CP10` + aprovação humana | `CP11` (flag segue `OFF`) |
