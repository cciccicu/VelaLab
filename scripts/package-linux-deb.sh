#!/usr/bin/env bash
# Package the built Linux x86_64 core and VelaLab Emulator UI into a Debian .deb installer.
set -euo pipefail

fail() { printf '%s\n' "$*" >&2; exit 1; }

if [[ $# -ne 1 ]]; then
    fail "用法：bash scripts/package-linux-deb.sh <输出 .deb 路径>"
fi

output=$1
cd "$(dirname "$0")/.."

command -v dpkg-deb >/dev/null || fail '缺少 dpkg-deb'

for required in \
    bin/velalab \
    bin/velalab-mcp \
    bin/velalab-emulator-ui \
    libexec/velalab-emulator \
    libexec/velalab-vscode \
    libexec/qemu/qemu-system-arm \
    LICENSE \
    docs/CLI.md \
    apps/desktop/src-tauri/icons/icon.png; do
    [[ -e "$required" ]] || fail "缺少打包文件：$required"
done
[[ -d third_party ]] || fail '缺少目录：third_party'

version=$(./bin/velalab --version | awk '{print $NF}')
[[ -n "$version" ]] || fail '无法读取 VelaLab 版本号'

arch=$(dpkg --print-architecture 2>/dev/null || echo amd64)
stage=$(mktemp -d)
chmod 755 "$stage"
trap 'rm -rf -- "$stage"' EXIT

install -d -m 755 \
    "$stage/DEBIAN" \
    "$stage/opt/velalab/docs" \
    "$stage/usr/bin" \
    "$stage/usr/share/applications" \
    "$stage/usr/share/icons/hicolor/256x256/apps"

cp -a bin libexec LICENSE third_party "$stage/opt/velalab/"
install -m 644 docs/CLI.md "$stage/opt/velalab/docs/CLI.md"

for program in velalab velalab-mcp velalab-emulator-ui; do
    ln -s "/opt/velalab/bin/$program" "$stage/usr/bin/$program"
done

install -m 644 apps/desktop/src-tauri/icons/icon.png \
    "$stage/usr/share/icons/hicolor/256x256/apps/velalab-emulator-ui.png"

cat > "$stage/usr/share/applications/velalab-emulator-ui.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=VelaLab Emulator UI
GenericName=Xiaomi Vela Wearable Emulator
Comment=Xiaomi Vela wearable emulator and development workbench
Exec=/opt/velalab/bin/velalab-emulator-ui
Icon=velalab-emulator-ui
Terminal=false
Categories=Development;IDE;Emulator;
StartupWMClass=velalab-emulator-ui
DESKTOP
chmod 644 "$stage/usr/share/applications/velalab-emulator-ui.desktop"

installed_size=$(du -sk "$stage/opt" "$stage/usr" | awk '{sum += $1} END {print sum}')

cat > "$stage/DEBIAN/control" <<CONTROL
Package: velalab
Version: $version
Section: devel
Priority: optional
Architecture: $arch
Installed-Size: $installed_size
Maintainer: VelaLab <https://github.com/cciccicu/VelaLab>
Homepage: https://velalab.ccicc.icu/
Depends: libwebkit2gtk-4.1-0, libgtk-3-0t64 | libgtk-3-0, libglib2.0-0t64 | libglib2.0-0, libpixman-1-0, zlib1g, libatomic1, libssl3t64 | libssl3, librsvg2-2, libxdo3
Recommends: xdg-desktop-portal-gtk, fonts-noto-cjk
Description: Xiaomi Vela wearable emulator and development workbench
 VelaLab provides stock-firmware emulation, CLI, MCP server, watchface
 compiler, VS Code backend, and the VelaLab Emulator UI desktop application
 for Xiaomi Vela wearables.
CONTROL
chmod 644 "$stage/DEBIAN/control"

mkdir -p "$(dirname "$output")"
dpkg-deb --root-owner-group --build "$stage" "$output"
