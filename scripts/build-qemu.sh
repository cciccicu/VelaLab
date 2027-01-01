#!/usr/bin/env bash
# Run in MSYS2 UCRT64 with gcc, pkgconf, python, glib2, pixman, ninja, meson,
# make, diffutils and Git. Only the ARM system emulator is built.
set -euo pipefail
if [[ $# == 2 && $1 == --qemu-source ]]; then
    src=$(cd "$2" && pwd)
elif [[ $# != 0 ]]; then
    echo 'Usage: bash scripts/build-qemu.sh [--qemu-source DIR]' >&2
    exit 1
fi
cd "$(dirname "$0")/.."
root=$PWD
dest=$root/libexec/qemu
# shellcheck source=third_party/qemu/source.sh
source "$root/third_party/qemu/source.sh"
[[ $MSYSTEM == UCRT64 ]] || { echo 'Use MSYS2 UCRT64' >&2; exit 1; }
export PATH="$PATH:/c/Program Files/Git/cmd"
deps=$root/.local/deps
if [[ -d $deps/ucrt64 ]]; then
    export PATH="$deps/ucrt64/bin:$deps/usr/bin:$PATH"
    PKG_CONFIG_PATH=$(cygpath -m "$deps/ucrt64/lib/pkgconfig")
    PYTHONPATH=$(cygpath -m "$(echo "$deps"/ucrt64/lib/python*/site-packages)")
    export PKG_CONFIG_PATH PYTHONPATH
fi

if [[ $# == 0 ]]; then
    src=$root/.local/upstream/windows-qemu-${qemu_rev:0:12}
    if [[ ! -d $src/.git ]]; then
        git init -q "$src"
        git -C "$src" config core.autocrlf false
    fi
    if ! git -C "$src" rev-parse --verify HEAD >/dev/null 2>&1; then
        git -C "$src" fetch --depth=1 "$qemu_repo" "$qemu_rev"
        git -C "$src" checkout --detach FETCH_HEAD
    fi
    [[ $(git -C "$src" rev-parse HEAD) == "$qemu_rev" ]] || { echo "Expected qemu-miwear $qemu_rev" >&2; exit 1; }
fi
[[ -f $src/configure ]] || { echo "Missing QEMU configure in $src" >&2; exit 1; }
mkdir -p "$src/build"
cd "$src/build"
if [[ ! -f build.ninja ]]; then
    ../configure --target-list=arm-softmmu --without-default-features \
        --enable-system --enable-tcg --enable-vnc --enable-pixman \
        --disable-werror --disable-debug-info --enable-strip
fi
ninja -j"$(( $(nproc) > 16 ? 16 : $(nproc) ))" qemu-system-arm.exe
mkdir -p "$dest/keymaps"
cp "$src/pc-bios/keymaps/en-us" "$dest/keymaps/"
cp qemu-system-arm.exe "$dest/"
ldd qemu-system-arm.exe | awk '{print $3}' | while read -r dll; do
    case "$dll" in
        /ucrt64/bin/*|"$deps"/ucrt64/bin/*) cp "$dll" "$dest/" ;;
    esac
done
mkdir -p "$dest/licenses"
cp "$src"/COPYING "$src"/COPYING.LIB "$src"/LICENSE "$dest/licenses/"
for dep in libiconv gettext-runtime libwinpthread pcre2 zlib; do
    cp -R "/ucrt64/share/licenses/$dep" "$dest/licenses/"
done
"$dest/qemu-system-arm.exe" --version
