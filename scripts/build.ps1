# Build the VelaLab Rust binaries.
param([switch]$Guest, [switch]$Desktop)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = Split-Path -Parent $PSScriptRoot
$modules = Join-Path $root '.local/AstroBox-NG/src-tauri/modules'
$astrobox = Join-Path $root 'third_party/astrobox'

function Apply-CompanionPatch($path, $patch) {
    $PSNativeCommandUseErrorActionPreference = $false
    git -C $path apply --ignore-space-change --reverse --check $patch 2>$null
    if ($LASTEXITCODE -ne 0) {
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
    foreach ($file in $patches) {
        Apply-CompanionPatch $path (Join-Path $astrobox $file)
    }
}
$target = Join-Path $root '.local/companion-target'
cargo build --locked --bin velalab --bin velalab-mcp --bin velalab-emulator --manifest-path "$root/Cargo.toml" --target-dir $target
if ($LASTEXITCODE -ne 0) { throw "VelaLab build failed" }
$bin = Join-Path $root 'bin'
$libexec = Join-Path $root 'libexec'
New-Item -ItemType Directory -Path $bin, $libexec -Force | Out-Null
foreach ($program in 'velalab', 'velalab-mcp') {
    Copy-Item -LiteralPath "$target/debug/$program.exe" -Destination $bin -Force
}
Copy-Item -LiteralPath "$target/debug/velalab-emulator.exe" -Destination $libexec -Force
if ($Guest -or $Desktop) {
    Push-Location $root
    try {
        rustc '@emulator/guest/build.args' -o "$libexec/velalab-guest.elf"
        if ($LASTEXITCODE -ne 0) { throw "Build Guest Tools after rustup target add thumbv7m-none-eabi" }
    } finally {
        Pop-Location
    }
}
if ($Desktop) {
    $frontend = Join-Path $root 'apps/desktop'
    npm --prefix $frontend install --prefer-offline --no-audit --no-fund
    if ($LASTEXITCODE -ne 0) { throw "Desktop dependencies failed" }
    npm --prefix $frontend run build
    if ($LASTEXITCODE -ne 0) { throw "Desktop frontend build failed" }
    cargo build --locked -p velalab-desktop --manifest-path "$root/Cargo.toml" --target-dir $target
    if ($LASTEXITCODE -ne 0) { throw "Desktop build failed" }
    Copy-Item -LiteralPath "$target/debug/velalab-desktop.exe" -Destination $bin -Force
}
