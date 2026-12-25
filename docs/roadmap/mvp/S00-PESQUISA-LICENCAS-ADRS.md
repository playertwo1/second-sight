# S00 — Pesquisa, Licenças e ADRs

**Estado:** Não iniciada. **Checkpoint:** `CP0`. **PR:** `PR-01a`. **Índice:** [MVP](../MVP.md).

**Resultado:** Todas as referências da §14 e crates centrais da stack Tauri v2/Rust/React auditadas com versão/licença pinadas, licença do projeto decidida e ADRs `002–004` fechadas.

**Pré-requisito:** nenhum. *(Executa em paralelo com [S01](S01-WORKSPACE-FIXTURE-BASELINE.md).)*

## Subfases
- [ ] **S00.1** Inventariar ambiente Windows 11 local (`rustc`, `cargo`, `node`, `npm`, WebView2 Runtime, MSVC Build Tools) e registrar versões exatas em `docs/research/ambiente.md`.
- [ ] **S00.2** Auditar referências da §14 (`ActivityWatch`, `PowerToys`, `SQLite`, `Microsoft Learn: GetLastInputInfo / Screen capture / UIA`) fixando commit/tag, licença e o que NÃO copiar em `docs/research/referencias-spec.md`.
- [ ] **S00.3** Auditar dependências centrais da `ADR-001` (`tauri` v2, `tauri-plugin-single-instance`, `windows` crate, `rusqlite` bundled, `react`, `tailwindcss`, `vite`, `vitest`) conferindo licenças, superfície de privilégio e capabilities mínimas em `docs/research/stack-tauri-rust.md`.
- [ ] **S00.4** Decidir e registrar com o proprietário a licença definitiva do projeto (`LICENSE`) antes de iniciar distribuição.
- [ ] **S00.5** Fechar e aprovar [`ADR-002`](../../adr/ADR-002-sqlite-wal-retencao.md) (SQLite WAL/retenção), [`ADR-003`](../../adr/ADR-003-consentimento-fail-closed.md) (máquina de estados/fail-closed) e [`ADR-004`](../../adr/ADR-004-spike-visual-isolado.md) (isolamento do spike visual).

## Aceite (`CP0`)
- 100% dos itens em `docs/research/README.md` com decisão explícita (`ADOTAR`, `REJEITAR` ou `ADIAR`), versão exata e licença verificada.
- `ADR-001` a `ADR-004` em estado **Aprovada** (com `ADR-004` mantendo `visual_spike = OFF`).
- Nenhuma dependência com licença incompatível ou permissão administrativa/shell irrestrito aprovada.
- Nenhuma alteração em `docs/SPEC.md` nem em `docs/referencias/`.
