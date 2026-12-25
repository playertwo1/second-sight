# Second Sight · Galeria Visual V2 (12 Telas + 4 Etapas)

[Diretrizes de design](../../../design.md) · [Inventário funcional](../../TELAS.md) · [Referências originais preservadas](../../referencias/) · [Prancha Geral V2](prancha-v2.png)

> Cada **PNG (`1440×900`)** serve como referência de alta fidelidade e guia estático para **`prefers-reduced-motion`**. Cada **GIF (`960×600`, 4 segundos em loop)** demonstra a interação, transição de estado ou feedback visual daquela tela/etapa. O retorno ao início no GIF serve apenas para rever o exemplo; na interface real, seleções permanecem e ações pontuais não se repetem.

![Prancha Geral Second Sight V2](prancha-v2.png)

---

## Parte 1 — As 12 telas do aplicativo (`telas/`)

| ID | Tela | Versão / PR | Movimento demonstrado | Referências V2 |
|---|---|---|---|---|
| **01** | **Onboarding** | MVP (`PR-06`) | Destaque das garantias de bloqueio e alternância entre configurar ou continuar OFF | [PNG](telas/01-onboarding.png) · [GIF](telas/01-onboarding.gif) |
| **02** | **Dashboard (Visão geral)** | MVP (`PR-06`) | Entrada das barras por app, contagem ativa com pulso calmo e foco em revisão | [PNG](telas/02-dashboard.png) · [GIF](telas/02-dashboard.gif) |
| **03** | **Nova sessão** | MVP (`PR-06`) | Troca de duração (`15 → 30 min`), atualização do horário de expiração e resumo | [PNG](telas/03-sessao.png) · [GIF](telas/03-sessao.gif) |
| **04** | **Atividade** | MVP (`PR-06`) | Varredura da linha do tempo destacando intervalos autorizados e lacuna anônima | [PNG](telas/04-atividade.png) · [GIF](telas/04-atividade.gif) |
| **05** | **Oportunidades** | MVP (`PR-07`) | Filtro para "Aguardando revisão" e destaque da hipótese `R01@1` com limitações | [PNG](telas/05-oportunidades.png) · [GIF](telas/05-oportunidades.gif) |
| **06** | **Revisão de oportunidade** | MVP (`PR-07`) | Comparação pareada `n = 3` (`-7 s`/ensaio) e confirmação não destrutiva `Útil · salvar` | [PNG](telas/06-detalhe.png) · [GIF](telas/06-detalhe.gif) |
| **07** | **Atalhos** | MVP (`PR-07`) | Destaque nas teclas `Ctrl + Shift + P` e marcação manual `Aprendido ✓` | [PNG](telas/07-atalhos.png) · [GIF](telas/07-atalhos.gif) |
| **08** | **Automações** | MVP (`PR-07`) | Revisão passo a passo do plano Markdown e foco em exportar (sem botão Executar) | [PNG](telas/08-automacoes.png) · [GIF](telas/08-automacoes.gif) |
| **09** | **Relatórios** | MVP (`PR-07`) | Construção das barras diárias comparáveis e alternância de formato (`MD/JSON/CSV`) | [PNG](telas/09-relatorios.png) · [GIF](telas/09-relatorios.gif) |
| **10** | **Privacidade** | MVP (`PR-08`) | Ajuste de retenção (`30 → 7 dias`) e prévia de exclusão sem executar | [PNG](telas/10-privacidade.png) · [GIF](telas/10-privacidade.gif) |
| **11** | **Ajustes** | MVP (`PR-08`) | Varredura do diagnóstico local (`Doctor` 5/5 OK) com zero segredos expostos | [PNG](telas/11-ajustes.png) · [GIF](telas/11-ajustes.gif) |
| **12** | **Painel contextual experimental** | Gate visual (`PR-10`, flag OFF) | Ciclo one-shot `REQUESTED → APPROVED → ANALYZING → DISCARDED` em janela sintética | [PNG](telas/12-painel-contextual.png) · [GIF](telas/12-painel-contextual.gif) |

---

## Parte 2 — As 4 etapas transversais de arquitetura e fluxo (`etapas/`)

| ID | Etapa | Fase / PR | Movimento demonstrado | Referências V2 |
|---|---|---|---|---|
| **E01** | **Máquina de estados e consentimento** | `PR-01` / `PR-02` | Ciclo completo `OFF → CONSENT_PENDING → ACTIVE_METADATA → PAUSED → LOCK → SAFE_OFF` | [PNG](etapas/E01-maquina-estados-consentimento.png) · [GIF](etapas/E01-maquina-estados-consentimento.gif) |
| **E02** | **System Tray e controles imediatos** | `PR-02` / `PR-06` | Menu nativo Windows 11 pausando sessão em `≤ 1 s` e congelando intervalo | [PNG](etapas/E02-system-tray-e-controles.png) · [GIF](etapas/E02-system-tray-e-controles.gif) |
| **E03** | **Ciclo de ensaio pareado e ganho** | `PR-05` / `PR-07` | Progresso pelas 6 etapas do produto até o cálculo auditável de mediana `7 s` e soma `21 s` | [PNG](etapas/E03-ciclo-ensaio-evidencia.png) · [GIF](etapas/E03-ciclo-ensaio-evidencia.gif) |
| **E04** | **Privacidade: preview e exclusão em cascata** | `PR-03` / `PR-08` | Verificação SHA-256 do payload antes de salvar e cascata SQLite + `WAL checkpoint` | [PNG](etapas/E04-privacidade-exclusao-exportacao.png) · [GIF](etapas/E04-privacidade-exclusao-exportacao.gif) |
