#!/usr/bin/env bash
# Shared by the Windows and Linux builds. Pin a commit, never a moving branch.
qemu_repo=https://github.com/cciccicu/qemu-miwear.git
qemu_rev=b0664790e5c4f09f8b78f3c606d0fe2771be4164
# git archive --format=tar.gz --prefix=qemu-miwear/ "$qemu_rev" | sha256sum
qemu_archive_sha256=bf70d3e164f6b4e74ca792ac561f0e770315d03cee950bcc4d82c9072ac906f0
