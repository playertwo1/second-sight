# Second Sight - Execucao local em modo usuario (sem elevacao)
param(
    [switch]$Dev
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot

try {
    $CargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
    if ((Test-Path $CargoBin) -and ($env:PATH -notlike "*$CargoBin*")) {
        $env:PATH = "$CargoBin;$env:PATH"
    }

    # Garante aviso se executado elevado (app deve rodar em modo usuario padrao)
    $Identity = [System.Security.Principal.WindowsIdentity]::GetCurrent()
    $Principal = New-Object System.Security.Principal.WindowsPrincipal($Identity)
    if ($Principal.IsInRole([System.Security.Principal.WindowsBuiltInRole]::Administrator)) {
        Write-Host "[WARN] Executando como Administrador. Recomenda-se rodar em modo usuario padrao." -ForegroundColor Yellow
    } else {
        Write-Host "[PASS] Modo usuario padrao confirmado (sem elevacao)." -ForegroundColor Green
    }

    if ($Dev) {
        Write-Host "Iniciando Second Sight em modo dev (npx tauri dev)..." -ForegroundColor Cyan
        & npx tauri dev
        exit $LASTEXITCODE
    }

    Write-Host "Construindo frontend (npm run build)..." -ForegroundColor Cyan
    & npm run build
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }

    Write-Host "Iniciando aplicativo local (cargo run --locked -p second-sight --features tauri/custom-protocol)..." -ForegroundColor Cyan
    & cargo run --locked -p second-sight --features tauri/custom-protocol
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
