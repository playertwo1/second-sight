# S11 — Spike Visual Isolado (`12`, Feature Flag OFF)

**Estado:** Condicional a `CP10` + aprovação humana explícita. **Checkpoint:** `CP11`. **PR:** `PR-10`. **Índice:** [MVP](../MVP.md).

**Resultado:** Crate `second-sight-visual-spike` validado em ambiente sintético com captura one-shot (`Windows.Graphics.Capture`), indicador nativo preservado, descarte imediato (`0 B` persistidos) e **feature flag mantida `OFF` em release** até decisão separada.

**Pré-requisito:** `CP10` aprovado **e** autorização humana explícita para abrir o gate visual (`ADR-004`).

## Subfases
- [ ] **S11.1** Ativar compilação condicional da feature `visual_spike` apenas em perfil de teste isolado (`second-sight-visual-spike`), mantendo `OFF` no build padrão do MVP.
- [ ] **S11.2** Implementar seleção explícita via `GraphicsCapturePicker` aceitando **exclusivamente** a janela do app fixture sintético (recusando monitor inteiro, apps reais e janelas protegidas — §5, `AC23`).
- [ ] **S11.3** Garantir preservação do indicador nativo de captura do Windows 11 e máquina de estados one-shot (`REQUESTED → APPROVED → ANALYZING → DISCARDED | CANCELED`), cortando ao trocar foco, bloquear tela, perder autorização ou cancelar.
- [ ] **S11.4** Implementar **Tela `12 — Análise sob demanda`** (`12-painel-contextual.png` / `.gif`) visível apenas quando flag de teste estiver ligada, exibindo contexto categórico mínimo, ressalva obrigatória e contador `0 bytes persistidos`.
- [ ] **S11.5** Executar suíte de privacidade visual: provar `0` frames/imagens/texto integral em DB, WAL, disco, cache, logs ou crash dumps, e testar prompt injection na imagem da fixture (`AC23`, `AC27`).

## Aceite (`CP11`)
- `AC23` e `AC27` = `PASS` com evidências reproduzíveis em `docs/research/spike-visual-report.md`.
- Build de release padrão continua com `visual_spike = OFF` e `0` regressões nos testes de `CP10`.
- Revisão humana de segurança registrada decidindo: manter `OFF`, descartar spike ou abrir fase futura com nova auditoria.
