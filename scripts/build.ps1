# Build the VelaLab Rust binaries.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = Split-Path -Parent $PSScriptRoot
$modules = Join-Path $root '.local/AstroBox-NG/src-tauri/modules'
foreach ($line in Get-Content -LiteralPath "$PSScriptRoot/astrobox-revisions.txt" -Encoding UTF8) {
    $repo, $rev = $line -split '\s+'
    $path = Join-Path $modules ($repo.ToLowerInvariant().Replace('-', '_'))
    if (!(Test-Path -LiteralPath "$path/.git")) {
        git init -q $path
        git -C $path config core.autocrlf false
        git -C $path fetch --depth=1 "https://github.com/AstralSightStudios/AstroBox-NG-Module-$repo.git" $rev
        git -C $path checkout --detach FETCH_HEAD
    }
    if ((git -C $path rev-parse HEAD) -ne $rev) { throw "Expected $repo at $rev" }
}
function Apply-CompanionPatch($module, $file) {
    $patch = Join-Path $root "emulator/companion/$file"
    $ceiling = $env:GIT_CEILING_DIRECTORIES
    try {
        $env:GIT_CEILING_DIRECTORIES = $modules
        $PSNativeCommandUseErrorActionPreference = $false
        git -C "$modules/$module" apply --ignore-space-change --reverse --check $patch 2>$null
        if ($LASTEXITCODE -ne 0) {
            git -C "$modules/$module" apply --ignore-space-change $patch
            if ($LASTEXITCODE -ne 0) { throw "Cannot apply $file to $module" }
        }
    } finally {
        $env:GIT_CEILING_DIRECTORIES = $ceiling
    }
}
# Desktop RPC needs the network stack. The bands read signed clock offsets.
Apply-CompanionPatch core 'astrobox-headless.patch'
Apply-CompanionPatch core 'astrobox-canopus.patch'
Apply-CompanionPatch pb 'astrobox-time.patch'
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
