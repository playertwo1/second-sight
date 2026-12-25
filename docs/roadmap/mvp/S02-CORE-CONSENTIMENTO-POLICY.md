# S02 — Core: Consentimento e PolicyEngine Fail-Closed

**Estado:** Em auditoria `CP2` (Onda 1A). **Checkpoint:** `CP2`. **PR:** `PR-02a`. **Índice:** [MVP](../MVP.md).

**Resultado:** Domínio completo, `ConsentManager`, `PolicyEngine` fail-closed e contratos de erro discriminados implementados e provados em `second-sight-core`.

**Pré-requisito:** `CP0` e `CP1` aprovados.

## Subfases
- [x] **S02.1** Congelar tipos de domínio, traits (`ConsentService`, `PolicyEngine`, `ActivitySource`, `Intervalizer`, etc.) e enum de erros discriminados (`CONSENT_REQUIRED`, `SESSION_EXPIRED`, `DENIED_SCOPE`, `LOCKED`, `POLICY_UNAVAILABLE`, etc. — §10) em `second-sight-core`.
- [x] **S02.2** Implementar máquina de estados determinística `OFF → CONSENT_PENDING → ACTIVE_METADATA ⇄ PAUSED → STOPPING → OFF` e transição obrigatória para `SAFE_OFF` em erro/falha (`ADR-003`, `AC01`, `AC03`, `AC20`).
- [x] **S02.3** Implementar `PolicyEngine::can_observe` com `default deny`, expiração por relógio monotônico, chaves opacas (`app_id` derivado de `app_key`) e reautorização obrigatória em mudança de escopo (`AC02`, `AC03`).
- [x] **S02.4** Implementar lista fixa de exclusões rígidas (`hard_deny`: navegadores, e-mail, mensageria, gerenciadores de senha, bancos, VPN, RDP, terminais sensíveis, admin) que bloqueia mesmo se tentado na allowlist (`AC28`).
- [x] **S02.5** Garantir idempotência com `request_id` + mutex em `RequestSession`, `Confirm`, `Pause`, `Stop` e `Resume` (proibindo `Resume` após `LOCKED`/`SAFE_OFF`).
- [x] **S02.6** Escrever suíte de testes unitários cobrindo 100% das transições válidas/inválidas, política corrompida, expiração e tentativa de burlar `hard_deny`.

## Aceite (`CP2`)
- `cargo test -p second-sight-core` com `PASS` em 100% dos cenários de transição, corrupção de política e `AC01`, `AC02`, `AC03`, `AC20`, `AC28`.
- `S03` e `S04` desbloqueadas em paralelo a partir dos traits congelados.
- Nenhum acesso direto a rede, filesystem irrestrito ou APIs de captura visual dentro de `second-sight-core`.

## Evidências (`CP2` — aguardando reauditoria v2 `claude-opus-5-6` high)
- Commits integrados: `a5b1da9` (implementação inicial S02) e `66014e4` (correções `B1–B4` + observações `1–8` pós-auditoria v1).
- Decisão fail-closed sobre shells genéricos (`SPEC.md` §3.1): `powershell`, `pwsh`, `cmd`, `wsl`, `bash`, `git-bash`, `wt`, `windowsterminal`, `conhost`, `docker`, etc. bloqueados por padrão na `HardDenyList`; `terminal_fixture` mantido permitido.
- Módulos em `second-sight-core/src/`: `error.rs`, `sha256.rs`, `domain.rs`, `policy.rs`, `consent.rs`, `traits.rs`, `lib.rs` (`RunId` preservado) e `tests/s02_core.rs`.
- `serde_json` movido para `[dev-dependencies]`; `cargo check --locked -p second-sight-core --all-targets` incluído no CI Windows.
- `cargo fmt --all -- --check`, `cargo check --locked -p second-sight-core --all-targets`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` → `PASS` (62 testes: `second-sight-core` 4 unit + 25 integração, `second-sight-platform` 19, `synthetic-fixture` 14).
