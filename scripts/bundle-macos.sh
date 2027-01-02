#!/usr/bin/env bash
# Called from the workspace root by build-unix.sh.
set -euo pipefail
config=apps/desktop/src-tauri/tauri.conf.json
name=$(plutil -extract productName raw "$config")
identifier=$(plutil -extract identifier raw "$config")
version=$(plutil -extract version raw apps/desktop/package.json)
program=velalab-emulator-ui
app="$name.app"
contents="$app/Contents"
plist="$contents/Info.plist"
mkdir -p "$contents/MacOS" "$contents/Resources"
install -m 755 "$1" "$contents/MacOS/$program"

plutil -create xml1 "$plist"
plutil -insert CFBundlePackageType -string APPL "$plist"
plutil -insert CFBundleName -string "$name" "$plist"
plutil -insert CFBundleIdentifier -string "$identifier" "$plist"
plutil -insert CFBundleExecutable -string "$program" "$plist"
plutil -insert CFBundleVersion -string "$version" "$plist"
plutil -insert CFBundleShortVersionString -string "$version" "$plist"
plutil -insert NSHighResolutionCapable -bool true "$plist"
plutil -insert CFBundleIconFile -string icon.icns "$plist"

icons=.local/velalab.iconset
mkdir -p "$icons"
for size in 16 32 128 256; do
    sips -z "$size" "$size" apps/desktop/src-tauri/icons/icon.png \
        --out "$icons/icon_${size}x${size}.png" >/dev/null
done
iconutil -c icns "$icons" -o "$contents/Resources/icon.icns"
rm -rf "$contents/Resources/libexec"
if [[ -d libexec ]]; then
    # Clear macOS extended attributes (e.g. com.apple.provenance / FinderInfo)
    # before ad-hoc signing, otherwise codesign fails with "detritus not allowed".
    xattr -cr libexec 2>/dev/null || true
    for bin in libexec/velalab-emulator libexec/velalab-vscode libexec/qemu/qemu-system-arm; do
        if [[ -f "$bin" ]]; then
            xattr -c "$bin" 2>/dev/null || true
            codesign --force --sign - "$bin"
        fi
    done
    # Mirror libexec/ into Contents/Resources/libexec via hardlinks so the .app
    # stays self-contained under macOS Gatekeeper App Translocation without
    # doubling the release tarball size.
    python3 -c '
import os, sys
src, dst = sys.argv[1], sys.argv[2]
for root, dirs, files in os.walk(src):
    rel = os.path.relpath(root, src)
    out = os.path.join(dst, rel) if rel != "." else dst
    os.makedirs(out, exist_ok=True)
    for name in files:
        s = os.path.join(root, name)
        d = os.path.join(out, name)
        if os.path.islink(s):
            os.symlink(os.readlink(s), d)
        else:
            os.link(s, d)
' libexec "$contents/Resources/libexec"
fi
xattr -cr "$app" 2>/dev/null || true
codesign --force --sign - "$app"
ln -sf "../$contents/MacOS/$program" "bin/$program"
