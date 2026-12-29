# Build the VelaLab Rust binaries.
param([switch]$Guest)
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

foreach ($line in Get-Content -LiteralPath "$astrobox/revisions.txt" -Encoding UTF8) {
    $repo, $rev, $patches = $line -split '\s+'
    $path = Join-Path $modules ($repo.ToLowerInvariant().Replace('-', '_'))
    if (!(Test-Path -LiteralPath $path)) {
        git init -q $path
        git -C $path config core.autocrlf false
        git -C $path fetch --depth=1 "https://github.com/AstralSightStudios/AstroBox-NG-Module-$repo.git" $rev
        git -C $path checkout --detach FETCH_HEAD
    }
    if (!(Test-Path -LiteralPath "$path/.git") -or (git -C $path rev-parse HEAD) -ne $rev) {
        throw "Expected $repo at $rev in $path"
    }
    foreach ($file in $patches) {
        Apply-CompanionPatch $path (Join-Path $astrobox $file)
    }
}
$target = Join-Path $root '.local/companion-target'
cargo build --locked --bins --manifest-path "$root/Cargo.toml" --target-dir $target
if ($LASTEXITCODE -ne 0) { throw "VelaLab build failed" }
$bin = Join-Path $root 'bin'
$libexec = Join-Path $root 'libexec'
New-Item -ItemType Directory -Path $bin, $libexec -Force | Out-Null
Copy-Item -LiteralPath "$target/debug/velalab.exe" -Destination $bin -Force
foreach ($program in 'velalab-emulator', 'velalab-emulator-mcp', 'velalab-watchface') {
    Copy-Item -LiteralPath "$target/debug/$program.exe" -Destination $libexec -Force
}
if ($Guest) {
    Push-Location $root
    try {
        rustc '@emulator/guest/build.args' -o "$libexec/velalab-guest.elf"
        if ($LASTEXITCODE -ne 0) { throw "Build Guest Tools after rustup target add thumbv7m-none-eabi" }
    } finally {
        Pop-Location
    }
}
