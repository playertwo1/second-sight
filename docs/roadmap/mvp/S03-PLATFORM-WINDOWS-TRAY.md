# S03 — Platform Windows e System Tray

**Estado:** Em andamento. **Checkpoint:** `CP3`. **PR:** `PR-02b`. **Índice:** [MVP](../MVP.md).

**Resultado:** Sensor de metadados mínimos no Windows 11, corte automático em lock/sleep/logoff/crash, single-instance por usuário e indicador persistente na bandeja (`System Tray`) com pausa `p95 ≤ 1 s`.

**Pré-requisito:** `CP2` aprovado. *(Executa em paralelo com [S04](S04-STORAGE-SQLITE-INTERVALIZER.md).)*

## Subfases
- [ ] **S03.1** Implementar adaptador de foreground app normalizado em `second-sight-platform` via crate `windows`, descartando identidade de apps bloqueados antes de sair do adaptador (sem ler título, caminho, URL ou linha de comando — `AC02`, `AC07`).
- [ ] **S03.2** Implementar detector de idle via `GetLastInputInfo` (limiar inicial `120 s` configurável, tratando wraparound `u32` de tick count — §5).
- [ ] **S03.3** Conectar eventos de sessão Windows (`WM_WTSSESSION_CHANGE`: lock/logoff/switch user; `WM_POWERBROADCAST`: sleep/suspend) disparando corte imediato para `OFF`/`SAFE_OFF` sem retomada automática (`AC05`).
- [ ] **S03.4** Integrar `tauri-plugin-single-instance` e System Tray nativo (`Ativo` / `Pausado` / `Desligado`, tempo restante, `Abrir`, `Pausar agora`, `Encerrar`, `Sair`) com corte fail-closed para `SAFE_OFF` se o tray falhar (`AC06`, etapa `E02`).
- [ ] **S03.5** Expor comandos IPC finos (`tauri::command`) para sessão/consentimento/tray em `src-tauri/src/`, todos obrigatoriamente roteados pelo `PolicyEngine`.
- [ ] **S03.6** Testar latência de `Pause`/`Stop` (meta `p95 ≤ 1 s` com `0` eventos pós-transição) e comportamento em falha de API/UAC sem elevar privilégios (`AC04`, `AC20`).

## Aceite (`CP3`)
- Testes de integração Windows comprovam `AC04`, `AC05`, `AC06` e `AC20` sobre o app fixture sintético.
- Medição registrada de `Pause`/`Stop`: `p95 ≤ 1 s` e `0` eventos gravados após a transição.
- `0` ocorrências de leitura de título de janela, URL, caminho de arquivo, tecla ou clipboard no código de `second-sight-platform`.
- Revisão humana concluída sobre sensores de plataforma e comandos IPC antes de integrar.
