$ErrorActionPreference = "Continue"

$absent = @()
if (-not $env:ANDROID_HOME) { $absent += "ANDROID_HOME" }
foreach ($tool in @("node", "git")) {
  if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { $absent += $tool }
}
$javaHome = $env:JAVA_HOME -and ((Test-Path (Join-Path $env:JAVA_HOME "bin\java.exe")) -or (Test-Path (Join-Path $env:JAVA_HOME "bin/java")))
if (-not (Get-Command java -ErrorAction SilentlyContinue) -and -not $javaHome) { $absent += "java" }
if ($absent.Count -gt 0) {
  Write-Host ("e2e needs these, which are missing: " + ($absent -join " "))
  exit 1
}

$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$repoAdapter = (Resolve-Path (Join-Path $here "..\..\adapters\compose")).Path
$protodactyl = if ($env:PROTODACTYL_BIN) { $env:PROTODACTYL_BIN } else { "protodactyl" }

$work = Join-Path ([System.IO.Path]::GetTempPath()) ("protodactyl e2e compose " + [guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $work -ErrorAction Stop | Out-Null
Write-Host "e2e work folder: $work"
$app = Join-Path $work "examples\compose"

function Invoke-Step {
  param([string]$What, [scriptblock]$Block)
  & $Block
  if ($LASTEXITCODE -ne 0) { throw "$What failed with exit code $LASTEXITCODE" }
}

function Copy-Tree {
  param([string]$From, [string]$To)
  New-Item -ItemType Directory -Path $To -Force | Out-Null
  & robocopy $From $To /E /XD .gradle .kotlin build .protodactyl /XF local.properties /NFL /NDL /NJH /NJS /NP | Out-Null
  if ($LASTEXITCODE -ge 8) { throw "robocopy failed with exit code $LASTEXITCODE" }
  $global:LASTEXITCODE = 0
}

function Invoke-CleanCompare {
  param([string]$Out)
  & $protodactyl compare --all --target compose --json | Out-File -Encoding utf8 $Out
  if ($LASTEXITCODE -ne 0) {
    Get-Content $Out
    throw "clean compare exited $LASTEXITCODE, expected 0"
  }
  Invoke-Step "clean check" { node e2e/check.mjs clean $Out }
}

try {
  Copy-Tree $here $app
  Copy-Tree $repoAdapter (Join-Path $work "adapters\compose")

  Set-Location $app

  $timer = [System.Diagnostics.Stopwatch]::StartNew()
  Invoke-CleanCompare (Join-Path $work "clean.json")
  Write-Host ("clean compare: ok ({0}s)" -f [int]$timer.Elapsed.TotalSeconds)

  $timer.Restart()
  Invoke-CleanCompare (Join-Path $work "clean-again.json")
  Write-Host ("second clean compare: ok ({0}s)" -f [int]$timer.Elapsed.TotalSeconds)

  Invoke-Step "scaffold" { & $protodactyl scaffold compose promo-banner --json | Out-File -Encoding utf8 (Join-Path $work "scaffold.json") }
  Invoke-Step "fill scaffold" { node e2e/fill-scaffold.mjs app/src/test/kotlin/protodactyl/PromoBannerProtodactylTest.kt PromoBanner }
  Invoke-Step "smoke test" { & .\gradlew.bat :app:testDebugUnitTest --console=plain }
  $importJson = Join-Path $work "import.json"
  Invoke-Step "import" { & $protodactyl import compose promo-banner --json | Out-File -Encoding utf8 $importJson }
  Invoke-Step "import check" { node e2e/check.mjs import $importJson }
  Invoke-Step "validate" { & $protodactyl validate --json | Out-Null }
  $promoPng = Join-Path $work "promo.png"
  Invoke-Step "render" { & $protodactyl render promo-banner --out $promoPng --json | Out-Null }
  if (-not (Test-Path $promoPng) -or (Get-Item $promoPng).Length -eq 0) { throw "render wrote no png" }
  Write-Host "import round trip: ok"

  Invoke-Step "git apply" { git apply e2e/inject-bug.patch }

  $bugJson = Join-Path $work "bug.json"
  & $protodactyl compare login --target compose --json | Out-File -Encoding utf8 $bugJson
  if ($LASTEXITCODE -ne 3) {
    Get-Content $bugJson
    throw "bug compare exited $LASTEXITCODE, expected 3"
  }
  Invoke-Step "bug check" { node e2e/check.mjs bug $bugJson }
  Write-Host "bug compare: ok"

  Invoke-Step "git apply -R" { git apply -R e2e/inject-bug.patch }
  $revertedJson = Join-Path $work "reverted.json"
  & $protodactyl compare login --target compose --json | Out-File -Encoding utf8 $revertedJson
  if ($LASTEXITCODE -ne 0) {
    Get-Content $revertedJson
    throw "compare after reverting the bug exited $LASTEXITCODE, expected 0"
  }
  Write-Host "revert compare: ok"

  Invoke-Step "git apply colour" { git apply e2e/inject-colour-bug.patch }
  $colourJson = Join-Path $work "colour-bug.json"
  & $protodactyl compare login --target compose --json | Out-File -Encoding utf8 $colourJson
  if ($LASTEXITCODE -ne 3) {
    Get-Content $colourJson
    throw "colour bug compare exited $LASTEXITCODE, expected 3"
  }
  Invoke-Step "colour bug check" { node e2e/check.mjs colour-bug $colourJson }
  Write-Host "colour bug compare: ok"
  Invoke-Step "git apply -R colour" { git apply -R e2e/inject-colour-bug.patch }
} finally {
  if (Test-Path (Join-Path $app "gradlew.bat")) {
    Set-Location $app
    & .\gradlew.bat --stop | Out-Null
  }
  Set-Location $here
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
  if (Test-Path $work) { Write-Host "warning: could not remove $work" }
  $global:LASTEXITCODE = 0
}
