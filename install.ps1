# Install the VelaLab CLI and emulator for the current Windows user.
& {
    $ErrorActionPreference = 'Stop'
    if ($env:OS -ne 'Windows_NT' -or -not [Environment]::Is64BitOperatingSystem) {
        throw 'VelaLab requires 64-bit Windows.'
    }

    $version = '0.3.2'
    $asset = "VelaLab-$version-Windows-x64-Setup.exe"
    $url = "https://github.com/cciccicu/VelaLab/releases/download/v$version/$asset"
    $sha256 = 'b85f197068524a0869951555f2d4eeac2dc49c3e9af8f88bf5ec927ba85b1e1f'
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
