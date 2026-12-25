<#
.SYNOPSIS
  Gera SBOM CycloneDX 1.5 JSON deterministica a partir de Cargo.lock e package-lock.json.
.DESCRIPTION
  Le exclusivamente os lockfiles reais do repositorio (sem rede e sem alterar lockfiles)
  e grava o inventario de componentes Rust (pkg:cargo/...) e npm (pkg:npm/...) no formato
  CycloneDX 1.5 JSON em docs/security/sbom-mvp.json.
#>
[CmdletBinding()]
param(
  [string]$RepoRoot = "",
  [string]$OutputPath = ""
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

if ([string]::IsNullOrWhiteSpace($RepoRoot)) {
  $scriptDir = if (-not [string]::IsNullOrWhiteSpace($PSScriptRoot)) {
    $PSScriptRoot
  } elseif (-not [string]::IsNullOrWhiteSpace($MyInvocation.MyCommand.Path)) {
    Split-Path -Parent $MyInvocation.MyCommand.Path
  } else {
    (Get-Location).Path
  }
  $RepoRoot = (Resolve-Path (Join-Path $scriptDir "..")).Path
}

if ([string]::IsNullOrWhiteSpace($OutputPath)) {
  $OutputPath = Join-Path $RepoRoot "docs\security\sbom-mvp.json"
}

$cargoLockPath = Join-Path $RepoRoot "Cargo.lock"
$npmLockPath = Join-Path $RepoRoot "package-lock.json"

if (-not (Test-Path $cargoLockPath)) {
  throw "Cargo.lock nao encontrado em: $cargoLockPath"
}
if (-not (Test-Path $npmLockPath)) {
  throw "package-lock.json nao encontrado em: $npmLockPath"
}

function ConvertTo-NpmPurl {
  param(
    [Parameter(Mandatory = $true)][string]$Name,
    [Parameter(Mandatory = $true)][string]$Version
  )
  # CycloneDX / Package URL spec: '@' em escopos npm e codificado como '%40'.
  if ($Name.StartsWith("@")) {
    $parts = $Name.Substring(1).Split("/", 2)
    $encoded = "%40" + $parts[0] + "/" + $parts[1]
  } else {
    $encoded = $Name
  }
  return "pkg:npm/$encoded@$Version"
}

function Get-CargoComponents {
  param([Parameter(Mandatory = $true)][string]$Path)

  $lines = Get-Content -Path $Path -Encoding UTF8
  $components = New-Object System.Collections.Generic.List[object]
  $current = $null

  foreach ($line in $lines) {
    if ($line -eq "[[package]]") {
      if ($null -ne $current -and $current.ContainsKey("name") -and $current.ContainsKey("version")) {
        $components.Add($current)
      }
      $current = @{}
      continue
    }
    if ($null -eq $current) {
      continue
    }
    if ($line -match '^name\s*=\s*"([^"]+)"$') {
      $current["name"] = $Matches[1]
    } elseif ($line -match '^version\s*=\s*"([^"]+)"$') {
      $current["version"] = $Matches[1]
    } elseif ($line -match '^source\s*=\s*"([^"]+)"$') {
      $current["source"] = $Matches[1]
    } elseif ($line -match '^checksum\s*=\s*"([0-9a-fA-F]{64})"$') {
      $current["checksum"] = $Matches[1].ToLowerInvariant()
    }
  }
  if ($null -ne $current -and $current.ContainsKey("name") -and $current.ContainsKey("version")) {
    $components.Add($current)
  }

  $result = New-Object System.Collections.Generic.List[object]
  $seen = New-Object "System.Collections.Generic.HashSet[string]"

  foreach ($pkg in $components) {
    $name = [string]$pkg["name"]
    $version = [string]$pkg["version"]
    $isLocal = -not $pkg.ContainsKey("source")
    $purl = "pkg:cargo/$name@$version"
    if (-not $seen.Add($purl)) {
      continue
    }

    $comp = [ordered]@{
      type      = if ($isLocal) { "application" } else { "library" }
      "bom-ref" = $purl
      name      = $name
      version   = $version
      purl      = $purl
      scope     = "required"
    }

    if ($pkg.ContainsKey("checksum")) {
      $comp["hashes"] = @(
        [ordered]@{
          alg     = "SHA-256"
          content = [string]$pkg["checksum"]
        }
      )
    }

    $props = New-Object System.Collections.Generic.List[object]
    $props.Add([ordered]@{ name = "second-sight:ecosystem"; value = "cargo" })
    $props.Add([ordered]@{ name = "second-sight:origin"; value = if ($isLocal) { "workspace" } else { "registry" } })
    $comp["properties"] = $props.ToArray()

    $result.Add($comp)
  }

  return $result
}

function Get-NpmComponents {
  param([Parameter(Mandatory = $true)][string]$Path)

  $raw = Get-Content -Path $Path -Raw -Encoding UTF8
  # Windows PowerShell 5.1 ConvertFrom-Json rejeita a chave "" de package-lock.json v3.
  if ($PSVersionTable.PSVersion.Major -ge 7) {
    $json = $raw | ConvertFrom-Json -AsHashtable
  } else {
    Add-Type -AssemblyName System.Web.Extensions
    $serializer = New-Object System.Web.Script.Serialization.JavaScriptSerializer
    $serializer.MaxJsonLength = [int]::MaxValue
    $json = $serializer.DeserializeObject($raw)
  }

  if (-not $json.ContainsKey("packages")) {
    throw "package-lock.json sem campo 'packages' (lockfileVersion >= 2 esperado)."
  }

  $packages = $json["packages"]
  $result = New-Object System.Collections.Generic.List[object]
  $seen = New-Object "System.Collections.Generic.HashSet[string]"

  foreach ($key in $packages.Keys) {
    if ([string]::IsNullOrEmpty($key)) {
      continue
    }
    $pkg = $packages[$key]
    if ($null -eq $pkg -or -not $pkg.ContainsKey("version") -or [string]::IsNullOrWhiteSpace([string]$pkg["version"])) {
      continue
    }

    $marker = "node_modules/"
    $lastIdx = $key.LastIndexOf($marker)
    $name = if ($lastIdx -ge 0) { $key.Substring($lastIdx + $marker.Length) } else { $key }
    $version = [string]$pkg["version"]
    $purl = ConvertTo-NpmPurl -Name $name -Version $version
    if (-not $seen.Add($purl)) {
      continue
    }

    $isDev = $pkg.ContainsKey("dev") -and [bool]$pkg["dev"]
    $isOptional = $pkg.ContainsKey("optional") -and [bool]$pkg["optional"]

    $scope = if ($isOptional) { "optional" } elseif ($isDev) { "excluded" } else { "required" }

    $comp = [ordered]@{
      type      = "library"
      "bom-ref" = $purl
      name      = $name
      version   = $version
      purl      = $purl
      scope     = $scope
    }

    if ($pkg.ContainsKey("license") -and $pkg["license"] -is [string] -and -not [string]::IsNullOrWhiteSpace([string]$pkg["license"])) {
      $comp["licenses"] = @(
        [ordered]@{
          expression = [string]$pkg["license"]
        }
      )
    }

    $props = New-Object System.Collections.Generic.List[object]
    $props.Add([ordered]@{ name = "second-sight:ecosystem"; value = "npm" })
    $props.Add([ordered]@{ name = "second-sight:dev"; value = if ($isDev) { "true" } else { "false" } })
    $comp["properties"] = $props.ToArray()

    $result.Add($comp)
  }

  return $result
}

$cargoComponents = Get-CargoComponents -Path $cargoLockPath
$npmComponents = Get-NpmComponents -Path $npmLockPath

$allComponents = New-Object System.Collections.Generic.List[object]
foreach ($c in $cargoComponents) { $allComponents.Add($c) }
foreach ($c in $npmComponents) { $allComponents.Add($c) }
$sortedArray = $allComponents.ToArray()
[Array]::Sort(
  $sortedArray,
  [System.Comparison[object]]{
    param($a, $b)
    [System.StringComparer]::Ordinal.Compare([string]$a["purl"], [string]$b["purl"])
  }
)
$allComponents = $sortedArray

$rootPkg = Get-Content -Path (Join-Path $RepoRoot "package.json") -Raw -Encoding UTF8 | ConvertFrom-Json
$appVersion = [string]$rootPkg.version

$deterministicTimestamp = "2026-12-25T00:00:00Z"
try {
  $gitTs = (& git -C $RepoRoot log -1 --format=%cI 2>$null | Select-Object -First 1)
  if (-not [string]::IsNullOrWhiteSpace($gitTs)) {
    $deterministicTimestamp = [DateTimeOffset]::Parse($gitTs).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
  }
} catch {
  # Mantem fallback deterministico caso git nao esteja disponivel.
}

$sbom = [ordered]@{
  bomFormat    = "CycloneDX"
  specVersion  = "1.5"
  version      = 1
  metadata     = [ordered]@{
    timestamp = $deterministicTimestamp
    tools     = @(
      [ordered]@{
        vendor  = "Second Sight"
        name    = "scripts/generate-sbom.ps1"
        version = "1.0.0"
      }
    )
    component = [ordered]@{
      type      = "application"
      "bom-ref" = "pkg:generic/second-sight@$appVersion"
      name      = "second-sight"
      version   = $appVersion
      licenses  = @(
        [ordered]@{
          expression = "MIT"
        }
      )
    }
    properties = @(
      [ordered]@{ name = "second-sight:source-cargo-lock"; value = "Cargo.lock" },
      [ordered]@{ name = "second-sight:source-npm-lock"; value = "package-lock.json" },
      [ordered]@{ name = "second-sight:cargo-components"; value = [string]$cargoComponents.Count },
      [ordered]@{ name = "second-sight:npm-components"; value = [string]$npmComponents.Count },
      [ordered]@{ name = "second-sight:total-components"; value = [string]$allComponents.Count }
    )
  }
  components   = $allComponents
}

$outDir = Split-Path -Parent $OutputPath
if (-not (Test-Path $outDir)) {
  New-Item -ItemType Directory -Path $outDir -Force | Out-Null
}

$jsonText = $sbom | ConvertTo-Json -Depth 8
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText($OutputPath, $jsonText + "`n", $utf8NoBom)

Write-Output "SBOM gerada: $OutputPath"
Write-Output "Componentes Cargo: $($cargoComponents.Count)"
Write-Output "Componentes npm:   $($npmComponents.Count)"
Write-Output "Total componentes: $($allComponents.Count)"
