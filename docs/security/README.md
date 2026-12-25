# Segurança, Privacidade e Modelo de Ameaças

Consolidado operacional das §§3, 5, 11 e 12 de [`docs/SPEC.md`](../SPEC.md), adaptado à arquitetura **Tauri v2 + Rust + React/TypeScript** ([`ADR-001`](../adr/ADR-001-stack-tauri-rust-react.md)).

> Esta documentação é especificação de engenharia e controles verificáveis, não parecer jurídico.

---

## 1. Fronteiras de confiança (Trust Boundaries)

```text
[Frontend React / WebView2]  --(IPC tipado tauri::command, sem HTTP)-->  [PolicyEngine + ConsentManager (Rust)]
                                                                                  |
                                            +-------------------------------------+-------------------------------------+
                                            |                                                                           |
                                 [second-sight-platform]                                                    [second-sight-storage]
                              (APIs Win32 mínimas; sem texto)                                            (SQLite WAL; ACL usuário)
```

1. **WebView2 não é confiável para decisão de política:** todo comando IPC passa por validação de sessão, escopo, modo e estado do sistema no `PolicyEngine` em Rust.
2. **Sem portas locais nem rede padrão:** nenhuma API HTTP/WebSocket local; `Content-Security-Policy` estrita bloqueando requisições externas; zero telemetria.
3. **Capacidades mínimas Tauri v2:** proibido habilitar plugins genéricos de shell, execução de processos ou acesso irrestrito ao filesystem.

---

## 2. Matriz de riscos e testes obrigatórios (§12)

| # | Risco | Controle obrigatório | Verificação automatizada (`tests/privacy/`) |
|---|---|---|---|
| 1 | Observação sem consentimento | `default deny`, estado inicial `OFF`, timer de expiração, indicador persistente | Teste de boot `OFF`, expiração e erro de indicador → `SAFE_OFF` |
| 2 | Escopo indevido | Allowlist explícita + hard blocklist (navegador, e-mail, banco, mensageria, terminal sensível, VPN, RDP, admin) | Teste com app fixture bloqueado inclusive se tentado na allowlist (`AC28`) |
| 3 | Exfiltração de dados | Rede externa desativada; exportação somente após preview + SHA-256 + confirmação | Verificação de tráfego zero in/out durante sessão e revisão (`AC19`) |
| 4 | Injeção de prompt | Dados tratados estritamente como dados; zero tool calls; schema JSON rígido | Suite `AC27` com payloads maliciosos em tarefas/fixture |
| 5 | Elevação de privilégio | Processo de usuário padrão; nunca solicitar UAC nem acessar desktop protegido | Teste de falha de acesso retornando `SAFE_OFF` sem elevação (`AC20`) |
| 6 | Persistência proibida | Schema sem colunas de conteúdo; sem logs de payload; sem crash dumps com contexto | **Teste canário:** strings-canário em títulos, URLs e campos de senha do app sintético → 0 ocorrências em DB, WAL, SHM, logs, cache, backup e exports (`AC07`, `AC08`) |
| 7 | Identidade de app bloqueado | Descarte antes da persistência; registro apenas de `unobserved` (`app_id = NULL`) | Inspeção de `activity_intervals`, `session_aggregates` e `privacy_audit` (`AC02`) |
| 8 | Manipulação de política | Validação na fonte, arquivo protegido, corrupção → `SAFE_OFF` | Teste com config corrompida/adulterada (`AC20`) |
| 9 | Abuso corporativo | Produto individual; sem ranking, agente remoto ou exportação multiusuário | Revisão de schema e contratos IPC |
| 10 | Script/automação perigosa | Sem executor; planos MD revisáveis; zero injeção de teclado/mouse | Auditoria estática garantindo ausência de `Command::new` / `SendInput` no core (`AC15`) |
| 11 | Acesso indevido ao banco | ACL do diretório do usuário; sem segredos em texto claro | Verificação de permissões de pasta na inicialização (`Doctor`) |
| 12 | Falha de deleção/backup | Exclusão transacional em cascata + `wal_checkpoint(TRUNCATE)`; limites SSD documentados | Teste de exclusão + relatório pós-deleção + integridade SQLite (`AC17`, `AC18`) |
| 13 | Dependência maliciosa | `Cargo.lock` e `package-lock.json` pinados; `cargo audit`, `npm audit`, SBOM, secret scan | Checks de CI Windows bloqueantes |
| 14 | Sobrecarga de sistema | Orçamento CPU/RAM, backpressure e pausa configurável em bateria/carga alta | Teste de carga 30 dias sintéticos + telemetria local de recursos (`AC24`) |

---

## 3. Regra de dados do piloto

- Utilizar exclusivamente **fixtures sintéticas** em testes automatizados e CI.
- No piloto pessoal, nunca autorizar navegadores, bancos, dados de clientes, conversas de terceiros ou documentos confidenciais.
- Qualquer vazamento de string-canário ou identidade bloqueada em qualquer artefato em disco é **falha P0 bloqueante**.
