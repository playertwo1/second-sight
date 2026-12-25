# Second Sight - Empacotamento Windows per-user sem admin e manifesto SHA-256
# NAO assina binarios e NAO publica releases automaticamente.

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot

try {
    $CargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
    if ((Test-Path $CargoBin) -and ($env:PATH -notlike "*$CargoBin*")) {
        $env:PATH = "$CargoBin;$env:PATH"
    }

    $TauriConf = Get-Content (Join-Path $RepoRoot "src-tauri\tauri.conf.json") -Raw | ConvertFrom-Json
    $Version = [string]$TauriConf.version
    $OutDir = Join-Path $RepoRoot "dist-release"

    # Limpa artefatos antigos antes de copiar apenas os deste build
    if (Test-Path $OutDir) {
        Remove-Item -Path (Join-Path $OutDir "*") -Recurse -Force
    } else {
        New-Item -ItemType Directory -Path $OutDir | Out-Null
    }

    Write-Host ("== Second Sight Package v{0} (per-user, sem assinatura) ==" -f $Version) -ForegroundColor Cyan

    # 1. Build frontend
    & npm run build
    if ($LASTEXITCODE -ne 0) {
        Write-Host "[FAIL] npm run build falhou" -ForegroundColor Red
        exit $LASTEXITCODE
    }

    # 2. Bundle Tauri NSIS quando npx tauri estiver disponivel localmente; caso contrario, release com custom-protocol
    $LocalTauriBin = Join-Path $RepoRoot "node_modules\.bin\tauri.cmd"
    $HasNpx = $null -ne (Get-Command npx -ErrorAction SilentlyContinue)
    $HasLocalTauri = (Test-Path $LocalTauriBin) -or ($null -ne (Get-Command tauri -ErrorAction SilentlyContinue))

    if ($HasNpx -and $HasLocalTauri) {
        Write-Host "Gerando bundle Tauri NSIS per-user (npx --no-install tauri build --bundles nsis)..." -ForegroundColor Cyan
        & npx --no-install tauri build --bundles nsis -- --locked
        if ($LASTEXITCODE -ne 0) {
            Write-Host "[FAIL] tauri build falhou" -ForegroundColor Red
            exit $LASTEXITCODE
        }
    } else {
        Write-Host "Compilando binario release com dist embutido (cargo build --release --locked -p second-sight --features tauri/custom-protocol)..." -ForegroundColor Cyan
        & cargo build --release --locked -p second-sight --features tauri/custom-protocol
        if ($LASTEXITCODE -ne 0) {
            Write-Host "[FAIL] cargo build --release falhou" -ForegroundColor Red
            exit $LASTEXITCODE
        }
    }

    $TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $RepoRoot "target" }
    $ManifestPath = Join-Path $OutDir ("second-sight-{0}.sha256" -f $Version)
    $HashLines = @()

    $BinPath = Join-Path $TargetDir "release\second-sight.exe"
    if (Test-Path $BinPath) {
        $Hash = Get-FileHash -Path $BinPath -Algorithm SHA256
        $DestBin = Join-Path $OutDir ("second-sight-{0}-x64.exe" -f $Version)
        Copy-Item -Path $BinPath -Destination $DestBin -Force
        $HashLines += ("{0}  {1}" -f $Hash.Hash.ToLowerInvariant(), (Split-Path -Leaf $DestBin))
    }

    $NsisDir = Join-Path $TargetDir "release\bundle\nsis"
    if (Test-Path $NsisDir) {
        Get-ChildItem -Path $NsisDir -Filter ("*{0}*setup.exe" -f $Version) | ForEach-Object {
            $Hash = Get-FileHash -Path $_.FullName -Algorithm SHA256
            $DestNsis = Join-Path $OutDir $_.Name
            Copy-Item -Path $_.FullName -Destination $DestNsis -Force
            $HashLines += ("{0}  {1}" -f $Hash.Hash.ToLowerInvariant(), $_.Name)
        }
    }

    if ($HashLines.Count -eq 0) {
        Write-Host "[FAIL] Nenhum artefato de release encontrado para hash SHA-256" -ForegroundColor Red
        exit 1
    }

    Set-Content -Path $ManifestPath -Value ($HashLines -join "`r`n") -Encoding ASCII
    Write-Host ("[PASS] Manifesto SHA-256 gerado: {0}" -f $ManifestPath) -ForegroundColor Green
} finally {
    Pop-Location
}
