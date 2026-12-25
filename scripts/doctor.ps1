# Second Sight - Doctor local idempotente (saida redigida, sem PII/processos)
# Verifica toolchain, fmt, clippy, typecheck, isolamento visual_spike e zero rede/HTTP.

param(
    [switch]$SkipCargoChecks
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot

$Failures = 0

function Report-Check {
    param(
        [string]$Name,
        [bool]$Ok,
        [string]$Detail
    )
    if ($Ok) {
        Write-Host ("[PASS] {0}: {1}" -f $Name, $Detail) -ForegroundColor Green
    } else {
        Write-Host ("[FAIL] {0}: {1}" -f $Name, $Detail) -ForegroundColor Red
        $script:Failures++
    }
}

try {
    $CargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
    if ((Test-Path $CargoBin) -and ($env:PATH -notlike "*$CargoBin*")) {
        $env:PATH = "$CargoBin;$env:PATH"
    }

    Write-Host "== Second Sight Doctor ==" -ForegroundColor Cyan

    # 1. Toolchain
    $HasCargo = $null -ne (Get-Command cargo -ErrorAction SilentlyContinue)
    $HasNode = $null -ne (Get-Command node -ErrorAction SilentlyContinue)
    $HasNpm = $null -ne (Get-Command npm -ErrorAction SilentlyContinue)
    Report-Check "toolchain" ($HasCargo -and $HasNode -and $HasNpm) "cargo, node e npm verificados"

    if (-not $SkipCargoChecks -and $HasCargo) {
        # 2. cargo fmt --check
        & cargo fmt --all -- --check
        Report-Check "cargo_fmt" ($LASTEXITCODE -eq 0) "formatacao Rust"

        # 3. cargo clippy --locked
        & cargo clippy --workspace --all-targets --locked -- -D warnings
        Report-Check "cargo_clippy" ($LASTEXITCODE -eq 0) "lint Rust (-D warnings)"
    }

    # 4. npm run typecheck
    if ($HasNpm -and (Test-Path (Join-Path $RepoRoot "node_modules"))) {
        & npm run typecheck
        Report-Check "npm_typecheck" ($LASTEXITCODE -eq 0) "checagem de tipos TypeScript"
    } else {
        Report-Check "npm_typecheck" $false "node_modules ausente; execute scripts/bootstrap.ps1"
    }

    # 5. Isolamento do crate second-sight-visual-spike (desligado por padrao)
    $TauriCargo = Get-Content (Join-Path $RepoRoot "src-tauri\Cargo.toml") -Raw
    $VisualSpikeIsolated = ($TauriCargo -match 'default\s*=\s*\[\s*\]') -and ($TauriCargo -match 'visual_spike\s*=\s*\["dep:second-sight-visual-spike"\]')
    Report-Check "visual_spike_isolated" $VisualSpikeIsolated "feature visual_spike desligada por padrao (ADR-004)"

    # 6. Zero chamadas de rede/HTTP no frontend (toda a arvore src/, exceto testes)
    $NetHits = @()
    $SrcDir = Join-Path $RepoRoot "src"
    if (Test-Path $SrcDir) {
        $ProdFiles = Get-ChildItem -Path $SrcDir -Recurse -Include *.ts,*.tsx |
            Where-Object { $_.Name -notlike "*.test.ts" -and $_.Name -notlike "*.test.tsx" }
        foreach ($File in $ProdFiles) {
            $MatchesFound = Select-String -Path $File.FullName -Pattern '\bfetch\s*\(|\bWebSocket\b|\bXMLHttpRequest\b|\bEventSource\b|\bsendBeacon\b|\baxios\b' -ErrorAction SilentlyContinue
            if ($MatchesFound) {
                $NetHits += $MatchesFound
            }
        }
    }
    Report-Check "network_zero_frontend" ($NetHits.Count -eq 0) ("ocorrencias de rede no frontend: {0}" -f $NetHits.Count)

    # 7. Configuracao NSIS per-user sem admin
    $TauriConf = Get-Content (Join-Path $RepoRoot "src-tauri\tauri.conf.json") -Raw | ConvertFrom-Json
    $PerUser = ($TauriConf.bundle.windows.nsis.installMode -eq "currentUser")
    Report-Check "packaging_per_user" $PerUser "NSIS installMode=currentUser (sem UAC/admin)"

    if ($Failures -gt 0) {
        Write-Host ("Doctor finalizado com {0} falha(s)." -f $Failures) -ForegroundColor Red
        exit 1
    }
    Write-Host "Doctor finalizado com PASS em todos os checks." -ForegroundColor Green
} finally {
    Pop-Location
}
