#!/usr/bin/env bash
# Shared by the Windows and Linux builds. Pin a commit, never a moving branch.
qemu_repo=https://github.com/cciccicu/qemu-miwear.git
qemu_rev=ca4debe70dd412390f30f546b7fee9d4d98ea786
# git archive --format=tar.gz --prefix=qemu-miwear/ "$qemu_rev" | sha256sum
qemu_archive_sha256=d4ffef07281dd2f82cf9d84fdcc6f66a86b36e60c5227afdf4da9d37fe165011
