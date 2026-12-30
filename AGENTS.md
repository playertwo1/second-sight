# AGENTS.md — Regras operacionais do Second Sight

Leia integralmente [`docs/SPEC.md`](docs/SPEC.md), [`ROADMAP.md`](ROADMAP.md), [`design.md`](design.md), [`docs/adr/README.md`](docs/adr/README.md) e [`CONTRIBUTING.md`](CONTRIBUTING.md) antes de propor ou editar código.

## Mandato inviolável

> O sucesso do Second Sight não é quantas atividades consegue capturar, mas quantas melhorias reais identifica com o mínimo de dados necessários.

1. **Não construir vigilância:** proibido gravador de tela, keylogger, hooks de conteúdo, histórico de clipboard, coleta de URLs, títulos de janelas, caminhos de documentos, linhas de comando, credenciais, monitoramento de terceiros ou ranking de pessoas.
2. **Não executar ações autônomas:** o produto propõe atalhos, checklists e planos revisáveis em Markdown; **nunca** executa scripts, injeta teclas/mouse ou edita arquivos do usuário automaticamente.
3. **Default deny e fail-closed:** toda sessão começa em `OFF`. A UI **nunca** é autoridade de permissão; toda leitura de plataforma passa pelo `PolicyEngine` em Rust. Falha de política, indicador ausente, lock, sleep, troca de usuário, logoff ou erro de API encerram para `SAFE_OFF` / `OFF` sem retomada automática.
4. **Stack confirmada (ADR-001):** implementar com **Tauri v2 + Rust (backend local in-process, SQLite WAL via `rusqlite`, crate `windows`) + React/TypeScript/Tailwind CSS (frontend)**. Não abrir servidor HTTP, porta local ou serviço administrativo.
5. **Preservar anexos originais:** nunca alterar `docs/SPEC.md` nem os arquivos em `docs/referencias/`. Divergências de contrato exigem registro formal em `docs/adr/` antes de mudar código.

## Limites de escopo e trabalho por PR

- Uma unidade revisável por linha do [`ROADMAP.md`](ROADMAP.md) (`PR-01` a `PR-10`).
- **Não implementar UI avançada antes de provar o core** (consentimento, `PolicyEngine`, intervalos sem sobreposição, testes de privacidade e benchmark de CPU/RAM).
- **Não ativar o spike visual (`PR-10`) no MVP de metadados:** o crate `second-sight-visual-spike` deve permanecer isolado com feature flag desligada por padrão até gate explícito.
- **Não habilitar integrações externas** (Lúmen, Segundamente, Command) nem rede externa por padrão.
- Separar estritamente fixtures sintéticas públicas de qualquer dado pessoal do piloto. Nunca commitar bancos `.db`, logs reais, capturas reais ou segredos.

## Revisão humana obrigatória

Qualquer alteração nas áreas abaixo requer revisão e aprovação humana explícita:
- Política de consentimento, allowlist/blocklist e `PolicyEngine`
- Sensores de plataforma Windows (`second-sight-platform`) e spike visual (`second-sight-visual-spike`)
- Contratos IPC Tauri (`tauri::command`) e capacidades (`capabilities/*.json`)
- Migrações SQLite, política de retenção, exclusão e backup
- Workflows de CI/CD, empacotamento, assinatura e release

## Restrições de publicação

- Não executar `git push`, criar PR remota, fazer merge ou assinar binário sem autorização explícita do proprietário. Exceção: push, PR e merge do bump de versão descrito abaixo.
- **Versão, tag e release têm aprovação automática do proprietário.** Suba a versão (SemVer: funcionalidade = minor, correção = patch), crie a tag e publique sem pedir aprovação do número, desde que o bump entre por PR, o CI esteja verde na `main` e o `CHANGELOG.md` e o `README.md` estejam atualizados. Isso não dispensa a revisão humana das áreas listadas acima nem autoriza assinar binários.
- Nunca assumir que build, lint ou testes passaram sem executá-los de fato e registrar os comandos e resultados reais.
- Nunca desativar ou afrouxar um teste (especialmente testes de privacidade/canário e P0) para obter check verde.

## Comandos de verificação local

Execute os comandos abaixo antes de reportar conclusão ou abrir PR (alinhados com `.github/workflows/ci.yml` e `CONTRIBUTING.md`):

### Doctor local (Windows PowerShell)
```powershell
pwsh -File scripts/doctor.ps1
```

### Backend Rust (`src-tauri/`)
```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

### Frontend React/TypeScript
```powershell
npm ci
npm run lint
npm run typecheck
npm run test
npm run build
```

