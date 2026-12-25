# S09 — UI Controle (`10–11`), Doctor, Scripts e Packaging Windows

**Estado:** **Concluída (`PASS` — auditoria `claude-opus-5-6` `high` v5 em `e289414`, 0 bloqueadores).** **Checkpoint:** `CP9`. **PR:** `PR-08`. **Índice:** [MVP](../MVP.md).

**Resultado:** Telas `10` (Privacidade) e `11` (Ajustes + Doctor), scripts operacionais PowerShell e instalador Windows 11 x64 per-user sem privilégios administrativos funcionando em instalação limpa.

**Pré-requisito:** `CP4` e `CP7` aprovados. *(Executa em paralelo com [S08](S08-UI-FLUXO-05-09.md).)*

## Subfases
- [x] **S09.1** Implementar **Tela `10 — Privacidade`** (`10-privacidade.png` / `.gif`): faixa de garantia `0 bytes / 0 frames / 0 rede`, revogação imediata, controle segmentado de retenção (`Ao encerrar / 1 / 7 / 30 dias`, padrão 30d com aplicação automática na abertura), backup/restore com confirmação e diálogo de exclusão em cascata com seletor de sessões armazenadas e aviso WAL/SSD (`AC17`, `AC18`, etapa `E04`).
- [x] **S09.2** Implementar `IHealthService::doctor` no backend Rust (checks Win32 reais: `RtlGetVersion` build `>= 22000`, `TokenElevation` sem admin, SQLite WAL/ACL em disco + `integrity_check`, `PolicyEngine`, rede `0`, tray/listener ativos; saída estritamente redigida — §17).
- [x] **S09.3** Implementar **Tela `11 — Ajustes`** (`11-ajustes.png` / `.gif`): limites de desempenho/bateria persistidos, alertas silenciosos, acessibilidade (`reduced_motion`/`high_contrast` aplicados na raiz do DOM), integrações Lúmen/Segundamente/Command travadas como `Desativadas` e painel `Doctor` (`AC19`).
- [x] **S09.4** Criar scripts PowerShell idempotentes (`scripts/bootstrap.ps1`, `scripts/doctor.ps1`, `scripts/run.ps1`, `scripts/package.ps1` com `tauri/custom-protocol` e filtro por versão NSIS) adaptados à stack Tauri/Rust/Node (`ADR-001`, §17).
- [x] **S09.5** Configurar empacotamento Tauri Windows (`bundle.windows.nsis.installMode = "currentUser"`, sem UAC/admin, manifesto `.sha256` versionado) e validar geração do instalador NSIS + abertura com frontend embutido (`AC21`).
- [x] **S09.6** Validar que todas as **11 telas base** funcionam sobre fixture real, sem feature visual fingida (`AC22`).

## Aceite (`CP9`)
- `scripts/doctor.ps1`, `cargo test --workspace`, `npm run build` e `scripts/package.ps1` com `PASS`.
- Instalador Windows instala e executa como usuário padrão (sem UAC/admin), em CPU sem GPU, abrindo em `OFF` (`AC01`, `AC21`, `AC22`).
- Revisão humana concluída sobre scripts de empacotamento e configuração de release.
