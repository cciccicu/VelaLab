# Build the standalone Windows wheel. Upload only to explicitly chosen destinations.
#requires -Version 7.3
param([string]$GitHubRelease, [switch]$PyPI)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = Split-Path -Parent $PSScriptRoot
& "$PSScriptRoot/build.ps1" -PrepareOnly

$manifest = Join-Path $root 'sdk/python/Cargo.toml'
$dist = Join-Path $root 'sdk/python/dist'
$metadata = cargo metadata --manifest-path $manifest --format-version 1 --no-deps --locked | ConvertFrom-Json
$version = ($metadata.packages | Where-Object name -eq 'velalab-python').version
python -m maturin build --manifest-path $manifest --release --locked --out $dist
$wheel = Get-Item -LiteralPath "$dist/velalab-$version-cp310-abi3-win_amd64.whl"
Write-Output $wheel.FullName
if ($GitHubRelease) {
    gh release upload $GitHubRelease $wheel.FullName --repo cciccicu/VelaLab
}
if ($PyPI) {
    python -m maturin upload $wheel.FullName
}
