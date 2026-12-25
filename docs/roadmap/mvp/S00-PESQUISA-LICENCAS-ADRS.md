# S00 — Pesquisa, Licenças e ADRs

**Estado:** Concluída (`CP0` = `PASS` em 25/12/2026). **Checkpoint:** `CP0`. **PR:** `PR-01a`. **Índice:** [MVP](../MVP.md).

**Resultado:** Todas as referências da §14 e crates centrais da stack Tauri v2/Rust/React auditadas com versão/licença pinadas, licença do projeto decidida e ADRs `002–004` fechadas.

**Pré-requisito:** nenhum. *(Executa em paralelo com [S01](S01-WORKSPACE-FIXTURE-BASELINE.md).)*

## Subfases
- [x] **S00.1** Inventariar ambiente Windows 11 local (`rustc 1.101.0`, `cargo 1.101.0`, `node v24.18.1`, `npm 12.0.2`, WebView2 `159.0.4402.78`, MSVC `14.51.36231`, WinSDK `10.0.26100.0`) e registrar versões exatas em `docs/research/ambiente.md`.
- [x] **S00.2** Auditar referências da §14 (`ActivityWatch`, `PowerToys`, `SQLite`, `Microsoft Learn: GetLastInputInfo / Screen capture / UIA`, `ONNX Runtime`, `Ollama`) fixando commit/tag, licença e o que NÃO copiar em `docs/research/referencias-spec.md`.
- [x] **S00.3** Auditar dependências centrais da `ADR-001` (`tauri` v2, `tauri-plugin-single-instance`, `windows` crate, `rusqlite` bundled, `react`, `tailwindcss`, `vite`, `vitest`, `playwright`) conferindo licenças, superfície de privilégio e capabilities mínimas em `docs/research/stack-tauri-rust.md`.
- [x] **S00.4** Decidir e registrar com o proprietário a licença definitiva do projeto (`LICENSE` — **MIT**, 2026).
- [x] **S00.5** Fechar e aprovar [`ADR-002`](../../adr/ADR-002-sqlite-wal-retencao.md) (SQLite WAL/retenção), [`ADR-003`](../../adr/ADR-003-consentimento-fail-closed.md) (máquina de estados/fail-closed) e [`ADR-004`](../../adr/ADR-004-spike-visual-isolado.md) (isolamento do spike visual, `visual_spike = OFF`).

## Evidências (`CP0`)
- Commit integrado: `f1eac12` (`docs(s00): auditar referencias, stack ADR-001, licenca MIT e aprovar ADRs 002-004`).
- Integridade normativa: `git diff 17d84a5 -- docs/SPEC.md docs/referencias/` → vazio (`PASS`).
- Arquivos auditados: `LICENSE`, `docs/research/{README,ambiente,referencias-spec,stack-tauri-rust}.md`, `docs/adr/{README,ADR-002,ADR-003,ADR-004}.md`.
- Correção pós-auditoria `claude-opus-5-6` (`high`): cobertura integral `16/16` de `docs/SPEC.md` §14 (adicionada `Microsoft Learn: Windows App SDK`), commit/licença verificados para `WindowsAppSDK-Samples@a2ad205ac9a4` (`MIT`) e `dotnet/efcore@633708bd1578` (`MIT`), data de commit corrigida em `Windows.UI.Composition-Win32-Samples@ee50e2ea137d` (`2023-01-10`), alinhamento de fatias (`S04`/`S10` e `S07–S09`) e durações (`10 min` em `S01.5` / `30 min` em `S10.4`), nota sobre dependências transitivas `MPL-2.0` (`Cargo.lock`/`package-lock.json` em `S01` e SBOM em `S10`), remoção do hostname em `ambiente.md`, e registro da aprovação do proprietário (MIT + ADRs `002–004` com `visual_spike = OFF`) em 24/12/2026 (horário local) / 25/12/2026 (UTC).

## Aceite (`CP0`)
- 100% dos itens em `docs/research/README.md` com decisão explícita (`ADOTAR`, `REJEITAR` ou `ADIAR`), versão exata e licença verificada.
- `ADR-001` a `ADR-004` em estado **Aprovada** (com `ADR-004` mantendo `visual_spike = OFF`).
- Nenhuma dependência com licença incompatível ou permissão administrativa/shell irrestrito aprovada.
- Nenhuma alteração em `docs/SPEC.md` nem em `docs/referencias/`.
