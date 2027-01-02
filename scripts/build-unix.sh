#!/usr/bin/env bash
# Linux and macOS prerequisites are listed in docs/BUILD.md.
set -euo pipefail
fail() { printf '%s\n' "$*" >&2; exit 1; }
usage() {
    cat <<'HELP'
用法：bash scripts/build-unix.sh [--release] [--guest | --emulator-ui | --qemu-only] 来源
  --qemu-archives 目录  校验并解包固定的五份归档，使用已准备的 AstroBox 模块
  --qemu-source 目录    使用本地 QEMU 源码，获取缺少的 AstroBox 模块
  --fetch              从上游获取缺少的固定源码，不重置现有工作树
  --qemu-only          只构建 QEMU，跳过 AstroBox、宿主和设备程序
  --modules-only       仅准备 Cargo 工作区所需的 AstroBox 模块
  --rust-only          复用已准备的 AstroBox 模块和 QEMU
  --release            使用 Cargo 的 release 配置（默认 dev）
  --guest              同时构建原生 Guest Tools（先 rustup target add thumbv7m-none-eabi）
  --emulator-ui        同时构建图形界面和 Guest Tools
可用 JOBS 限制并行度，CARGO_TARGET_DIR 指定 Cargo 构建目录。
VELALAB_QEMU_BUILD_DIR 可指定不含空白和冒号的 QEMU 缓存目录。
若默认路径含空白或冒号，QEMU 会在独立临时目录构建，产物仍放回工程。
HELP
}
profile=debug
profile_args=(--profile dev)
guest=false
ui=false
qemu_only=false
while (( $# )); do
    case $1 in
        --release) profile=release; profile_args=(--release) ;;
        --guest) guest=true ;;
        --qemu-only) qemu_only=true ;;
        --emulator-ui) ui=true; guest=true ;;
        *) break ;;
    esac
    shift
done
platform=$(uname -s)
case $platform in
    Darwin) cpus=$(sysctl -n hw.logicalcpu); checksum=(shasum -a 256) ;;
    Linux) cpus=$(nproc); checksum=(sha256sum) ;;
    *) fail '请在 Linux 或 macOS 上运行。Windows 请使用 build.ps1 和 build-qemu.sh。' ;;
esac
absolute_dir() { (cd "$1" && pwd -P); }
case ${1:-} in
    --help|-h) usage; exit 0 ;;
    --qemu-archives) [[ $# == 2 && -d $2 ]] || fail '请指定 QEMU 源码归档目录'; archives=$(absolute_dir "$2") ;;
    --qemu-source) [[ $# == 2 && -f $2/configure ]] || fail '请指定 QEMU 源码目录'; src=$(absolute_dir "$2") ;;
    --fetch|--rust-only|--modules-only) [[ $# == 1 ]] || fail '参数过多' ;;
    *) usage >&2; exit 1 ;;
esac
mode=$1
if "$qemu_only" && { "$guest" || [[ $mode == --modules-only || $mode == --rust-only ]]; }; then
    fail '--qemu-only 只可配合 --fetch、--qemu-source 或 --qemu-archives 使用'
fi
cd "$(dirname "$0")/.."
root=$PWD
modules=$root/.local/upstream/astrobox
mkdir -p .local
jobs=${JOBS:-$cpus}
[[ $jobs =~ ^[1-9][0-9]*$ ]] || fail 'JOBS 需要正整数'
if [[ -z ${JOBS:-} && $jobs -gt 16 ]]; then jobs=16; fi
command -v git >/dev/null || fail '缺少 Git'

# A CLI can be polled during an incremental build. Direct installation can
# briefly leave the public path missing, partially written or not executable.
# Publish each finished file on its own filesystem, including its permissions.
publish_file() (
    local permissions=$1 input=$2 output=$3 temporary
    temporary=$(mktemp "$output.tmp.XXXXXXXX")
    trap 'rm -f -- "$temporary"' EXIT
    install -m "$permissions" "$input" "$temporary"
    mv -f "$temporary" "$output"
)

# Never reset a checkout or apply the Windows bootstrap to a prepared source tree.
checkout() (
    local url=$1 rev=$2 dir=$3 cached=${4:-false} tmp actual
    if [[ ! -d $dir && $cached == false ]]; then
        mkdir -p "$(dirname "$dir")"
        tmp=$(mktemp -d "$dir.checkout-XXXXXX")
        trap 'rm -rf -- "$tmp"' EXIT
        git init -q "$tmp"
        git -C "$tmp" config core.autocrlf false
        git -C "$tmp" fetch --depth=1 "$url" "$rev"
        git -C "$tmp" checkout -q --detach FETCH_HEAD
        mv "$tmp" "$dir"
    fi
    [[ -e $dir/.git ]] || fail "找不到 Git 工作树 $dir"
    actual=$(git -C "$dir" rev-parse HEAD)
    [[ $actual == "$rev" ]] || fail "$dir 当前版本 $actual，要求 $rev"
)

export GIT_TERMINAL_PROMPT=0
prepare_modules() {
    local astrobox fetch_modules spec repo rev module dir file
    astrobox=$root/third_party/astrobox
    fetch_modules=false
    if [[ $mode == --fetch || $mode == --qemu-source || $mode == --modules-only ]]; then
        fetch_modules=true
    fi
    while read -r -a spec; do
        repo=${spec[0]}
        rev=${spec[1]}
        module=$(printf '%s' "$repo" | tr 'A-Z' 'a-z')
        dir=$modules/${module//-/_}
        if "$fetch_modules"; then
            checkout "https://github.com/AstralSightStudios/AstroBox-NG-Module-$repo.git" "$rev" "$dir"
        elif [[ -e $dir/.git && $(git -C "$dir" rev-parse HEAD) != "$rev" ]]; then
            fail "$dir 不是指定版本 $rev"
        fi
        [[ -f $dir/Cargo.toml ]] || fail "缺少 $module 源码，请准备 .local/upstream/astrobox 或用 --fetch"
        # The archive and Rust-only modes also accept prepared trees without .git.
        local all_applied=true
        for file in "${spec[@]:2}"; do
            if ! GIT_CEILING_DIRECTORIES="$modules" git -C "$dir" apply --ignore-space-change --reverse --check "$astrobox/$file" 2>/dev/null; then
                all_applied=false
                break
            fi
        done
        if ! "$all_applied"; then
            if [[ -e $dir/.git ]]; then
                git -C "$dir" checkout -- .
            fi
            for file in "${spec[@]:2}"; do
                if ! GIT_CEILING_DIRECTORIES="$modules" git -C "$dir" apply --ignore-space-change --reverse --check "$astrobox/$file" 2>/dev/null; then
                    GIT_CEILING_DIRECTORIES="$modules" git -C "$dir" apply --ignore-space-change "$astrobox/$file"
                fi
            done
        fi
    done < "$astrobox/revisions.txt"
}
if ! "$qemu_only"; then prepare_modules; fi
if [[ $mode == --modules-only ]]; then exit 0; fi

# These archives come from git archive, with a directory prefix per repository.
verify_archives() {
    (cd "$archives" && "${checksum[@]}" -c - <<HASHES
$qemu_archive_sha256  qemu-miwear.tar.gz
b62ba62c977bca19d4f1d2cbba744adcb929fd05369f6085faee151fcc42201d  dtc.tar.gz
51fe412c5cc0f3f0eda1d0e2ab482f95cf9dfa2fb80dd5efa880a95dad6d5a71  keycodemapdb.tar.gz
3f391fa35e72a391321cb90989ba0a6c96b67ea2feaf4883653df3187e3b5acd  berkeley-softfloat-3.tar.gz
3ac34c2b0a3cccdbfc93b16ae226ce4ba3f0b14d889dd3bc3eb2e86733bcc8dc  berkeley-testfloat-3.tar.gz
HASHES
    )
}

populate_qemu() {
    local dir=$1 sub rev cached=${2:-false}
    if [[ $mode == --qemu-archives ]]; then
        tar -xzf "$archives/qemu-miwear.tar.gz" -C "$dir" --strip-components=1
    else
        checkout "$qemu_repo" "$qemu_rev" "$dir/src" "$cached"
        dir=$dir/src
    fi
    for sub in dtc keycodemapdb berkeley-softfloat-3 berkeley-testfloat-3; do
        if [[ $mode == --qemu-archives ]]; then
            tar -xzf "$archives/$sub.tar.gz" -C "$dir/subprojects"
        else
            rev=$(awk '$1 == "revision" {print $3}' "$dir/subprojects/$sub.wrap")
            [[ $rev =~ ^[[:xdigit:]]{40}$ ]] || fail "$sub 未固定源码提交"
            checkout "https://gitlab.com/qemu-project/$sub.git" "$rev" "$dir/subprojects/$sub" "$cached"
        fi
        if [[ $sub == berkeley-* && $cached == false ]]; then
            cp -r "$dir/subprojects/packagefiles/$sub/." "$dir/subprojects/$sub/"
        fi
    done
}

prepare_pinned_qemu() {
    local parent
    source "$root/third_party/qemu/source.sh"
    if [[ $mode == --qemu-archives ]]; then verify_archives; fi
    # Upstream configure disallows both whitespace and ':' anywhere in
    # either absolute path. Move only the QEMU build, not the user project.
    cache=${VELALAB_QEMU_BUILD_DIR:-$root/.local/upstream}
    mkdir -p "$cache"
    cache=$(absolute_dir "$cache")
    if [[ $cache =~ [[:space:]:] ]]; then
        [[ -z ${VELALAB_QEMU_BUILD_DIR:-} ]] || fail 'VELALAB_QEMU_BUILD_DIR 不能含空白和冒号'
        parent=$(absolute_dir "${TMPDIR:-/tmp}")
        if [[ $parent =~ [[:space:]:] ]]; then parent=/tmp; fi
        cache=$(mktemp -d "$parent/velalab-qemu-XXXXXXXX")
        trap 'rm -rf -- "$cache"' EXIT
        printf '工程路径含空白或冒号，QEMU 在临时目录构建 %s\n' "$cache" >&2
    fi
    src=$cache/$(uname -s | tr 'A-Z' 'a-z')-qemu-${qemu_rev:0:12}-${mode#--}
    if [[ $mode == --fetch && -d $src ]]; then
        # checkout verifies the cached fork and each pinned wrap in place.
        populate_qemu "$src" true
    elif [[ ! -d $src ]]; then
        (
            stage=$(mktemp -d "$cache/.qemu-XXXXXX")
            trap 'rm -rf -- "$stage"' EXIT
            populate_qemu "$stage"
            mv "$stage" "$src"
        )
    fi
    if [[ $mode == --fetch ]]; then src=$src/src; fi
}

if [[ $mode != --rust-only ]]; then
    for tool in ninja pkg-config python3 make cc; do
        command -v "$tool" >/dev/null || fail "缺少构建工具 $tool"
    done
    # Let Meson locate zlib in the macOS SDK, which has no zlib.pc.
    pkg-config --print-errors --exists glib-2.0 gthread-2.0 pixman-1
    configure_args=(--disable-docs --disable-werror --disable-debug-info --enable-strip)
    if [[ $mode == --qemu-source ]]; then
        [[ ! $src =~ [[:space:]:] ]] || fail 'QEMU 源码目录不能含空白和冒号'
    else
        prepare_pinned_qemu
        configure_args+=(--disable-download)
    fi
    mkdir -p "$src/build" libexec/qemu/keymaps libexec/qemu/licenses
    (
        cd "$src/build"
        if [[ ! -f build.ninja ]]; then
            ../configure --target-list=arm-softmmu --without-default-features \
                --enable-system --enable-tcg --enable-vnc --enable-pixman --enable-fdt=internal \
                "${configure_args[@]}"
        fi
        ninja -j"$jobs" qemu-system-arm
    )
    publish_file 644 "$src/pc-bios/keymaps/en-us" libexec/qemu/keymaps/en-us
    for file in COPYING COPYING.LIB LICENSE; do
        publish_file 644 "$src/$file" "libexec/qemu/licenses/$file"
    done
    publish_file 755 "$src/build/qemu-system-arm" libexec/qemu/qemu-system-arm
    libexec/qemu/qemu-system-arm -L libexec/qemu --version
fi

if "$qemu_only"; then exit 0; fi
command -v cargo >/dev/null || fail '缺少 Cargo，请先准备 Rust 1.95 或更新版本'
target=${CARGO_TARGET_DIR:-$root/target}
packages=(-p velalab-cli -p velalab-mcp -p velalab-emulator -p velalab-vscode)
if "$ui"; then
    (cd apps/desktop && npm ci --prefer-offline --no-audit --no-fund && npm run build)
    packages+=(-p velalab-emulator-ui)
fi
cargo build --locked "${packages[@]}" --bins -j "$jobs" "${profile_args[@]}" --target-dir "$target"
mkdir -p bin libexec/canopus libexec/official/inspector
for module in emulator/canopus/*.face emulator/official/*.mjs emulator/official/inspector/{*.mjs,package*.json}; do
    [[ $module == *.test.mjs ]] && continue
    publish_file 644 "$module" "libexec/${module#emulator/}"
done
publish_file 755 "$target/$profile/velalab" bin/velalab
publish_file 755 "$target/$profile/velalab-mcp" bin/velalab-mcp
publish_file 755 "$target/$profile/velalab-emulator" libexec/velalab-emulator
publish_file 755 "$target/$profile/velalab-vscode" libexec/velalab-vscode
if "$guest"; then
    rustc @emulator/guest/build.args -o "$target/$profile/velalab-guest.elf"
    publish_file 644 "$target/$profile/velalab-guest.elf" libexec/velalab-guest.elf
fi
if "$ui"; then
    if [[ $platform == Darwin ]]; then
        bash scripts/bundle-macos.sh "$target/$profile/velalab-emulator-ui"
    else
        publish_file 755 "$target/$profile/velalab-emulator-ui" bin/velalab-emulator-ui
    fi
fi
