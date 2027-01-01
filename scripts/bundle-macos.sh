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
codesign --force --sign - "$app"
ln -sf "../$contents/MacOS/$program" "bin/$program"
