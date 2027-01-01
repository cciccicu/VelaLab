#!/usr/bin/env bash
# Shared by the Windows and Linux builds. Pin a commit, never a moving branch.
qemu_repo=https://github.com/cciccicu/qemu-miwear.git
qemu_rev=f5212fdc47b58cfe5741d08ff29ab8e924ee4f25
# git archive --format=tar.gz --prefix=qemu-miwear/ "$qemu_rev" | sha256sum
qemu_archive_sha256=9c0e879786aebb2921877931b04e7e6b20828a16c55bef38adfdbe99e92b58d6
