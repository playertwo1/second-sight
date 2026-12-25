# Inventário de Telas e Etapas — Second Sight

Este inventário relaciona todas as **12 telas da especificação** (`docs/SPEC.md` §8) e as **4 etapas transversais críticas** (máquina de estados, tray/controles, ciclo de ensaio e privacidade/exportação), vinculando as referências originais preservadas e as novas referências V2 (estáticas e animadas).

---

## Parte 1 — As 12 telas do aplicativo

| ID | Tela | Escopo | Objetivo principal | Invariantes obrigatórios | Original | V2 (PNG · GIF) |
|---|---|---|---|---|---|---|
| **01** | **Onboarding** | MVP (`PR-06`) | Explicar o que é observado, o que é bloqueado, duração limitada e revogação | Estado inicial **OFF**; análise visual **DESLIGADA**; opção clara de continuar sem observar | [Original](referencias/01-onboarding.png) | [PNG](design/v2/telas/01-onboarding.png) · [GIF](design/v2/telas/01-onboarding.gif) |
| **02** | **Dashboard (Visão geral)** | MVP (`PR-06`) | Resumir tempo ativo observado, trocas autorizadas, cobertura e principal oportunidade | Sem índice de produtividade; nota explícita "Não são perda por si só"; botões rápidos de pausa/evidência | [Original](referencias/02-dashboard.png) | [PNG](design/v2/telas/02-dashboard.png) · [GIF](design/v2/telas/02-dashboard.gif) |
| **03** | **Nova Sessão** | MVP (`PR-06`) | Configurar modo (`METADATA`), allowlist de apps permitidos e duração (15/30/60/90 min) | Apps sensíveis travados como `BLOQUEADO`; mudança de escopo exige novo consentimento; expiração automática | [Original](referencias/03-sessao.png) | [PNG](design/v2/telas/03-sessao.png) · [GIF](design/v2/telas/03-sessao.gif) |
| **04** | **Atividade** | MVP (`PR-06`) | Exibir linha do tempo de intervalos válidos e lacunas anônimas com filtros | Zero miniaturas, títulos, caminhos ou URLs; apps bloqueados aparecem apenas como `Intervalo não observado` | [Original](referencias/04-atividade.png) | [PNG](design/v2/telas/04-atividade.png) · [GIF](design/v2/telas/04-atividade.gif) |
| **05** | **Oportunidades** | MVP (`PR-07`) | Listar hipóteses geradas pelas regras R01–R06 com confiança qualitativa e estado | Separar fato observado de hipótese; mostrar bloco *"O que não sabemos"*; máximo 3 no resumo de sessão | [Original](referencias/05-oportunidades.png) | [PNG](design/v2/telas/05-oportunidades.png) · [GIF](design/v2/telas/05-oportunidades.gif) |
| **06** | **Revisão de oportunidade** | MVP (`PR-07`) | Inspecionar evidência, janela, cobertura, ensaios antes/depois e dar veredito | Vereditos `Útil · salvar`, `Não se aplica`, `Editar hipótese`; feedback nunca altera evidência bruta; mostrar `n` | [Original](referencias/06-detalhe.png) | [PNG](design/v2/telas/06-detalhe.png) · [GIF](design/v2/telas/06-detalhe.gif) |
| **07** | **Atalhos** | MVP (`PR-07`) | Catálogo versionado por app/layout/documentação oficial e treino manual | Sem keylogging nem injeção de teclas; usuário declara conclusão; fonte oficial verificada com data | [Original](referencias/07-atalhos.png) | [PNG](design/v2/telas/07-atalhos.png) · [GIF](design/v2/telas/07-atalhos.gif) |
| **08** | **Automações** | MVP (`PR-07`) | Exibir rascunhos revisáveis de planos (objetivo, passos, risco, rollback) | **Sem botão Executar**; aviso explícito *"Nenhum script foi executado"*; apenas preview, exportar `.md` ou descartar | [Original](referencias/08-automacoes.png) | [PNG](design/v2/telas/08-automacoes.png) · [GIF](design/v2/telas/08-automacoes.gif) |
| **09** | **Relatórios** | MVP (`PR-07`) | Comparar própria rotina: sessões, hipóteses validadas, ganho medido em ensaios e cobertura | Ganho medido apenas em ensaios pareados (`n ≥ 3`); nunca multiplicar sem frequência declarada; exportação com preview | [Original](referencias/09-relatorios.png) | [PNG](design/v2/telas/09-relatorios.png) · [GIF](design/v2/telas/09-relatorios.gif) |
| **10** | **Privacidade** | MVP (`PR-08`) | Controlar consentimento ativo, blocklist, retenção (1/7/30d), revogação, exclusão e backup | Revogação imediata; exclusão em cascata com aviso sobre WAL/SSD/backups; exportação sempre pré-visualizada | [Original](referencias/10-privacidade.png) | [PNG](design/v2/telas/10-privacidade.png) · [GIF](design/v2/telas/10-privacidade.gif) |
| **11** | **Ajustes** | MVP (`PR-08`) | Configurar limites CPU/bateria, alertas silenciosos, Doctor, modelo local e integrações | Integrações (Lúmen, Segundamente, Command) desativadas por padrão; zero tokens exibidos; modo CPU sem GPU | [Original](referencias/11-ajustes.png) | [PNG](design/v2/telas/11-ajustes.png) · [GIF](design/v2/telas/11-ajustes.gif) |
| **12** | **Painel contextual experimental** | Gate visual (`PR-10`) | Demonstrar análise pontual one-shot de uma janela sintética selecionada pelo usuário | Feature flag **OFF** por padrão; indicador nativo do Windows; zero streaming; descarte imediato sem persistir frame | [Original](referencias/12-painel-contextual.png) | [PNG](design/v2/telas/12-painel-contextual.png) · [GIF](design/v2/telas/12-painel-contextual.gif) |

---

## Parte 2 — As 4 etapas transversais de fluxo e estado

| ID | Etapa | Fase / PR | O que demonstra | V2 (PNG · GIF) |
|---|---|---|---|---|
| **E01** | **Máquina de estados e consentimento fail-closed** | `PR-01` / `PR-02` | Transições `OFF → CONSENT_PENDING → ACTIVE_METADATA → PAUSED/STOPPING → OFF` e queda imediata para `SAFE_OFF` em lock/sleep/erro de política | [PNG](design/v2/etapas/E01-maquina-estados-consentimento.png) · [GIF](design/v2/etapas/E01-maquina-estados-consentimento.gif) |
| **E02** | **System Tray e indicador persistente** | `PR-02` / `PR-06` | Menu nativo na bandeja do Windows 11 com estado real, tempo restante, pausa imediata (`p95 ≤ 1s`), encerramento e falha fail-closed | [PNG](design/v2/etapas/E02-system-tray-e-controles.png) · [GIF](design/v2/etapas/E02-system-tray-e-controles.gif) |
| **E03** | **Ciclo de ensaio pareado e validação de ganho** | `PR-05` / `PR-07` | Sequência completa: evidência mínima → confirmação → 3 ensaios pareados (`[11,12,13] s` vs `[4,5,6] s`) → mediana `7 s` e ganho medido `21 s` (sem extrapolar) | [PNG](design/v2/etapas/E03-ciclo-ensaio-evidencia.png) · [GIF](design/v2/etapas/E03-ciclo-ensaio-evidencia.gif) |
| **E04** | **Privacidade: preview de exportação e exclusão em cascata** | `PR-03` / `PR-08` | Pré-visualização de payload com SHA-256 antes de salvar e diálogo de exclusão transacional removendo intervalos, agregados e evidências | [PNG](design/v2/etapas/E04-privacidade-exclusao-exportacao.png) · [GIF](design/v2/etapas/E04-privacidade-exclusao-exportacao.gif) |
