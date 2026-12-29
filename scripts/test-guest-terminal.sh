#!/usr/bin/env bash
# Usage: test-guest-terminal.sh NAME [--transfer] (instance started with --debug)
set -euo pipefail
cd "$(dirname "$0")/.."
name=${1:?missing instance name}
[[ $# == 1 || ( $# == 2 && $2 == --transfer ) ]] || exit 2
device() { bin/velalab device "$name" "$@"; }

# NSH with readline echoes the command before its result. Other builds
# print just the prompt and the result on one line. Never accept an echo
# of our own input as evidence that a command ran.
expect_terminal_reply() {
    local line
    while IFS= read -r -t 10 line <&4; do
        line=${line%$'\r'}
        if [[ $line == *"$1" && $line != *'echo '* && $line != *'cd '* ]]; then
            return 0
        fi
    done
    echo "NSH did not report $1" >&2
    return 1
}

[[ $(device shell 'echo velalab-1') == velalab-1 ]]
printf 'cd /data\npwd\necho velalab-2\nexit\n' | device shell | {
    exec 4<&0
    expect_terminal_reply /data
    expect_terminal_reply velalab-2
    cat >/dev/null
}
if [[ ${2-} == --transfer ]]; then
    # Keep an interactive shell open while a second client owns the
    # mailbox. In particular, the shell must not lose its working directory.
    work=$(mktemp -d)
    trap 'rm -f "$work/sent" "$work/received"; rmdir "$work"' EXIT
    dest="/data/velalab-${work##*/}.bin"
    head -c 4194377 /dev/urandom >"$work/sent"
    coproc TERMINAL { device shell; }
    session_pid=$TERMINAL_PID
    exec 3>&"${TERMINAL[1]}" 4<&"${TERMINAL[0]}"
    printf 'cd /data\necho ready\n' >&3
    expect_terminal_reply ready
    # A second client must not take over either endpoint or clear the
    # current session. It can still use the non-terminal operations below.
    if other=$(device shell 'echo second' 2>&1) || [[ "$other" != *EBUSY* ]]; then
        echo "expected a busy terminal, got $other" >&2
        exit 1
    fi
    device files put "$work/sent" "$dest" &
    upload=$!
    # Sample the service mid-transfer. The shell itself polls while idle.
    sleep 0.3
    device status --challenge 123456
    wait "$upload"
    device files get "$dest" "$work/received"
    cmp "$work/sent" "$work/received"
    device files rm "$dest"
    printf 'pwd\nexit\n' >&3
    expect_terminal_reply /data
    cat <&4 >/dev/null
    wait "$session_pid"
    exec 3>&- 4<&-
fi
device shell 'uname -a'
device status --tasks | grep '  velalab$'
if device files ls /dev | grep -E '  velalab\.(in|out)$'; then
    echo 'NSH left a pipe behind' >&2
    exit 1
fi
device status --challenge 271828
