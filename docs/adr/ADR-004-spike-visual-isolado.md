# ADR-004: Isolamento do Spike Visual (`Windows.Graphics.Capture`) por Feature Flag

- **Estado:** Aprovada pelo proprietário (25/12/2026) — **`visual_spike = OFF` por padrão**
- **Referência:** [`docs/SPEC.md`](../SPEC.md) §§2, 3, 5, 15 e 16 (`AC23`)
- **Consistência:** Alinhada à [`ADR-001`](ADR-001-stack-tauri-rust-react.md) (`second-sight-visual-spike` isolado) e ao [`LICENSE`](../../LICENSE) MIT do projeto.

## Decisão aprovada

1. Manter toda experimentação visual confinada ao crate `src-tauri/crates/second-sight-visual-spike`, protegido por feature flag de compilação e runtime **`visual_spike` desligada (`OFF`) por padrão** em qualquer build de release do MVP.
2. **Escopo restrito do spike (`PR-10`):**
   - Aceitar exclusivamente janela de aplicativo sintético de teste selecionada explicitamente pelo usuário via picker nativo do Windows (`GraphicsCapturePicker`).
   - Preservar integralmente o indicador nativo de captura do Windows 11 (nunca ocultar borda/indicador).
   - Operar estritamente em modo **one-shot** (`REQUESTED → APPROVED → ANALYZING → DISCARDED | CANCELED`): uma única análise por gesto explícito, sem streaming, sem captura de monitor inteiro e sem auto-reseleção.
3. **Persistência zero e tratamento de conteúdo:**
   - Nenhum frame, imagem, texto integral ou crash dump pode ser gravado em disco, SQLite, WAL, logs ou cache.
   - Conteúdo analisado é tratado como dado não confiável (proteção contra prompt injection `AC27`), nunca aciona ferramentas e nunca altera política.
4. **Gate de liberação:** o MVP de metadados (`PR-01` a `PR-09`) é independente e bem-sucedido mesmo que o spike visual seja permanentemente mantido desligado ou descartado.
