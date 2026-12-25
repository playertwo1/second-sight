# ADR-003: Máquina de estados de consentimento e `PolicyEngine` fail-closed

- **Estado:** Aprovada pelo proprietário (25/12/2026)
- **Referência:** [`docs/SPEC.md`](../SPEC.md) §§3, 5, 10 e 12
- **Consistência:** Alinhada à [`ADR-001`](ADR-001-stack-tauri-rust-react.md) (`second-sight-core` + `second-sight-platform` via `windows 0.101.0`, licença MIT/Apache-2.0) e ao [`LICENSE`](../../LICENSE) MIT do projeto.

## Decisão aprovada

1. Centralizar toda a autoridade de autorização no crate Rust `second-sight-core` (`ConsentManager` + `PolicyEngine`). O frontend React **nunca** decide se a coleta está permitida e **nunca** chama APIs de plataforma diretamente.
2. **Máquina de estados determinística:**
   - Estados de sessão: `OFF`, `CONSENT_PENDING`, `ACTIVE_METADATA`, `PAUSED`, `STOPPING`, `SAFE_OFF`.
   - Estado inicial ao abrir ou reiniciar após crash: sempre `OFF`.
   - Qualquer falha de política, corrupção de configuração, erro de API do sistema, ausência do indicador de tray ou expiração do timer transita imediatamente para `SAFE_OFF` / `OFF`.
3. **Eventos de sistema operacional (`second-sight-platform`):**
   - `WTS_SESSION_LOCK`, `WTS_SESSION_LOGOFF`, troca de usuário e `PBT_APMSUSPEND` encerram/pausam sensores e jobs imediatamente e **jamais** retomam automaticamente no retorno.
4. **Exclusões rígidas (hard deny):**
   - Navegadores, clientes de e-mail, mensageria, gerenciadores de senha, aplicativos bancários/financeiros, terminais com segredos, VPN/corporativos, RDP e ferramentas administrativas são bloqueados por política fixa **mesmo se o usuário tentar inseri-los na allowlist** (`AC28`).
   - Classificação incerta = **bloqueado** (`default deny`), gerando apenas intervalo anônimo (`unobserved`, `app_id = NULL`).
5. **Identidade opaca:** apps permitidos são representados por `app_id` (UUID) derivado de `app_key` normalizada, sem caminho completo nem título de janela.
