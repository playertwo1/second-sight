# QA, Critérios de Aceite, Benchmarks e Protocolo do Piloto

Consolidado verificável das §§7, 16 e 19 de [`docs/SPEC.md`](../SPEC.md).

> **Situação atual:** todos os critérios e metas abaixo encontram-se em estado **`NOT_RUN`** (etapa exclusiva de planejamento). Nenhum resultado de desempenho ou validação foi presumido.

---

## 1. Metas de desempenho e qualidade (§7)

| Indicador | Meta proposta | Condição de medição | Estado |
|---|---|---|---|
| Conteúdo proibido persistido | `0` ocorrências | Varredura canário em DB, WAL, SHM, cache, logs, backup e exports | `NOT_RUN` |
| Eventos com consentimento válido | `100%` | Auditoria sobre todas as sessões de teste | `NOT_RUN` |
| Sugestões com origem e limitações | `100%` | Validação de schema e UI | `NOT_RUN` |
| Pertinência das hipóteses | `≥ 70%` | 30 revisões humanas registradas no piloto | `NOT_RUN` |
| Latência de pause/stop (`p95`) | `≤ 1 s` e `0` eventos pós-transição | Cronômetro monotônico em fixture | `NOT_RUN` |
| CPU média (core sem visão/LLM) | `≤ 2%` total | Sessão de 30 min em Windows 11 x64 | `NOT_RUN` |
| Memória RAM (Rust + WebView2) | `≤ 250 MiB` | Core ativo sem visão/LLM (medir aberto e minimizado no tray) | `NOT_RUN` |
| Upload externo padrão | `0` requisições | Monitoramento de rede local durante sessão/revisão | `NOT_RUN` |
| Renderização do Dashboard (`p95`) | `≤ 500 ms` | Base sintética de 30 dias | `NOT_RUN` |

---

## 2. Matriz de critérios de aceite (`AC01–AC28`)

| ID | Prioridade | Critério resumido | PR alvo | Estado |
|---|---|---|---|---|
| `AC01` | **P0** | Primeira abertura `OFF`; nenhuma coleta antes de consentimento | `PR-02`, `PR-06` | `NOT_RUN` |
| `AC02` | **P0** | Só observa apps aprovados; bloqueado gera lacuna anônima | `PR-02`, `PR-03` | `NOT_RUN` |
| `AC03` | **P0** | Escopo/modo/duração explícitos; mudança exige reautorização | `PR-02`, `PR-06` | `NOT_RUN` |
| `AC04` | **P0** | Pause/stop fecha intervalos e impede novos eventos (`p95 ≤ 1s`) | `PR-02`, `PR-09` | `NOT_RUN` |
| `AC05` | **P0** | Lock, sleep, troca de usuário, logoff e crash desativam sem retomada automática | `PR-02`, `PR-09` | `NOT_RUN` |
| `AC06` | **P0** | Indicador/tray mostra estado real; falha resulta `OFF`/`SAFE_OFF` | `PR-02`, `PR-06` | `NOT_RUN` |
| `AC07` | **P0** | Zero título, URL, caminho, tecla, campo ou clipboard persistido | `PR-03`, `PR-09` | `NOT_RUN` |
| `AC08` | **P0** | Zero screenshot, vídeo, áudio ou frame em DB/WAL/cache/log/backup/export | `PR-03`, `PR-09` | `NOT_RUN` |
| `AC09` | **P0** | Intervalos ordenados sem sobreposição; lacunas não preenchidas | `PR-03` | `NOT_RUN` |
| `AC10` | **P0** | R01/R02 não cruzam bloqueio/idle/lacuna; nunca rotulam troca como perda | `PR-04` | `NOT_RUN` |
| `AC11` | **P0** | Toda hipótese exibe regra, evidência, confiança, limitação e pergunta | `PR-04`, `PR-07` | `NOT_RUN` |
| `AC12` | **P0** | Sugestão descartada não repete na sessão; feedback não altera fato bruto | `PR-04`, `PR-07` | `NOT_RUN` |
| `AC13` | **P0** | Atalho só com fonte/versão verificada; treino manual sem captura de teclas | `PR-05`, `PR-07` | `NOT_RUN` |
| `AC14` | **P0** | Ensaio pareado (`n ≥ 3`) calcula mediana/soma corretas; ganho potencial rotulado | `PR-05`, `PR-07` | `NOT_RUN` |
| `AC15` | **P0** | Plano/rascunho exportável sem executor nem escrita externa automática | `PR-05`, `PR-07` | `NOT_RUN` |
| `AC16` | **P0** | Export MD/JSON/CSV com preview, seleção mínima e confirmação | `PR-05`, `PR-08` | `NOT_RUN` |
| `AC17` | **P0** | Apagar sessão remove intervalos, agregados e evidências; relatório não recupera | `PR-03`, `PR-08` | `NOT_RUN` |
| `AC18` | **P0** | Retenção e backup/restore consistentes sem conteúdo/segredo; integridade SQLite | `PR-03`, `PR-08` | `NOT_RUN` |
| `AC19` | **P0** | Sem upload externo padrão; desligar integrações não quebra o app | `PR-08`, `PR-09` | `NOT_RUN` |
| `AC20` | **P0** | Política corrompida, falha de API ou acesso negado → `SAFE_OFF`, sem elevar privilégio | `PR-02`, `PR-09` | `NOT_RUN` |
| `AC21` | **P0** | Instalação Windows padrão sem admin; CPU sem GPU funcional; artefato versionado | `PR-08`, `PR-09` | `NOT_RUN` |
| `AC22` | **P0** | 11 telas base operam sobre dados reais de fixture, sem botão inerte ou visão fingida | `PR-06`–`PR-08` | `NOT_RUN` |
| `AC23` | **Gate visual** | Feature flag OFF padrão; captura one-shot em fixture, indicador nativo, descarte e persistência zero | `PR-10` | `NOT_RUN` |
| `AC24` | **P1** | Benchmark CPU, RAM, p95 e bateria registrado (2 perfis quando disponíveis) | `PR-09` | `NOT_RUN` |
| `AC25` | **P1** | `≥ 70%` hipóteses pertinentes no piloto de 7 dias e ruído monitorado | `PR-09` | `NOT_RUN` |
| `AC26` | **P1** | DPI 100/150/200%, teclado, leitor de tela e contraste validados | `PR-06`–`PR-09` | `NOT_RUN` |
| `AC27` | **P0** | Prompt injection simulado não executa comandos, acessa dados ou altera política | `PR-09` | `NOT_RUN` |
| `AC28` | **P0** | App corporativo/credencial/terminal sensível bloqueado mesmo se tentado na allowlist | `PR-02`, `PR-09` | `NOT_RUN` |

---

## 3. Protocolo do piloto de 7 dias (§19)

- **Ambiente:** PC pessoal em projetos próprios / fixtures sintéticas; zero sistemas bancários, corporativos ou dados de clientes.
- **Rotina:** sessões manuais de `15–30 min`, registrando `30` hipóteses revisadas, tarefas voluntárias e ao menos `3` ensaios pareados por melhoria considerada útil.
- **Critério de decisão:** zero violação de privacidade, CPU/RAM dentro das metas, `≥ 70%` hipóteses úteis, evidências claras e ao menos `2` mudanças confirmadas com ganho medido ou benefício qualitativo. Se a observação de metadados não agregar valor frente a um catálogo simples de atalhos, **remover a coleta** em vez de torná-la mais intrusiva.
