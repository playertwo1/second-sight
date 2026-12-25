# Second Sight

**Trabalhe melhor, não apenas mais rápido.**

O **Second Sight** é um consultor individual, visível, revogável e 100% local para **Windows 11 x64**. Ele conecta padrões de atividade estritamente autorizada a hipóteses verificáveis de melhoria de rotina — atalhos verificados, ajustes de fluxo, checklists e planos revisáveis de automação — sempre com evidência mínima, limitações explícitas e validação do usuário.

> **Estado atual:** fase de planejamento, arquitetura e design concluída. **Nenhuma implementação de código foi iniciada.** A especificação original está preservada integralmente em [`docs/SPEC.md`](docs/SPEC.md).

---

## Princípio central

```text
observar com consentimento → identificar hipótese → mostrar evidência mínima → validar com o usuário → ensinar → medir resultado
```

**O que o Second Sight NÃO é:** não é gravador de tela, keylogger, ferramenta de vigilância, medidor de produtividade, mecanismo de avaliação de funcionários ou executor autônomo de scripts.

---

## Arquitetura definida (Frontend & Backend)

Por decisão explícita do proprietário registrada em [`ADR-001`](docs/adr/ADR-001-stack-tauri-rust-react.md), a implementação adotará a stack desktop híbrida nativa **Tauri v2**, substituindo a proposta inicial de WinUI 3 / C# (.NET) da §4 da especificação, preservando integralmente todos os requisitos de privacidade, desempenho e ausência de servidor HTTP:

| Camada | Tecnologia definida | Papel |
|---|---|---|
| **Shell Desktop** | **Tauri v2** (WebView2 nativo do Windows 11) | Janela desktop, System Tray nativo, single-instance, instalação sem admin e IPC tipado (`tauri::command`) sem porta HTTP aberta |
| **Frontend (UI)** | **React + TypeScript + Tailwind CSS (Vite)** | Interface desktop-first com navegação lateral, revisão de evidências, acessibilidade (teclado, leitores de tela, DPI 100–200%, alto contraste, movimento reduzido) |
| **Backend (Core local)** | **Rust** (workspace modular em `src-tauri/crates/`) | `ConsentManager`, `PolicyEngine` fail-closed, adaptadores Windows via crate oficial `windows` (`GetLastInputInfo`, eventos de sessão/lock/sleep, app normalizado sem título/URL/caminho), motor de intervalos e regras determinísticas R01–R06 |
| **Persistência local** | **SQLite (WAL + FK)** via `rusqlite` | Armazenamento local em diretório do usuário com ACL, migrações versionadas, retenção configurável e exclusão em cascata |
| **Spike visual (opcional)** | Crate isolado `second-sight-visual-spike` (feature flag **OFF**) | `Windows.Graphics.Capture` one-shot exclusivamente em janela sintética após aprovação do core e gate de privacidade |
| **IA local (opcional)** | **Ollama** ou **ONNX Runtime (`ort`)** pós-gate | Opcional e local; o MVP de metadados, regras e catálogo funciona 100% em CPU sem GPU, sem LLM e sem rede |

---

## Navegação da documentação

| Documento | Finalidade |
|---|---|
| [`docs/SPEC.md`](docs/SPEC.md) | Especificação técnica integral (cópia canônica preservada) |
| [`ROADMAP.md`](ROADMAP.md) | Fases F0–F4 + Spike Visual + Pós-MVP, PRs, dependências e paralelismo |
| [`design.md`](design.md) | Design system V2, tokens, tipografia, acessibilidade e diretrizes de movimento |
| [`docs/TELAS.md`](docs/TELAS.md) | Inventário detalhado das 12 telas e 4 etapas de fluxo |
| [`docs/design/v2/README.md`](docs/design/v2/README.md) | Galeria visual V2 com PNGs e animações GIF de todas as telas e etapas |
| [`docs/adr/README.md`](docs/adr/README.md) | Decisões arquiteturais (ADR-001 a ADR-004) |
| [`docs/research/README.md`](docs/research/README.md) | Protocolo de pesquisa F0, auditoria de bibliotecas e referências |
| [`docs/security/README.md`](docs/security/README.md) | Modelo de ameaças, política fail-closed e testes canário |
| [`docs/qa/README.md`](docs/qa/README.md) | Critérios de aceite AC01–AC28, metas de benchmark e protocolo do piloto |
| [`AGENTS.md`](AGENTS.md) | Regras operacionais obrigatórias para agentes de código |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Padrão de branches, PRs, testes, revisão e entrega |
| [`CLAUDE-SWARM.md`](CLAUDE-SWARM.md) | Prompt completo pronto para execução futura com Claude Code Swarm |

---

## Prévia visual (V2)

![Prancha geral Second Sight V2](docs/design/v2/prancha-v2.png)

Todas as 12 referências originais do pacote de especificação permanecem preservadas em [`docs/referencias/`](docs/referencias/). As novas referências de alta fidelidade e animações GIF de todas as páginas e etapas estão em [`docs/design/v2/`](docs/design/v2/README.md).
