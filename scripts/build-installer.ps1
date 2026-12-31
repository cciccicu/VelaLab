# Build the complete Windows installer. Prepare libexec/qemu using build-qemu.sh first.
param([string]$Compiler = 'ISCC.exe')
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = Split-Path -Parent $PSScriptRoot
$compilerPath = (Get-Command -Name $Compiler -CommandType Application -ErrorAction Stop).Source
if (!(Test-Path -LiteralPath "$root/libexec/qemu/qemu-system-arm.exe")) {
    throw '请先运行 scripts/build-qemu.sh 准备模拟器。'
}
& "$PSScriptRoot/build.ps1" -Release -EmulatorUI
npm ci --prefix "$root/libexec/official/inspector" --omit=dev --ignore-scripts --no-audit --no-fund
$workspace = cargo metadata --locked --no-deps --format-version 1 --manifest-path "$root/Cargo.toml" | ConvertFrom-Json
$appVersion = ($workspace.packages | Where-Object name -eq 'velalab-cli').version

Push-Location "$root/apps/vscode"
try {
    npm install --prefer-offline --no-audit --no-fund
    npm exec --yes --package=@vscode/vsce@3.6.2 -- vsce package --skip-license
    $extensionVersion = (Get-Content -LiteralPath package.json -Raw -Encoding UTF8 | ConvertFrom-Json).version
} finally {
    Pop-Location
}
& $compilerPath "/DAppVersion=$appVersion" "/DExtensionVersion=$extensionVersion" "$PSScriptRoot/windows/VelaLab.iss"
