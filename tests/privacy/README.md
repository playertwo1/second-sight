# Testes de Privacidade, Segurança e Carga (`S10` / `PR-09`)

A suíte executável P0 de integração, canário, segurança (`AC27`, `AC28`, `AC05`, `AC19`, `AC20`),
fluxo E2E completo e carga sintética de 30 dias está em:

- [`src-tauri/tests/s10_privacy_e2e_load.rs`](../../src-tauri/tests/s10_privacy_e2e_load.rs)

## Execução

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$env:CARGO_TARGET_DIR = "G:\t3\scratch\target-s10a"
cargo test --locked -p second-sight --test s10_privacy_e2e_load -- --nocapture
```
