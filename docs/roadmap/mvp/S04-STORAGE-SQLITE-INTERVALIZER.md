# S04 — Storage SQLite WAL, Intervalizer e Retenção

**Estado:** **Concluída (`PASS` — auditoria `claude-opus-5-6` `high` v5 em `629d9ab`, 0 bloqueadores).** **Checkpoint:** `CP4`. **PR:** `PR-03`. **Índice:** [MVP](../MVP.md).

**Resultado:** Banco SQLite local (18 tabelas §9) em WAL com ACL do usuário, `Intervalizer` sem sobreposição, política de retenção, exclusão transacional em cascata e backup/restore opt-in.

**Pré-requisito:** `CP1` aprovado e traits de domínio congelados em `S02.1`. *(Executa em paralelo com [S03](S03-PLATFORM-WINDOWS-TRAY.md).)*

## Subfases
- [x] **S04.1** Implementar abertura de SQLite (`rusqlite` bundled) em `%LOCALAPPDATA%\SecondSight\data\` com ACL restrita ao usuário (verificada via DACL Win32 `D:P` `SY` + SID corrente) e `PRAGMA journal_mode=WAL; foreign_keys=ON; secure_delete=ON; busy_timeout=5000;` (`ADR-002`).
- [x] **S04.2** Criar migrações SQL versionadas para todas as **18 tabelas e índices da §9** (`app_profiles`, `consent_records`, `consent_apps`, `sessions`, `activity_intervals`, `session_aggregates`, `transition_pairs`, `rule_versions`, `opportunities`, `opportunity_evidence`, `shortcuts`, `user_tasks`, `feedback`, `trials`, `plans`, `exports`, `settings`, `privacy_audit`), com verificação estrita de colunas e triggers em `open` e `restore_from`.
- [x] **S04.3** Implementar `Intervalizer` com relógio monotônico, debounce inicial `1 s`, fusão de intervalos contíguos do mesmo app/estado, garantia de não sobreposição (`end > start`), lacunas `unobserved` (`app_id = NULL`) e recuperação de crash até o último heartbeat válido (`AC09`).
- [x] **S04.4** Implementar reconstrução de `session_aggregates` e `transition_pairs` (apenas adjacências válidas sem atravessar idle/lock/bloqueio).
- [x] **S04.5** Implementar job de retenção (`1/7/30 dias` ou apagar ao encerrar, preservando sugestões `confirmed`, `trial`/`measured` e notas voluntárias), exclusão transacional em cascata por sessão/app/período + `PRAGMA wal_checkpoint(TRUNCATE)` verificado antes e após `VACUUM` e backup/restore local opt-in com timeout e verificação estrita (`AC17`, `AC18`, etapa `E04`).
- [x] **S04.6** Escrever testes de integração (`21/21 PASS` em `s04_storage`): migração do zero e upgrade, crash/restart, storage cheio/read-only, integridade pós-exclusão, defesa própria e scan binário de zero strings proibidas em `.db`, `-wal` e `-shm` com banco aberto (`AC07`, `AC08`).

## Aceite (`CP4`)
- `cargo test -p second-sight-storage` com `PASS` em migrações, `Intervalizer`, cascata, retenção, backup/restore e `AC07`, `AC08`, `AC09`, `AC17`, `AC18`.
- Schema verificado sem nenhuma tabela ou coluna de screenshot, frame, texto de tela, título, URL, teclado ou clipboard.
- Revisão humana concluída sobre migrações SQLite, exclusão e retenção.
