# Guia de Contribuição e Entrega

Este documento consolida o protocolo operacional da §16–§18 de [`docs/SPEC.md`](docs/SPEC.md), adaptado à stack **Tauri v2 + Rust + React/TypeScript** definida em [`ADR-001`](docs/adr/ADR-001-stack-tauri-rust-react.md).

## 1. Branches e escopo de PR

- Criar cada branch a partir de `main` atualizada, uma unidade do [`ROADMAP.md`](ROADMAP.md) por PR.
- Convenção de commits e títulos: `feat:`, `fix:`, `docs:`, `ci:`, `refactor:`, `test:`.
- Cada PR deve ter escopo único, critérios de aceite (`ACxx`) vinculados, testes reproduzíveis, limitações documentadas e plano de rollback.

## 2. Verificações obrigatórias por PR (quando o código existir)

### Backend Rust (`src-tauri/`)
```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### Frontend React/TypeScript
```powershell
npm ci
npm run lint
npm run typecheck
npm run test
npm run build
```

### Privacidade e segurança
- Executar a suíte de testes de privacidade (strings-canário em apps sintéticos e validação de zero ocorrência em SQLite, WAL, SHM, logs, cache e exports).
- Verificar dependências pinadas (`Cargo.lock`, `package-lock.json`), auditoria (`cargo audit`, `npm audit`) e ausência de segredos ou rede externa no core.

## 3. Definition of Done (DoD)

- [ ] Consentimento explícito e `default deny` demonstrados por testes automatizados.
- [ ] Zero persistência de conteúdo proibido (títulos, URLs, caminhos, teclas, clipboard, frames) e zero upload externo.
- [ ] Evidências, cobertura e limitações visíveis em toda hipótese ou métrica.
- [ ] Testes unitários, de integração e de privacidade executados com saída real registrada.
- [ ] Acessibilidade conferida (teclado, foco, contraste, DPI 100–200%, `prefers-reduced-motion`).
- [ ] Segurança, licença de novas dependências, migrações e rollback documentados.
- [ ] Nenhum executor de comandos ou integração remota habilitado implicitamente.
- [ ] Revisão independente dos diffs concluída antes da integração local.

## 4. Política de merge e release

- Nenhum check ausente conta como verde; marcar explicitamente `PASS`, `FAIL`, `NOT_RUN` ou `BLOCKED`.
- Critérios **P0** bloqueiam release. **P1** pendentes exigem decisão registrada.
- Sem merge em `main`, sem `git push` não autorizado e sem assinatura de instalador sem aprovação explícita. Versão, tag e release têm aprovação automática nas condições do `AGENTS.md`.
