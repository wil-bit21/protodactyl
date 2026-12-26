$ErrorActionPreference = "Continue"

$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoAdapter = (Resolve-Path (Join-Path $here "..\..\adapters\flutter")).Path
$protodactyl = if ($env:PROTODACTYL_BIN) { $env:PROTODACTYL_BIN } else { "protodactyl" }
$flutter = if ($env:PROTODACTYL_FLUTTER) { $env:PROTODACTYL_FLUTTER } else { "flutter" }
$env:FLUTTER_SUPPRESS_ANALYTICS = "true"
$env:CI = "1"

$work = Join-Path ([System.IO.Path]::GetTempPath()) ("protodactyl e2e flutter " + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $work -ErrorAction Stop | Out-Null
Write-Host "e2e work folder: $work"
$app = Join-Path $work "examples\flutter"

function Invoke-Step {
  param([string]$What, [scriptblock]$Block)
  & $Block
  if ($LASTEXITCODE -ne 0) { throw "$What failed with exit code $LASTEXITCODE" }
}

function Copy-Tree {
  param([string]$From, [string]$To)
  New-Item -ItemType Directory -Path $To -Force | Out-Null
  & robocopy $From $To /E /XD .dart_tool build .protodactyl /NFL /NDL /NJH /NJS /NP | Out-Null
  if ($LASTEXITCODE -ge 8) { throw "robocopy failed with exit code $LASTEXITCODE" }
  $global:LASTEXITCODE = 0
}

try {
  Copy-Tree $here $app
  $adapter = Join-Path $work "adapters\flutter"
  Copy-Tree $repoAdapter $adapter
  Remove-Item -Force (Join-Path $adapter "pubspec.lock") -ErrorAction SilentlyContinue

  Set-Location $app
  Invoke-Step "pub get" { & $flutter pub get --suppress-analytics }

  $cleanJson = Join-Path $work "clean.json"
  & $protodactyl compare --all --target flutter --json | Out-File -Encoding utf8 $cleanJson
  if ($LASTEXITCODE -ne 0) {
    Get-Content $cleanJson
    throw "clean compare exited $LASTEXITCODE, expected 0"
  }
  Invoke-Step "clean check" { node e2e/check.mjs clean $cleanJson }
  Write-Host "clean compare: ok"

  Invoke-Step "scaffold" { & $protodactyl scaffold flutter promo-banner --json | Out-File -Encoding utf8 (Join-Path $work "scaffold.json") }
  Invoke-Step "fill scaffold" { node e2e/fill-scaffold.mjs test/protodactyl/promo_banner_protodactyl_test.dart PromoBanner package:protodactyl_example_flutter/app.dart package:protodactyl_example_flutter/promo.dart }
  Invoke-Step "analyze" { & $flutter analyze --suppress-analytics }
  Invoke-Step "smoke test" { & $flutter test --suppress-analytics }
  $importJson = Join-Path $work "import.json"
  Invoke-Step "import" { & $protodactyl import flutter promo-banner --json | Out-File -Encoding utf8 $importJson }
  Invoke-Step "import check" { node e2e/check.mjs import $importJson }
  Invoke-Step "validate" { & $protodactyl validate --json | Out-Null }
  $promoPng = Join-Path $work "promo.png"
  Invoke-Step "render" { & $protodactyl render promo-banner --out $promoPng --json | Out-Null }
  if (-not (Test-Path $promoPng) -or (Get-Item $promoPng).Length -eq 0) { throw "render wrote no png" }
  Write-Host "import round trip: ok"

  Invoke-Step "git apply" { git apply e2e/inject-bug.patch }

  $bugJson = Join-Path $work "bug.json"
  & $protodactyl compare login --target flutter --json | Out-File -Encoding utf8 $bugJson
  if ($LASTEXITCODE -ne 3) {
    Get-Content $bugJson
    throw "bug compare exited $LASTEXITCODE, expected 3"
  }
  Invoke-Step "bug check" { node e2e/check.mjs bug $bugJson }
  Write-Host "bug compare: ok"
} finally {
  Set-Location $here
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
