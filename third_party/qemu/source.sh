#!/usr/bin/env bash
# Shared by all hosts. Pin a commit, never a moving branch.
qemu_repo=https://github.com/cciccicu/qemu-miwear.git
qemu_rev=855821b3b166a9b97bbeeef6cb0799a46042cf6a
# git archive --format=tar.gz --prefix=qemu-miwear/ "$qemu_rev" | sha256sum
qemu_archive_sha256=c0dc7dc1a423a635710e3bd5e3b4b9c89923393b5bdd3c6f9fa88d13cd1ba579
