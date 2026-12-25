# Protocolo e Diário de Bordo — Piloto Pessoal de 7 Dias (`S10.7` / `AC25`)

- **Estado atual:** **`PENDING_HUMAN_PILOT`**
- **Referência normativa:** [`docs/SPEC.md` §19](../SPEC.md) e [`docs/roadmap/mvp/S10-QA-SEGURANCA-PILOTO.md`](../roadmap/mvp/S10-QA-SEGURANCA-PILOTO.md)
- **Critério associado:** `AC25` (P1) — `≥ 70%` de hipóteses pertinentes e ruído monitorado ao longo de 7 dias corridos de uso real.

> **Aviso de integridade:** nenhum dado pessoal, sessão real, hipótese revisada ou ensaio pareado foi simulado neste documento. O preenchimento abaixo depende exclusivamente de **7 dias corridos de uso real pelo proprietário** em ambiente pessoal.

---

## 1. Regras e escopo do piloto (§19)

1. **Ambiente permitido:** PC pessoal (Windows 11 x64, usuário padrão sem admin), exclusivamente em **projetos próprios** ou **fixtures sintéticas**.
2. **Estritamente proibido durante o piloto:** autorizar navegadores, sistemas bancários, e-mail, mensageria, VPN/RDP, terminais sensíveis, código corporativo, dados de clientes ou documentos confidenciais.
3. **Rotina diária sugerida:** sessões manuais explícitas de **`15–30 min`**, revisando hipóteses geradas pelas regras `R01@1`/`R02@1` ao final de cada sessão.
4. **Cuidados de privacidade:** manter o app em `OFF` fora das janelas de teste; conferir o indicador na bandeja (`System Tray`) antes e após cada sessão; nunca commitar o banco `.db`, logs ou exports pessoais no repositório.
5. **Anotação de bateria / perfil (integração com `AC24`):** sempre que o piloto ocorrer em notebook/bateria ou com plano de energia alternado, registrar o perfil de energia nas notas diárias de [`benchmarks-mvp.md`](benchmarks-mvp.md).

---

## 2. Meta de amostra do piloto

| Item | Meta mínima (§19) | Atual | Estado |
|---|---|---|---|
| Duração | 7 dias corridos | `0 / 7` | `PENDING_HUMAN_PILOT` |
| Sessões manuais (`15–30 min`) | `≥ 7` sessões (ideal: 1–2/dia) | `0` | `PENDING_HUMAN_PILOT` |
| Hipóteses revisadas (`R01`/`R02`) | **`30` revisões humanas** | `0 / 30` | `PENDING_HUMAN_PILOT` |
| Ensaios pareados por melhoria útil | **`n ≥ 3` pares** | `0` | `PENDING_HUMAN_PILOT` |
| Melhorias confirmadas (ganho medido ou benefício qualitativo) | **`≥ 2` mudanças confirmadas** | `0 / 2` | `PENDING_HUMAN_PILOT` |
| Violações de privacidade / vazamentos | **`0`** | `0` (testes automatizados) | Acompanhar no piloto |

---

## 3. Checklist operacional diário

Antes de cada sessão:
- [ ] Confirmar estado inicial **`OFF`** na abertura do app (`AC01`).
- [ ] Revisar a allowlist da Tela `03` e garantir zero apps sensíveis/corporativos.
- [ ] Definir duração explícita (`15 min` ou `30 min`) e confirmar consentimento.

Durante / ao encerrar cada sessão:
- [ ] Testar pausa/retomada (`Pause` / `Resume`) ou encerramento (`Stop`) e conferir o indicador na bandeja (`AC04`, `AC06`).
- [ ] Ao menos uma vez no piloto, bloquear a tela (`Win+L`) e confirmar corte automático para `OFF`/`SAFE_OFF` sem retomada automática (`AC05`).
- [ ] Revisar hipóteses na Tela `05`/`06` marcando `Útil · salvar` ou `Não se aplica` (com motivo quando aplicável).
- [ ] Registrar ruído percebido (falsos positivos, interrupções indesejadas, fadiga de alerta).

---

## 4. Diário diário de sessões (Dias 1 a 7)

| Dia | Data | Sessões (`min`) | Apps permitidos (categoria) | Hipóteses geradas | Revisadas (`Útil` / `N/A`) | Incidentes de privacidade / corte | Observações de ruído e bateria |
|---|---|---|---|---|---|---|---|
| 1 | `____-__-__` | — | — | — | `— / —` | — | — |
| 2 | `____-__-__` | — | — | — | `— / —` | — | — |
| 3 | `____-__-__` | — | — | — | `— / —` | — | — |
| 4 | `____-__-__` | — | — | — | `— / —` | — | — |
| 5 | `____-__-__` | — | — | — | `— / —` | — | — |
| 6 | `____-__-__` | — | — | — | `— / —` | — | — |
| 7 | `____-__-__` | — | — | — | `— / —` | — | — |

---

## 5. Registro das 30 hipóteses revisadas (`AC25`)

> **Instrução:** preencher apenas com IDs opacos / categorias de regra (`R01@1`, `R02@1`), **sem** títulos de janelas, URLs, caminhos de arquivos ou texto pessoal.

| # | Data | Sessão (ID opaco) | Regra | Veredito (`Útil` / `Não se aplica`) | Confiança exibida | Motivo de descarte / ruído (se aplicável) |
|---:|---|---|---|---|---|---|
| 1 | — | — | — | — | — | — |
| 2 | — | — | — | — | — | — |
| 3 | — | — | — | — | — | — |
| 4 | — | — | — | — | — | — |
| 5 | — | — | — | — | — | — |
| 6 | — | — | — | — | — | — |
| 7 | — | — | — | — | — | — |
| 8 | — | — | — | — | — | — |
| 9 | — | — | — | — | — | — |
| 10 | — | — | — | — | — | — |
| 11 | — | — | — | — | — | — |
| 12 | — | — | — | — | — | — |
| 13 | — | — | — | — | — | — |
| 14 | — | — | — | — | — | — |
| 15 | — | — | — | — | — | — |
| 16 | — | — | — | — | — | — |
| 17 | — | — | — | — | — | — |
| 18 | — | — | — | — | — | — |
| 19 | — | — | — | — | — | — |
| 20 | — | — | — | — | — | — |
| 21 | — | — | — | — | — | — |
| 22 | — | — | — | — | — | — |
| 23 | — | — | — | — | — | — |
| 24 | — | — | — | — | — | — |
| 25 | — | — | — | — | — | — |
| 26 | — | — | — | — | — | — |
| 27 | — | — | — | — | — | — |
| 28 | — | — | — | — | — | — |
| 29 | — | — | — | — | — | — |
| 30 | — | — | — | — | — | — |

**Cálculo final de pertinência:**

- `Pertinência (%) = (Quantidade de "Útil" / Total revisado) × 100` → **`PENDING_HUMAN_PILOT`** (meta: `≥ 70%`).

---

## 6. Registro de ensaios pareados (`n ≥ 3` por melhoria útil)

| Melhoria # | Descrição genérica (sem dados privados) | Origem (`R01`/`R02`/`R03`/`R05`) | Baseline `n1, n2, n3` (ms) | Alternativa `n1, n2, n3` (ms) | Mediana da diferença (ms) | Soma das diferenças (ms) | Frequência semanal declarada | Confirmação (`Confirmada` / `Inconclusiva` / `Piorou`) |
|---:|---|---|---|---|---|---|---|---|
| 1 | — | — | `— , — , —` | `— , — , —` | — | — | — | — |
| 2 | — | — | `— , — , —` | `— , — , —` | — | — | — | — |
| 3 | — | — | `— , — , —` | `— , — , —` | — | — | — | — |

> Lembrete (§7): quando `baseline_ms - alternative_ms < 0`, o produto deve relatar explicitamente **piora**. Ganho potencial mensal/semanal só pode ser calculado se o usuário declarar manualmente a frequência.

---

## 7. Critérios objetivos de decisão (`CP10` — Go / Reduzir / Abandonar)

| Decisão | Condição objetiva | Ação obrigatória |
|---|---|---|
| **GO (manter MVP de metadados)** | `0` violações de privacidade + CPU/RAM dentro do orçamento + **`≥ 70%` hipóteses pertinentes** (`≥ 21/30`) + **`≥ 2` melhorias confirmadas** (ganho medido ou benefício qualitativo claro) | Aprovar `CP10`; avaliar separadamente se vale abrir o gate opcional `S11` (spike visual `visual_spike` continua `OFF` por padrão) |
| **REDUZIR (remover coleta automática)** | `0` violações de privacidade, mas **`< 70%` pertinência** ou **`< 2` melhorias confirmadas** frente a um catálogo simples de atalhos | **Remover a coleta de metadados** e manter apenas o catálogo manual de atalhos (`R05`), ensaios pareados voluntários e rascunhos Markdown (`R06`) — **nunca** ampliar intrusão |
| **ABANDONAR / BLOQUEAR** | Qualquer violação de privacidade, vazamento canário, falha de fail-closed ou rede externa não autorizada | Bloquear release imediatamente; reabrir investigação de segurança antes de qualquer uso |

**Decisão final registrada:** **`PENDING_HUMAN_PILOT`**  
**Data da revisão humana:** `____-__-__`  
**Assinatura / aprovação do proprietário:** `___________________`
