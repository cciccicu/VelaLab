#!/usr/bin/env bash
# A running, disposable development instance. Never touches its disk images.
set -euo pipefail
cd "$(dirname "$0")/.."
name=${1:?usage: test-guest-tools.sh INSTANCE [--restart]}
[[ $# == 1 || ( $# == 2 && $2 == --restart ) ]] || exit 2
device() { bin/velalab device "$name" "$@"; }
tools() { device tools "$@"; }
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
expect_error() {
    local expected=$1
    shift
    if tools "$@" >"$work/err" 2>&1 || ! grep -Eq "$expected" "$work/err"; then
        cat "$work/err" >&2
        echo "expected $expected" >&2
        exit 1
    fi
}
: >"$work/empty"
head -c 262177 /dev/urandom >"$work/input"
dir="/data/velalab-${work##*/}"
tools info 314159
tools mkdir "$dir"
tools put "$work/empty" "$dir/空"
tools put "$work/input" "$dir/样本 1.bin"
tools ls "$dir"
tools stat "$dir/样本 1.bin"
expect_error EEXIST put "$work/empty" "$dir/样本 1.bin"
# FAT and littlefs return distinct errors for non-empty directories.
expect_error "ENOTEMPTY|EPERM|EACCES" rm "$dir"
expect_error ENOENT stat "$dir/不存在"
expect_error EACCES mkdir "/proc/${work##*/}"
tools mv "$dir/样本 1.bin" "$dir/重命名.bin"
if [[ ${2-} == --restart ]]; then
    device restart
    tools info 271828
fi
tools get "$dir/重命名.bin" "$work/output"
tools get "$dir/空" "$work/zero"
cmp "$work/input" "$work/output"
cmp "$work/empty" "$work/zero"
sha256sum "$work/input" "$work/output"
tools rm "$dir/重命名.bin"
tools rm "$dir/空"
tools rm "$dir"
expect_error ENOENT stat "$dir"
tools info 161803
