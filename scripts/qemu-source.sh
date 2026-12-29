#!/usr/bin/env bash
# Pinned source and patch order for the Windows and Linux QEMU builds.
qemu_rev=0d8b784cbeb521c83111a19d5b2906bc22b23f02
patches=(
    third_party/qemu/{tcg-subpage,qmp-ram,machine-build}.patch
    third_party/qemu/{storage-input,bes-boards,bes-peripherals,bes-sensors}.patch
    third_party/qemu/{xring-t1,xring-peripherals}.patch
    third_party/qemu/guest-tools.patch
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

# Windows reuses a checkout across builds. An already applied prefix can
# remain in place when another patch is added. Check the entire remaining
# suffix before writing any files, without resetting the caller's working tree.
complete_qemu_patches() {
    local src=$1 n
    local -a series=("${patches[@]/#/$root/}")
    local GIT_CEILING_DIRECTORIES
    GIT_CEILING_DIRECTORIES=$(dirname "$src")
    export GIT_CEILING_DIRECTORIES
    for ((n=${#series[@]}; n>0; --n)); do
        if git -C "$src" apply --reverse --check "${series[@]:0:n}" 2>/dev/null; then
            break
        fi
    done
    if ((n < ${#series[@]})); then
        git -C "$src" apply --check "${series[@]:n}" || return 1
        git -C "$src" apply "${series[@]:n}" || return 1
        qemu_patches_applied "$src"
    fi
}
