# Architecture Decision Records (ADRs)

Registro das decisões arquiteturais do **Second Sight**. Qualquer alteração em contratos de [`docs/SPEC.md`](../SPEC.md) exige uma ADR explícita documentando motivação, impacto e mitigação antes de tocar no código.

| ADR | Título | Estado | Impacto principal |
|---|---|---|---|
| [ADR-001](ADR-001-stack-tauri-rust-react.md) | Stack Desktop Tauri v2 + Rust + React/TypeScript | **Aprovada** | Substitui a proposta inicial de WinUI 3 / C# (.NET) da §4, mantendo 100% dos requisitos de privacidade, IPC sem HTTP e orçamento de CPU/RAM |
| [ADR-002](ADR-002-sqlite-wal-retencao.md) | Persistência SQLite (WAL) via `rusqlite`, retenção e exclusão | **Proposta** (fechar em `PR-01`) | Define driver, migrações versionadas, ACL do usuário, checkpoint e limites de limpeza em SSD |
| [ADR-003](ADR-003-consentimento-fail-closed.md) | Máquina de estados de consentimento e `PolicyEngine` fail-closed | **Proposta** (fechar em `PR-01`) | Garante `default deny`, autoridade exclusiva no backend Rust e parada em lock/sleep/erro |
| [ADR-004](ADR-004-spike-visual-isolado.md) | Isolamento do spike visual (`Windows.Graphics.Capture`) por feature flag | **Proposta** (fechar em `PR-01`/`PR-10`) | Separa compilação e execução da análise visual one-shot em janela sintética, mantida `OFF` no MVP |
