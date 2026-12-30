#!/usr/bin/env bash
# Shared by the Windows and Linux builds. Pin a commit, never a moving branch.
qemu_repo=https://github.com/cciccicu/qemu-miwear.git
qemu_rev=e4a57c776e3ef609550ff341fc7d6186a07af611
# git archive --format=tar.gz --prefix=qemu-miwear/ "$qemu_rev" | sha256sum
qemu_archive_sha256=fbf727a55250cadae7e77130b76ae52c4dcfce4401b0820bdb7e2b65f6cade7b
