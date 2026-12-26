$ErrorActionPreference = "Continue"

$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoAdapter = (Resolve-Path (Join-Path $here "..\..\adapters\react-native")).Path
$protodactyl = if ($env:PROTODACTYL_BIN) { $env:PROTODACTYL_BIN } else { "protodactyl" }
$port = if ($env:PROTODACTYL_E2E_PORT) { $env:PROTODACTYL_E2E_PORT } else { "8081" }
$url = "http://127.0.0.1:$port"
$env:EXPO_NO_TELEMETRY = "1"
$env:EXPO_PUBLIC_PROTODACTYL = "1"
$env:CI = "1"

$work = Join-Path ([System.IO.Path]::GetTempPath()) ("protodactyl-expo-e2e-" + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $work -ErrorAction Stop | Out-Null
$app = Join-Path $work "examples\expo"
$script:serve = $null

function Invoke-Step {
  param([string]$What, [scriptblock]$Block)
  & $Block
  if ($LASTEXITCODE -ne 0) { throw "$What failed with exit code $LASTEXITCODE" }
}

function Copy-Tree {
  param([string]$From, [string]$To)
  New-Item -ItemType Directory -Path $To -Force | Out-Null
  & robocopy $From $To /E /XD node_modules dist .expo .protodactyl /NFL /NDL /NJH /NJS /NP | Out-Null
  if ($LASTEXITCODE -ge 8) { throw "robocopy failed with exit code $LASTEXITCODE" }
  $global:LASTEXITCODE = 0
}

function Stop-Server {
  if ($script:serve) {
    & taskkill /T /F /PID $script:serve.Id 2>&1 | Out-Null
    $script:serve = $null
    $global:LASTEXITCODE = 0
  }
}

function Start-Server {
  $log = Join-Path $work "serve.log"
  $script:serve = Start-Process -FilePath "cmd.exe" `
    -ArgumentList "/c", "npx --no-install serve -s -l $port dist" `
    -WorkingDirectory $app -WindowStyle Hidden -PassThru `
    -RedirectStandardOutput $log -RedirectStandardError (Join-Path $work "serve.err")
  for ($i = 0; $i -lt 60; $i++) {
    try {
      Invoke-WebRequest -Uri "$url/home" -UseBasicParsing -TimeoutSec 2 | Out-Null
      return
    } catch {
      Start-Sleep -Seconds 1
    }
  }
  throw "serve did not start on port $port"
}

try {
  Copy-Tree $here $app
  Copy-Tree $repoAdapter (Join-Path $work "adapters\react-native")

  Push-Location (Join-Path $work "adapters\react-native")
  Invoke-Step "adapter npm ci" { npm ci --no-audit --no-fund }
  Invoke-Step "adapter build" { npm run build }
  Pop-Location

  Set-Location $app
  Invoke-Step "npm ci" { npm ci --no-audit --no-fund }
  Invoke-Step "expo export" { npx expo export --platform web }
  Start-Server

  $cleanJson = Join-Path $work "clean.json"
  & $protodactyl compare --all --target rn --url $url --json | Out-File -Encoding utf8 $cleanJson
  if ($LASTEXITCODE -ne 0) {
    Get-Content $cleanJson
    throw "clean compare exited $LASTEXITCODE, expected 0"
  }
  Invoke-Step "clean check" { node e2e/check.mjs clean $cleanJson }
  Write-Host "clean compare: ok"

  Stop-Server
  Invoke-Step "git apply" { git apply e2e/inject-bug.patch }
  Invoke-Step "expo export (bug)" { npx expo export --platform web }
  Start-Server

  $bugJson = Join-Path $work "bug.json"
  & $protodactyl compare login --target rn --url $url --json | Out-File -Encoding utf8 $bugJson
  if ($LASTEXITCODE -ne 3) {
    Get-Content $bugJson
    throw "bug compare exited $LASTEXITCODE, expected 3"
  }
  Invoke-Step "bug check" { node e2e/check.mjs bug $bugJson }
  Write-Host "bug compare: ok"
} finally {
  Stop-Server
  Set-Location $here
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
