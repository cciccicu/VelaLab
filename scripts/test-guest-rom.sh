#!/usr/bin/env bash
# Detect absolute references, including ones emitted by prebuilt core.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
for base in 0x0a000000 0x2f000000; do
    sed "s/ORIGIN = 0x[0-9a-f]*/ORIGIN = $base/" emulator/guest/guest.ld > "$work/guest.ld"
    sed "s|emulator/guest/guest.ld|$work/guest.ld|" emulator/guest/build.args > "$work/build.args"
    rustc @"$work/build.args" -Clink-arg=--oformat=binary -o "$work/$base.bin"
done
cmp "$work/0x0a000000.bin" "$work/0x2f000000.bin"
wc -c < "$work/0x0a000000.bin"
