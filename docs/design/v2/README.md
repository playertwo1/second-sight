# Second Sight · Galeria Visual Obsidian Mica (12 Telas + 4 Etapas)

[Diretrizes de design](../../../design.md) · [Inventário funcional](../../TELAS.md) · [Referências originais preservadas](../../referencias/) · [Prancha Geral](prancha-v2.png)

> Estética desktop nativa **Obsidian Mica** para Windows 11 x64 (`Tauri v2 + Rust + React/TypeScript`): cartões com luz especular superior neutra, layouts Bento assimétricos, gráficos SVG sob medida (área, donut, swimlanes, dumbbell pareado, teclado mecânico tátil e sparklines de hardware) e animações fluidas a **20 FPS (`60 quadros · 3,0 s`)**. Cada **PNG (`1440×900`)** serve como referência estática para **`prefers-reduced-motion`**.

![Prancha Geral Second Sight — Obsidian Mica](prancha-v2.png)

---

## Parte 1 — As 12 telas do aplicativo (`telas/`)

| ID | Tela | Layout / Padrão | Microinteração demonstrada no GIF | Referências |
|---|---|---|---|---|
| **01** | **Onboarding** | Folha editorial em duas colunas | Deslize suave no seletor *O que é observado* ↔ *Nunca coletado* | [PNG](telas/01-onboarding.png) · [GIF](telas/01-onboarding.gif) |
| **02** | **Dashboard (Visão geral)** | Faixa de métricas por filetes + barras + mini-timeline | Hover contínuo nos apps, contagem regressiva e foco em *Revisar evidência* | [PNG](telas/02-dashboard.png) · [GIF](telas/02-dashboard.gif) |
| **03** | **Nova sessão** | Lista agrupada de allowlist + seletor segmentado | Deslize do polegar segmentado (`15 min → 30 min`) atualizando expiração | [PNG](telas/03-sessao.png) · [GIF](telas/03-sessao.gif) |
| **04** | **Atividade** | Régua temporal de precisão + tabela limpa | Scrubber contínuo com tooltip flutuante destacando intervalos e lacuna anônima | [PNG](telas/04-atividade.png) · [GIF](telas/04-atividade.gif) |
| **05** | **Oportunidades** | Mestre-detalhe (*Inbox split*) | Seleção fluida entre `R03` e `R01` atualizando evidência e *"O que não sabemos"* | [PNG](telas/05-oportunidades.png) · [GIF](telas/05-oportunidades.gif) |
| **06** | **Revisão de oportunidade** | Gráfico pareado *dumbbell* SVG (`n = 3`) | Transição antes/depois (`11→4s`, `12→5s`, `13→6s`) e clique em *Útil · salvar* | [PNG](telas/06-detalhe.png) · [GIF](telas/06-detalhe.gif) |
| **07** | **Atalhos** | Paleta de comandos com teclas táteis | Depressão suave em `Ctrl + Shift + P` e confirmação manual *Aprendido* | [PNG](telas/07-atalhos.png) · [GIF](telas/07-atalhos.gif) |
| **08** | **Automações** | Editor de rascunho Markdown (sem botão Executar) | Revisão sequencial do checklist manual em modo somente leitura | [PNG](telas/08-automacoes.png) · [GIF](telas/08-automacoes.gif) |
| **09** | **Relatórios** | Gráfico de colunas SVG com grade e crosshair | Varredura suave de `Seg → Sex` atualizando o leitor flutuante e cobertura | [PNG](telas/09-relatorios.png) · [GIF](telas/09-relatorios.gif) |
| **10** | **Privacidade** | Lista agrupada estilo Ajustes do sistema | Deslize suave de retenção (`30 dias → 7 dias`) e prévia de exclusão | [PNG](telas/10-privacidade.png) · [GIF](telas/10-privacidade.gif) |
| **11** | **Ajustes** | Preferências + painel monospace `Doctor` | Varredura `Doctor` (`5/5`) com sparkline vivo de `CPU 0.6% · RAM 118 MiB` | [PNG](telas/11-ajustes.png) · [GIF](telas/11-ajustes.gif) |
| **12** | **Painel contextual experimental** | Janela fixture + inspetor pontual (`PR-10`, flag OFF) | Varredura única com indicador nativo Windows e descarte imediato (`0 B`) | [PNG](telas/12-painel-contextual.png) · [GIF](telas/12-painel-contextual.gif) |

---

## Parte 2 — As 4 etapas transversais de arquitetura e fluxo (`etapas/`)

| ID | Etapa | O que demonstra | Referências |
|---|---|---|---|
| **E01** | **Máquina de estados e consentimento** | Diagrama vetorial SVG com sinal percorrendo `OFF → CONSENT_PENDING → ACTIVE → PAUSED → SAFE_OFF` | [PNG](etapas/E01-maquina-estados-consentimento.png) · [GIF](etapas/E01-maquina-estados-consentimento.gif) |
| **E02** | **System Tray e controles imediatos** | Popup nativo Windows 11 com clique suave em *Pausar sessão agora* (`≤ 1 s`) | [PNG](etapas/E02-system-tray-e-controles.png) · [GIF](etapas/E02-system-tray-e-controles.gif) |
| **E03** | **Ciclo de ensaio pareado e ganho** | Linha de progresso contínua pelas 6 etapas até a tabela auditável (`mediana 7 s · soma 21 s`) | [PNG](etapas/E03-ciclo-ensaio-evidencia.png) · [GIF](etapas/E03-ciclo-ensaio-evidencia.gif) |
| **E04** | **Privacidade: preview e exclusão em cascata** | Payload mínimo com `SHA-256` antes de gravar + cascata SQLite e `wal_checkpoint(TRUNCATE)` | [PNG](etapas/E04-privacidade-exclusao-exportacao.png) · [GIF](etapas/E04-privacidade-exclusao-exportacao.gif) |
