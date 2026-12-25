# S02 — Core: Consentimento e PolicyEngine Fail-Closed

**Estado:** Concluída (`CP2` = `PASS` em auditoria v3 em 25/12/2026; revisão humana pendente conforme `AGENTS.md`). **Checkpoint:** `CP2`. **PR:** `PR-02a`. **Índice:** [MVP](../MVP.md).

**Resultado:** Domínio completo, `ConsentManager`, `PolicyEngine` fail-closed e contratos de erro discriminados implementados e provados em `second-sight-core`.

**Pré-requisito:** `CP0` e `CP1` aprovados.

## Subfases
- [x] **S02.1** Congelar tipos de domínio, traits (`ConsentService`, `PolicyEngine`, `ActivitySource`, `Intervalizer`, etc.) e enum de erros discriminados (`CONSENT_REQUIRED`, `SESSION_EXPIRED`, `DENIED_SCOPE`, `LOCKED`, `POLICY_UNAVAILABLE`, etc. — §10) em `second-sight-core`.
- [x] **S02.2** Implementar máquina de estados determinística `OFF → CONSENT_PENDING → ACTIVE_METADATA ⇄ PAUSED → STOPPING → OFF` e transição obrigatória para `SAFE_OFF` em erro/falha (`ADR-003`, `AC01`, `AC03`, `AC20`).
- [x] **S02.3** Implementar `PolicyEngine::can_observe` com `default deny`, expiração por relógio monotônico, chaves opacas (`app_id` derivado de `app_key`) e reautorização obrigatória em mudança de escopo (`AC02`, `AC03`).
- [x] **S02.4** Implementar lista fixa de exclusões rígidas (`hard_deny`: navegadores, e-mail, mensageria, gerenciadores de senha, bancos, VPN, RDP, terminais sensíveis, admin) que bloqueia mesmo se tentado na allowlist (`AC28`).
- [x] **S02.5** Garantir idempotência com `request_id` + mutex em `RequestSession`, `Confirm`, `Pause`, `Stop` e `Resume` (proibindo `Resume` após `LOCKED`/`SAFE_OFF`).
- [x] **S02.6** Escrever suíte de testes unitários cobrindo as transições válidas/inválidas mapeadas, política corrompida, expiração, replay/idempotência e tentativas de burlar `hard_deny` / `KnownSafeCatalog`.

## Aceite (`CP2`)
- `cargo test -p second-sight-core` com `PASS` em 100% dos cenários de transição, corrupção de política e `AC01`, `AC02`, `AC03`, `AC20`, `AC28`.
- `S03` e `S04` desbloqueadas em paralelo a partir dos traits congelados.
- Nenhum acesso direto a rede, filesystem irrestrito ou APIs de captura visual dentro de `second-sight-core`.

## Evidências (`CP2` — aprovado na auditoria v3 `claude-opus-5-6` high)
- Commits integrados: `a5b1da9` (implementação inicial S02), `66014e4` (`B1–B4` + obs `1–8`), `b0e7e10` (`B2-R`/`B3-R` — veredito **`APROVADO`** com sonda de 7 regressões + fuzzing 4.000×60 + 520 variantes de bypass).
- `PolicyConfig::allowed_app_ids()` ajustado pós-auditoria para filtrar por `classify_app(raw) == AppClassification::KnownSafe` (obs 1 da v3).
- Nota de governança (`AGENTS.md`): revisão humana explícita sobre `PolicyEngine`, `KnownSafeCatalog` (incluindo IDEs com terminal integrado e fixtures de teste) e `ConsentManager` registrada como pendente para aprovação do proprietário.
- Catálogo positivo + blocklist (`SPEC.md` §3.1, `ADR-003` item 4): `HardDenyList` ampliada com prefixos inequívocos e `KnownSafeCatalog` (`classify_app`: classificação incerta = bloqueado por padrão). `terminal_fixture` mantido permitido; shells genéricos bloqueados.
- Replay idempotente: `pause` e `stop` revalidam estado vigente e `stop` em `ConsentPending` valida `preview_id` (ou `Uuid::nil()`).
- Módulos em `second-sight-core/src/`: `error.rs`, `sha256.rs`, `domain.rs`, `policy.rs`, `consent.rs`, `traits.rs`, `lib.rs` (`RunId` preservado) e `tests/s02_core.rs`.
- `serde_json` movido para `[dev-dependencies]`; `cargo check --locked -p second-sight-core --all-targets` incluído no CI Windows.
- `cargo fmt --all -- --check`, `cargo check --locked -p second-sight-core --all-targets`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` → `PASS` (65 testes: `second-sight-core` 4 unit + 28 integração, `second-sight-platform` 19, `synthetic-fixture` 14).
