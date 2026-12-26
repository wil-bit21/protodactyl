& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $repo = if ($env:PROTODACTYL_REPO) { $env:PROTODACTYL_REPO } else { 'OWNER/protodactyl' }
    $version = if ($env:PROTODACTYL_VERSION) { $env:PROTODACTYL_VERSION.TrimStart('v') } else { 'latest' }
    $installDir = if ($env:PROTODACTYL_INSTALL_DIR) { $env:PROTODACTYL_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'Programs\protodactyl' }
    $base = if ($env:PROTODACTYL_DOWNLOAD_URL) { $env:PROTODACTYL_DOWNLOAD_URL }
    elseif ($version -eq 'latest') { "https://github.com/$repo/releases/latest/download" }
    else { "https://github.com/$repo/releases/download/v$version" }

    $archive = 'protodactyl-x86_64-pc-windows-msvc.zip'
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ('protodactyl-' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force $tmp | Out-Null

    try {
        Write-Host 'Downloading protodactyl for Windows'
        $zip = Join-Path $tmp $archive
        $sums = Join-Path $tmp 'SHA256SUMS'
        Invoke-WebRequest -UseBasicParsing "$base/$archive" -OutFile $zip
        Invoke-WebRequest -UseBasicParsing "$base/SHA256SUMS" -OutFile $sums

        $entry = Get-Content $sums | Where-Object { $_ -match "\s\*?$([regex]::Escape($archive))$" } | Select-Object -First 1
        if (-not $entry) { throw "no checksum published for $archive" }
        $expected = ($entry -split '\s+')[0]
        if ((Get-FileHash -Algorithm SHA256 $zip).Hash -ne $expected) { throw "checksum mismatch for $archive" }

        Expand-Archive -Force $zip -DestinationPath $tmp
        New-Item -ItemType Directory -Force $installDir | Out-Null
        $exe = Join-Path $installDir 'protodactyl.exe'
        try { Copy-Item -Force (Join-Path $tmp 'protodactyl.exe') $exe }
        catch { throw "could not replace $exe. Stop any running 'protodactyl serve' and try again." }

        $installed = & $exe --version
        if ($LASTEXITCODE -ne 0) { throw 'protodactyl was installed but does not run on this system' }
        Write-Host "Installed $installed to $installDir" -ForegroundColor Green

        if (-not $env:PROTODACTYL_NO_SKILL) {
            $skills = 'protodactyl', 'protodactyl-mockup', 'protodactyl-build', 'protodactyl-check', 'protodactyl-import'
            foreach ($skill in $skills) {
                Invoke-WebRequest -UseBasicParsing "$base/$skill.SKILL.md" -OutFile (Join-Path $tmp "$skill.SKILL.md")
            }
            foreach ($agent in '.claude', '.codex') {
                $agentDir = Join-Path $env:USERPROFILE $agent
                if (Test-Path $agentDir) {
                    foreach ($skill in $skills) {
                        $skillDir = Join-Path $agentDir "skills\$skill"
                        New-Item -ItemType Directory -Force $skillDir | Out-Null
                        Copy-Item -Force (Join-Path $tmp "$skill.SKILL.md") (Join-Path $skillDir 'SKILL.md')
                    }
                    Write-Host "Added the protodactyl skills to $agentDir\skills"
                }
            }
        }

        $key = 'HKCU:\Environment'
        $userPath = [string](Get-Item $key).GetValue('Path', '', 'DoNotExpandEnvironmentNames')
        if (($userPath -split ';') -notcontains $installDir) {
            if ($env:PROTODACTYL_NO_PATH) {
                Write-Host "Add $installDir to your PATH"
            }
            else {
                $newPath = (@($userPath.TrimEnd(';'), $installDir) | Where-Object { $_ }) -join ';'
                Set-ItemProperty $key -Name Path -Value $newPath -Type ExpandString
                [Environment]::SetEnvironmentVariable('PROTODACTYL_PATH_REFRESH', '1', 'User')
                [Environment]::SetEnvironmentVariable('PROTODACTYL_PATH_REFRESH', $null, 'User')
                $env:Path = "$env:Path;$installDir"
                Write-Host "Added $installDir to your PATH. Open a new terminal if 'protodactyl' is not found."
            }
        }
    }
    finally {
        Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
    }
}
