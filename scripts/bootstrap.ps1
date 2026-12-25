# Second Sight - Bootstrap de ambiente local (Windows 11 x64, sem admin)
# Idempotente: verifica pre-requisitos, instala deps npm e valida workspace Cargo.

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot

try {
    $CargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
    if ((Test-Path $CargoBin) -and ($env:PATH -notlike "*$CargoBin*")) {
        $env:PATH = "$CargoBin;$env:PATH"
    }

    Write-Host "== Second Sight Bootstrap ==" -ForegroundColor Cyan

    # 1. Windows 11 / OS check
    $Os = [System.Environment]::OSVersion
    if ($Os.Platform -eq [System.PlatformID]::Win32NT) {
        $Build = $Os.Version.Build
        if ($Build -ge 22000) {
            Write-Host ("[PASS] Windows 11 detectado (build {0})" -f $Build) -ForegroundColor Green
        } else {
            Write-Host ("[WARN] Windows detectado abaixo do alvo Windows 11 (build {0}; recomendado >= 22000)" -f $Build) -ForegroundColor Yellow
        }
    } else {
        Write-Host "[FAIL] Plataforma nao suportada (requer Windows 11 x64)" -ForegroundColor Red
        exit 1
    }

    # 2. Rust / Cargo
    if (Get-Command cargo -ErrorAction SilentlyContinue) {
        $CargoVer = (& cargo --version)
        Write-Host ("[PASS] Cargo disponivel: {0}" -f $CargoVer) -ForegroundColor Green
    } else {
        Write-Host "[FAIL] Cargo nao encontrado no PATH" -ForegroundColor Red
        exit 1
    }

    # 3. Node / npm
    if ((Get-Command node -ErrorAction SilentlyContinue) -and (Get-Command npm -ErrorAction SilentlyContinue)) {
        $NodeVer = (& node --version)
        $NpmVer = (& npm --version)
        Write-Host ("[PASS] Node {0} / npm {1}" -f $NodeVer, $NpmVer) -ForegroundColor Green
    } else {
        Write-Host "[FAIL] Node.js ou npm nao encontrados no PATH" -ForegroundColor Red
        exit 1
    }

    # 4. WebView2 Runtime check (registry, sem admin)
    $Wv2Keys = @(
        "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        "HKCU:\Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
    )
    $Wv2Found = $false
    foreach ($Key in $Wv2Keys) {
        if (Test-Path $Key) {
            $Wv2Found = $true
            break
        }
    }
    if ($Wv2Found) {
        Write-Host "[PASS] Microsoft Edge WebView2 Runtime detectado" -ForegroundColor Green
    } else {
        Write-Host "[WARN] WebView2 Runtime nao detectado no registro padrao" -ForegroundColor Yellow
    }

    # 5. npm ci idempotente
    Write-Host "Instalando dependencias npm (npm ci)..." -ForegroundColor Cyan
    & npm ci --prefer-offline
    if ($LASTEXITCODE -ne 0) {
        Write-Host "[FAIL] npm ci falhou" -ForegroundColor Red
        exit $LASTEXITCODE
    }
    Write-Host "[PASS] Dependencias npm instaladas" -ForegroundColor Green

    # 6. Cargo check workspace --locked
    Write-Host "Validando workspace Rust (cargo check --workspace --locked)..." -ForegroundColor Cyan
    & cargo check --workspace --locked
    if ($LASTEXITCODE -ne 0) {
        Write-Host "[FAIL] cargo check --workspace --locked falhou" -ForegroundColor Red
        exit $LASTEXITCODE
    }
    Write-Host "[PASS] Workspace Rust verificado com sucesso" -ForegroundColor Green
} finally {
    Pop-Location
}
