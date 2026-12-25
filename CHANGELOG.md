# Changelog

Todas as mudanças relevantes deste projeto serão documentadas neste arquivo. O formato segue [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/) e [Versionamento Semântico](https://semver.org/lang/pt-BR/).

## [Unreleased]

### Adicionado
- **CP0 (`S00` / `PR-01a`):** inventário real do ambiente Windows 11 (`docs/research/ambiente.md`), auditoria completa das referências da §14 (`docs/research/referencias-spec.md`) e da stack `ADR-001` (`docs/research/stack-tauri-rust.md`), licença MIT (`LICENSE`) e aprovação formal de `ADR-002`, `ADR-003` e `ADR-004` (`visual_spike = OFF`).
- **CP1 (`S01` / `PR-01b`):** workspace Tauri v2 + Rust + React/TS/Tailwind (`Cargo.lock`, `package-lock.json`, licença `MIT`), `second-sight-visual-spike` isolado atrás da feature `visual_spike` desligada, CSP estrita (`base-uri 'none'; form-action 'none'`) e capabilities mínimas, fixture sintética com strings-canário, spike mínimo `second-sight-platform` com listener Win32 (`WTSRegisterSessionNotification` + `RegisterSuspendResumeNotification` com `DEVICE_NOTIFY_WINDOW_HANDLE`), medição real de baseline F0 (`docs/research/baseline-f0.md` — mitigação de WebView2 na bandeja registrada para `S03`) e CI Windows (`.github/workflows/ci.yml`).
- **S02 / `PR-02a` (em auditoria `CP2`):** núcleo `second-sight-core` com tipos de domínio, 13 traits congelados da §10, `ErrorCode`/`DomainError` redigidos, SHA-256 puro para `OpaqueAppId` e checksum de política, `HardDenyList` cobrindo as 9 categorias sensíveis (`AC28`), `PolicyEngine` fail-closed (`AC02`/`AC03`/`AC20`) e `ConsentManager` com `Mutex`, idempotência por `request_id` e flags independentes `locked`/`suspended` (`AC01`/`AC05`).
- Especificação técnica integral preservada em [`docs/SPEC.md`](docs/SPEC.md) (SHA-256 verificado) e 12 mockups originais preservados em [`docs/referencias/`](docs/referencias/).
- Decisão arquitetural [`ADR-001`](docs/adr/ADR-001-stack-tauri-rust-react.md) aprovando a stack desktop híbrida **Tauri v2 + Rust + React/TypeScript/Tailwind CSS** em substituição à proposta inicial de WinUI 3 / C# (.NET).
- ADRs iniciais propostas ([`ADR-002`](docs/adr/ADR-002-sqlite-wal-retencao.md), [`ADR-003`](docs/adr/ADR-003-consentimento-fail-closed.md), [`ADR-004`](docs/adr/ADR-004-spike-visual-isolado.md)).
- Planejamento completo em [`ROADMAP.md`](ROADMAP.md), [`design.md`](design.md), [`docs/TELAS.md`](docs/TELAS.md), [`docs/research/README.md`](docs/research/README.md), [`docs/security/README.md`](docs/security/README.md), [`docs/qa/README.md`](docs/qa/README.md), [`AGENTS.md`](AGENTS.md), [`CONTRIBUTING.md`](CONTRIBUTING.md) e [`CLAUDE-SWARM.md`](CLAUDE-SWARM.md).
- Referências visuais V2 de alta fidelidade e animações GIF em [`docs/design/v2/`](docs/design/v2/README.md) cobrindo todas as 12 telas e 4 etapas críticas do fluxo.
