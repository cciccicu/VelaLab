# Install the VelaLab CLI and emulator for the current Windows user.
& {
    $ErrorActionPreference = 'Stop'
    if ($env:OS -ne 'Windows_NT' -or -not [Environment]::Is64BitOperatingSystem) {
        throw 'VelaLab requires 64-bit Windows.'
    }

    $version = '0.4.0'
    $asset = "VelaLab-$version-Windows-x64-Setup.exe"
    $release = "https://github.com/cciccicu/VelaLab/releases/download/v$version"
    $url = "$release/$asset"
    $checksums = Invoke-RestMethod -Uri "$release/SHA256SUMS"
    $sha256 = ($checksums -split "\n" | Where-Object { $_.TrimEnd().EndsWith("  $asset") }) -split '\s+' | Select-Object -First 1
    if ($sha256 -notmatch '^[0-9a-f]{64}$') { throw "Missing SHA-256 for $asset." }
    $setup = Join-Path ([IO.Path]::GetTempPath()) ("VelaLab-" + [Guid]::NewGuid() + '.exe')
    $key = 'HKCU:\Software\VelaLab'
    try {
        Write-Host "VelaLab $version  |  $asset"
        $ProgressPreference = 'SilentlyContinue'
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $setup
        if ((Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash -ne $sha256) {
            throw "SHA-256 mismatch for $asset."
        }

        # On upgrades Inno Setup remembers the selected applications and extensions.
        $options = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', '/MERGETASKS=path')
        if (-not (Get-ItemPropertyValue -LiteralPath $key -Name InstallRoot -ErrorAction SilentlyContinue)) {
            $options += '/TYPE=minimal'
        }
        $process = Start-Process -FilePath $setup -ArgumentList $options -PassThru -Wait -WindowStyle Hidden
        if ($process.ExitCode -ne 0) {
            throw "VelaLab setup exited with code $($process.ExitCode)."
        }
    } finally {
        if (Test-Path -LiteralPath $setup) { Remove-Item -LiteralPath $setup }
    }

    $bin = Join-Path (Get-ItemPropertyValue -LiteralPath $key -Name InstallRoot) 'bin'
    if ($bin -notin ($env:Path -split ';')) { $env:Path = "$bin;$env:Path" }
    & (Join-Path $bin 'velalab.exe') --version
    if ($LASTEXITCODE -ne 0) { throw 'VelaLab failed to start.' }
}
