#!/bin/sh
# Install the CLI, MCP server and emulator without a desktop application.
set -eu

install_velalab() {
    version=0.3.2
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

    case "$(uname -s)-$(uname -m)" in
        Linux-x86_64)
            asset="VelaLab-$version-Linux-x86_64.tar.gz"
            sha256=e963cbf9f7b7d7751d6971aa80c5752bfa732062fe006bbd4bd523915bc43526
            echo "VelaLab $version  |  $asset"
            curl -fSL "$repo/releases/download/v$version/$asset" -o "$tmp/$asset"
            (cd "$tmp" && printf '%s  %s\n' "$sha256" "$asset" | sha256sum -c -)
            mkdir "$tmp/core"
            tar -xzf "$tmp/$asset" -C "$tmp/core"
            ;;
        Darwin-arm64|Darwin-x86_64)
            echo "Building VelaLab $version from source on macOS (experimental)."
            echo "Prerequisites: $repo/blob/v$version/docs/BUILD.md#macos"
            git clone --depth 1 --branch "v$version" "$repo.git" "$tmp/source"
            (cd "$tmp/source" && bash scripts/build-unix.sh --release --guest --fetch)
            mkdir "$tmp/core"
            (cd "$tmp/source" && mv bin libexec LICENSE third_party "$tmp/core/")
            ;;
        *)
            echo "Supported platforms: Linux x86_64, macOS arm64 and x86_64." >&2
            exit 1
            ;;
    esac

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
