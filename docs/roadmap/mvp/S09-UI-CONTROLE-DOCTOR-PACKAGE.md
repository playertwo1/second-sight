# S09 — UI Controle (`10–11`), Doctor, Scripts e Packaging Windows

**Estado:** Não iniciada. **Checkpoint:** `CP9`. **PR:** `PR-08`. **Índice:** [MVP](../MVP.md).

**Resultado:** Telas `10` (Privacidade) e `11` (Ajustes + Doctor), scripts operacionais PowerShell e instalador Windows 11 x64 per-user sem privilégios administrativos funcionando em instalação limpa.

**Pré-requisito:** `CP4` e `CP7` aprovados. *(Executa em paralelo com [S08](S08-UI-FLUXO-05-09.md).)*

## Subfases
- [ ] **S09.1** Implementar **Tela `10 — Privacidade`** (`10-privacidade.png` / `.gif`): faixa de garantia `0 bytes / 0 frames / 0 rede`, revogação imediata, controle segmentado de retenção (`1/7/30 dias`), preview de exportação/backup e diálogo de exclusão em cascata com aviso explícito sobre WAL/SSD (`AC17`, `AC18`, etapa `E04`).
- [ ] **S09.2** Implementar `IHealthService::doctor` no backend Rust (valida Windows 11, modo usuário, SQLite WAL/ACL, `PolicyEngine`, rede `0`, tray ativo; saída redigida sem paths sensíveis ou lista de processos — §17).
- [ ] **S09.3** Implementar **Tela `11 — Ajustes`** (`11-ajustes.png` / `.gif`): limites de desempenho/bateria, alertas silenciosos, acessibilidade, integrações Lúmen/Segundamente/Command travadas como `Desativadas`, medidores CPU/RAM e painel `Doctor` (`AC19`).
- [ ] **S09.4** Criar scripts PowerShell idempotentes (`scripts/bootstrap.ps1`, `scripts/doctor.ps1`, `scripts/run.ps1`, `scripts/package.ps1`) adaptados à stack Tauri/Rust/Node (`ADR-001`, §17).
- [ ] **S09.5** Configurar empacotamento Tauri Windows (NSIS/WiX per-user sem admin, desinstalador com opção de preservar ou remover dados, hash `SHA-256` versionado) e testar instalação, atualização e desinstalação limpa (`AC21`).
- [ ] **S09.6** Validar que todas as **11 telas base** funcionam sobre fixture real, sem feature visual fingida (`AC22`).

## Aceite (`CP9`)
- `scripts/doctor.ps1`, `cargo test --workspace`, `npm run build` e `scripts/package.ps1` com `PASS`.
- Instalador Windows instala e executa como usuário padrão (sem UAC/admin), em CPU sem GPU, abrindo em `OFF` (`AC01`, `AC21`, `AC22`).
- Revisão humana concluída sobre scripts de empacotamento e configuração de release.
