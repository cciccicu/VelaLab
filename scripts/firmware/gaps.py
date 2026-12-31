"""Look for missing full OTAs in deltas and optional local mirror history."""
import argparse
import json
import os
import re
import subprocess
from collections import defaultdict
from pathlib import Path

from audit import ARCHIVES, TARGET, asset_page, discover, downloads, mirror_index, tags

DELTA = re.compile(r"([\w.-]+)_v(\d+(?:\.\d+)+)_from_v(\d+(?:\.\d+)+)_incremental_([a-f0-9]{8})\.bin")


def hints(directory):
    # Enumerate the recorded refs, never stale pages left by earlier refreshes.
    for repo in ARCHIVES:
        for tag in tags(directory, False, repo):
            page = asset_page(directory, False, repo, tag)
            for name, _, _ in downloads(repo, tag, page):
                match = DELTA.fullmatch(name)
                if match:
                    product, target, source, _ = match.groups()
                    if not tag.startswith(f"firmware-{product}-v{target}-"):
                        raise ValueError(f"mismatched release {tag} / {name}")
                    yield product, source, target

    mirror = json.loads((directory / "mirror.json").read_text(encoding="utf-8"))
    for device in mirror["devices"]:
        for release in device["releases"]:
            for asset in release["incrementals"]:
                product = device["code"]
                name = asset["file"]
                match = DELTA.fullmatch(name)
                if (not match or match[1] != product or "v" + match[2] != release["version"]
                        or "v" + match[3] != asset["from"] or match[4] != asset["hash"]
                        or asset["url"].split("/")[-1] != name):
                    raise ValueError(f"inconsistent mirror metadata for {name}")
                yield product, match[3], match[2]


def gaps(full, deltas):
    """A same-version release under a different product is a lead, never proof."""
    result = {"from": defaultdict(set), "to": defaultdict(set)}
    for product, source, target in deltas:
        if TARGET.fullmatch(product):
            for key, version in (("from", source), ("to", target)):
                if (product, version) not in full:
                    result[key][product].add(version)
    return {key: {name: sorted(versions, key=lambda v: tuple(map(int, v.split("."))))
                  for name, versions in group.items()}
            for key, group in result.items()}


def mirror_history(directory, repo):
    """Compare recorded files, not short hashes or today's mutable branch tip."""
    def git(*args):
        return subprocess.check_output(
            ["git", "-C", repo, *args], timeout=60,
            env={**os.environ, "GIT_ALLOW_PROTOCOL": "", "GIT_NO_LAZY_FETCH": "1"})

    ref = (directory / "mirror.ref").read_text(encoding="utf-8").strip().partition("\t")[0]
    if not re.fullmatch(r"[0-9a-f]{40}", ref):
        raise ValueError("invalid mirror revision")
    if git("rev-parse", "--is-shallow-repository").strip() != b"false":
        raise ValueError("mirror history needs a complete clone")
    index = "docs/data.json"
    snapshot = (directory / "mirror.json").read_bytes()
    if git("cat-file", "blob", f"{ref}:{index}") != snapshot:
        raise ValueError("mirror snapshot disagrees with recorded revision")

    def files(payload):
        for product, version, url, prefix, size in mirror_index(json.loads(payload)):
            if TARGET.fullmatch(product):
                yield (product, version, url.rsplit("/", 1)[1], prefix, size), url

    current = dict(files(snapshot))
    # Follow merged histories as well. One merge may appear once per parent.
    log = git("log", "--full-history", "--no-renames", "-m", "--diff-filter=AM",
              "--format=%H", ref, "--", index)
    revisions = dict.fromkeys(log.decode("ascii").splitlines())
    if not revisions:
        raise ValueError("missing mirror history")
    seen = {}
    for revision in revisions:
        for key, url in files(git("cat-file", "blob", f"{revision}:{index}")):
            seen.setdefault(key, (revision, url))
    missing = []
    for key in sorted(seen.keys() - current.keys()):
        product, version, name, prefix, size = key
        revision, url = seen[key]
        missing.append(dict(product=product, version=version, file=name, sha256_prefix=prefix,
                            bytes=size, revision=revision, url=url))
    return dict(revision=ref, snapshots=len(revisions), files=len(seen), unlisted=missing)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("metadata", type=Path, help="existing audit.py metadata directory")
    parser.add_argument("--mirror-history", type=Path, help="complete local mirror clone")
    args = parser.parse_args()
    path = args.metadata
    packages = {(product, version) for product, version, *_ in discover(path, False)}
    result = gaps(packages, hints(path))
    if args.mirror_history:
        result["history"] = mirror_history(path, args.mirror_history)
    print(json.dumps(result, indent=2, sort_keys=True))
