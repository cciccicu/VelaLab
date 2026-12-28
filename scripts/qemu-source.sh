#!/usr/bin/env bash
# Pinned source and patch order for the Windows and Linux QEMU builds.
qemu_rev=0d8b784cbeb521c83111a19d5b2906bc22b23f02
patches=(
    third_party/qemu/{tcg-subpage,qmp-ram,machine-build}.patch
    third_party/qemu/{storage-input,bes-boards,bes-peripherals,bes-sensors}.patch
    third_party/qemu/{xring-t1,xring-peripherals}.patch
)

# Apply all board and peripheral changes in one Git operation. The source
# can be a pinned checkout or a Linux source archive without .git.
apply_qemu_patches() {
    local src=$1
    shift
    GIT_CEILING_DIRECTORIES="$(dirname "$src")" \
        git -C "$src" apply "$@" "${patches[@]/#/$root/}"
}

qemu_patches_applied() {
    apply_qemu_patches "$1" --reverse --check
}
