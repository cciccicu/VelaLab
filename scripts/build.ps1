# Build the VelaLab Rust binaries.
param([switch]$Guest, [switch]$EmulatorUI, [switch]$Release, [switch]$PrepareOnly)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = Split-Path -Parent $PSScriptRoot
$modules = Join-Path $root '.local/upstream/astrobox'
$astrobox = Join-Path $root 'third_party/astrobox'

function Apply-CompanionPatches($path, $patchFiles) {
    $PSNativeCommandUseErrorActionPreference = $false
    $allApplied = $true
    foreach ($patch in $patchFiles) {
        git -C $path apply --ignore-space-change --reverse --check $patch 2>$null
        if ($LASTEXITCODE -ne 0) {
            $allApplied = $false
            break
        }
    }
    if ($allApplied) { return }
    # If an earlier version of a patch is already in the working tree, reset before re-applying.
    git -C $path checkout -- .
    foreach ($patch in $patchFiles) {
        git -C $path apply --ignore-space-change $patch
        if ($LASTEXITCODE -ne 0) { throw "Cannot apply $patch to $path" }
    }
}

function Get-ModuleRevision($path) {
    $PSNativeCommandUseErrorActionPreference = $false
    git -C $path rev-parse --verify --quiet HEAD
    if ($LASTEXITCODE -gt 1) { throw "Cannot read HEAD in $path" }
}

foreach ($line in Get-Content -LiteralPath "$astrobox/revisions.txt" -Encoding UTF8) {
    $repo, $rev, $patches = $line -split '\s+'
    $path = Join-Path $modules ($repo.ToLowerInvariant().Replace('-', '_'))
    if (!(Test-Path -LiteralPath $path)) {
        git init -q $path
    }
    if (!(Test-Path -LiteralPath "$path/.git")) {
        throw "Expected a Git checkout in $path"
    }
    # A first download can be interrupted after git init and before checkout.
    $head = Get-ModuleRevision $path
    if (!$head) {
        git -C $path config core.autocrlf false
        git -C $path fetch --depth=1 "https://github.com/AstralSightStudios/AstroBox-NG-Module-$repo.git" $rev
        git -C $path checkout --detach FETCH_HEAD
        $head = Get-ModuleRevision $path
    }
    if ($head -ne $rev) {
        throw "Expected $repo at $rev in $path"
    }
    if ($patches.Count -gt 0) {
        Apply-CompanionPatches $path ($patches | ForEach-Object { Join-Path $astrobox $_ })
    }
}
if ($PrepareOnly) { return }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }
$profile = if ($Release) { 'release' } else { 'debug' }
$packages = @('velalab-cli', 'velalab-mcp', 'velalab-emulator', 'velalab-vscode')
if ($EmulatorUI) {
    $frontend = Join-Path $root 'apps/desktop'
    npm --prefix $frontend install --prefer-offline --no-audit --no-fund
    npm --prefix $frontend run build
    $packages += 'velalab-emulator-ui'
}
$buildArgs = @('build', '--locked', '--manifest-path', "$root/Cargo.toml", '--target-dir', $target)
if ($Release) { $buildArgs += '--release' }
foreach ($package in $packages) { $buildArgs += @('-p', $package) }
cargo @buildArgs
if ($LASTEXITCODE -ne 0) { throw "VelaLab build failed" }
$bin = Join-Path $root 'bin'
$libexec = Join-Path $root 'libexec'
New-Item -ItemType Directory -Path $bin, $libexec -Force | Out-Null
$official = Join-Path $libexec 'official'
$inspector = Join-Path $official 'inspector'
$canopus = Join-Path $libexec 'canopus'
New-Item -ItemType Directory -Path $inspector, $canopus -Force | Out-Null
Copy-Item -Path "$root/emulator/canopus/*.face" -Destination $canopus -Force
Copy-Item -Path "$root/emulator/official/*.mjs" -Destination $official -Force
Copy-Item -Path "$root/emulator/official/inspector/*.mjs" -Exclude '*.test.mjs' -Destination $inspector -Force
Copy-Item -Path "$root/emulator/official/inspector/package*.json" -Destination $inspector -Force
foreach ($program in 'velalab', 'velalab-mcp') {
    Copy-Item -LiteralPath "$target/$profile/$program.exe" -Destination $bin -Force
}
foreach ($program in 'velalab-emulator', 'velalab-vscode') {
    Copy-Item -LiteralPath "$target/$profile/$program.exe" -Destination $libexec -Force
}
if ($Guest -or $EmulatorUI) {
    Push-Location $root
    try {
        rustc '@emulator/guest/build.args' -o "$libexec/velalab-guest.elf"
        if ($LASTEXITCODE -ne 0) { throw "Build Guest Tools after rustup target add thumbv7m-none-eabi" }
    } finally {
        Pop-Location
    }
}
if ($EmulatorUI) {
    Copy-Item -LiteralPath "$target/$profile/velalab-emulator-ui.exe" -Destination $bin -Force
}

$registry = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Software\VelaLab')
try { $registry.SetValue('DevelopmentRoot', $root) } finally { $registry.Dispose() }
