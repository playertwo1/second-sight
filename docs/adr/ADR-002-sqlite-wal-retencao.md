# ADR-002: Persistência local SQLite (WAL), retenção e exclusão

- **Estado:** Proposta (a validar e congelar em `PR-01` / `PR-03`)
- **Referência:** [`docs/SPEC.md`](../SPEC.md) §§3.2, 9 e 12

## Decisão proposta

1. Utilizar **SQLite** embarcado via crate `rusqlite` (com `bundled` e versão pinada no `Cargo.lock`) em diretório local de dados do usuário (`%LOCALAPPDATA%\SecondSight\data\second_sight.db`) protegido por ACL restrita ao usuário corrente.
2. Habilitar em toda conexão:
   - `PRAGMA journal_mode = WAL;`
   - `PRAGMA foreign_keys = ON;`
   - `PRAGMA secure_delete = ON;`
   - `PRAGMA busy_timeout = 5000;`
3. Implementar as **18 tabelas e invariantes da §9** via migrações SQL versionadas e transacionais, sem nenhuma coluna ou tabela destinada a screenshots, títulos de janela, URLs, caminhos de arquivo, clipboard ou teclas.
4. **Retenção padrão:**
   - Agregados por sessão/app: `30 dias` (opções: `1`, `7`, `30 dias` ou `apagar ao encerrar`).
   - Intervalos mínimos: `7 dias` (reduzível; identidades bloqueadas nunca são gravadas).
   - Sugestões confirmadas e notas voluntárias: duração escolhida pelo usuário, com exclusão independente.
5. **Exclusão e limpeza:**
   - Exclusão por sessão ou período remove transacionalmente intervalos, agregados, transições e evidências relacionadas (em cascata), executa `PRAGMA wal_checkpoint(TRUNCATE)` e `VACUUM` quando apropriado.
   - A UI e a documentação explicitam que `secure_delete`/`VACUUM` mitigam resíduos lógicos no arquivo SQLite/WAL, mas **não prometem irrecuperabilidade forense** em mídia SSD nem alteram backups externos antigos.
6. **Backup opt-in:** exporta apenas banco/agregados sem chaves, sem conteúdo sensível e com aviso explícito sobre cópias anteriores.
