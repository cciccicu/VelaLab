#!/bin/sh
# Install the CLI, MCP server and emulator without a desktop application.
set -eu

install_velalab() {
    version=0.4.0
    repo=https://github.com/cciccicu/VelaLab
    prefix="$HOME/.local"
    root="$prefix/opt/velalab"
    bin="$prefix/bin"
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT

    for program in velalab velalab-mcp; do
        if [ -e "$bin/$program" ] && [ ! -L "$bin/$program" ]; then
            echo "$bin/$program already exists and is not a symlink." >&2
            exit 1
        fi
    done

    arch=$(uname -m)
    case "$(uname -s)-$arch" in
        Linux-x86_64)
            platform=Linux
            set -- sha256sum
            ;;
        Darwin-arm64|Darwin-x86_64)
            platform=macOS
            set -- shasum -a 256
            ;;
        *)
            echo "Supported platforms: Linux x86_64, macOS arm64 and x86_64." >&2
            exit 1
            ;;
    esac
    release="$repo/releases/download/v$version"
    asset="VelaLab-$version-$platform-$arch.tar.gz"
    echo "VelaLab $version  |  $asset"
    curl -fsSL "$release/SHA256SUMS" -o "$tmp/SHA256SUMS"
    curl -fSL "$release/$asset" -o "$tmp/$asset"
    (cd "$tmp" && awk -v name="$asset" '$2 == name' SHA256SUMS | "$@" -c -)
    mkdir "$tmp/core"
    tar -xzf "$tmp/$asset" -C "$tmp/core" --exclude 'VelaLab Emulator UI.app' --exclude 'bin/velalab-emulator-ui'

    "$tmp/core/bin/velalab" --version
    "$tmp/core/libexec/qemu/qemu-system-arm" -L "$tmp/core/libexec/qemu" --version
    mkdir -p "$root" "$bin"
    cp -Rf "$tmp/core/." "$root/"
    for program in velalab velalab-mcp; do
        ln -sfn "$root/bin/$program" "$bin/$program"
    done
    case ":$PATH:" in
        *":$bin:"*) ;;
        *) printf '%s\n' 'Add this to your shell profile: export PATH="$HOME/.local/bin:$PATH"' ;;
    esac
    "$bin/velalab" --version
}
install_velalab
