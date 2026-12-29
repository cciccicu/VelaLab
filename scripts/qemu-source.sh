#!/usr/bin/env bash
# Shared by the Windows and Linux builds. Pin a commit, never a moving branch.
qemu_repo=https://github.com/cciccicu/qemu-miwear.git
qemu_rev=122088289c37e1ddf3923f4473fcadd053b1c3e0
# git archive --format=tar.gz --prefix=qemu-miwear/ "$qemu_rev" | sha256sum
qemu_archive_sha256=c59509ea23ba942f52a8057119858928155d43b6a2a29e7b5e65bc08d227b3bf
