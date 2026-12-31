"""Compare public release metadata with a local OTA cache. Python 3.11+.

Development only. Downloads metadata, never an OTA. Does not edit the Rust
registry, unpack archives, or assume that a release is supported by a board.
"""
import argparse
import concurrent.futures
import hashlib
import json
import re
import subprocess
import sys
import tempfile
from collections import defaultdict
from pathlib import Path
from urllib.parse import unquote

PRIMARY = "AstralSightStudios/MiWearFirmwareArchives"
MIRROR = "hrk666666/firmware-archives-public"
ARCHIVES = (PRIMARY, MIRROR)
UPDATER = "XiaomiFirmwareUpdaterReleases/wearables_firmware"
GLOBAL = "Aser-Mohamed/MiWatchesFirmwareArchive"
FULL = re.compile(r"([\w.-]+)_v([.\d]+)_full_([0-9a-f]{8})\.bin")
TARGET = re.compile(r"(?:mijia|miwear)\.watch\.[nopqr]6[2-7][a-z0-9]*$")
VERSION = re.compile(r"(.+)-(\d+(?:\.\d+){2,})$")
# The display names in this archive are not product identifiers.
GLOBAL_PRODUCTS = {
    "Xiaomi_Watch_S3_Global": "mijia.watch.n62w",
    "Xiaomi_Watch_S4_Global": "mijia.watch.o62gl",
    "REDMI_Watch_6_Global": "miwear.watch.p65gl",
}


def downloads(repo, tag, html):
    prefix = f"/{repo}/releases/download/{tag}/"
    for item in html.split("</li>"):
        link = re.search(r'href="([^"]+/releases/download/[^"]+)"', item)
        if not link:
            continue
        path = unquote(link[1])
        if not path.startswith(prefix):
            raise ValueError(f"unexpected release link in {repo}/{tag}")
        name = path.removeprefix(prefix)
        if Path(name).name != name or "\\" in name:
            raise ValueError(f"invalid asset name {name}")
        yield name, "https://github.com" + link[1], item


def release_page(repo, tag, html):
    """Bind each SHA to its own asset. Exclude source archives and deltas."""
    for name, url, item in downloads(repo, tag, html):
        if repo in ARCHIVES:
            match = FULL.fullmatch(name)
            if not match:
                continue
            product, version, short = match.groups()
            if not tag.startswith(f"firmware-{product}-v{version}-"):
                raise ValueError(f"mismatched release {tag} / {name}")
        elif repo == UPDATER:
            product, version = VERSION.fullmatch(tag).groups()
            if not name.endswith(f"_upd_{product}.bin"):
                continue
        elif repo == GLOBAL:
            stem, _, version = tag.rpartition("_")
            product = GLOBAL_PRODUCTS.get(stem)
            if not product or not name.endswith(".zip"):
                continue
        else:
            raise ValueError(repo)
        hashes = set(re.findall(r"sha256:([a-f0-9]{64})\b", item))
        if len(hashes) != 1:
            raise ValueError(f"missing or ambiguous digest for {name}")
        digest = hashes.pop()
        if repo in ARCHIVES and not digest.startswith(short):
            raise ValueError(f"digest mismatch for {name}")
        yield product, version, url, digest, None


def mirror_index(payload):
    for device in payload["devices"]:
        for release in device["releases"]:
            for asset in release["full"]:
                name = asset["file"]
                match = FULL.fullmatch(name)
                if not match:
                    raise ValueError(f"invalid full OTA filename in mirror: {name}")
                product, version, short = match.groups()
                if (product != device["code"] or "v" + version != release["version"]
                        or short != asset["hash"] or asset["url"].split("/")[-1] != name):
                    raise ValueError(f"inconsistent mirror metadata for {name}")
                yield product, version, asset["url"], short, int(asset["size"])


def inventory(rows, cache):
    """Keep aliases separate. Never merge packages on a short hash alone."""
    files = {}
    by_digest = defaultdict(list)
    if cache:
        for path in sorted(cache.iterdir()):
            if path.suffix.lower() not in (".bin", ".zip") or path.is_symlink() or not path.is_file():
                continue
            with path.open("rb") as stream:
                digest = hashlib.file_digest(stream, "sha256").hexdigest()
            size = path.stat().st_size
            files[path.name] = (digest, size)
            by_digest[digest].append(path.name)

    checked = {}
    for product, version, url, digest, size in rows:
        name = unquote(url.split("/")[-1])
        key = product, version, name
        entry = checked.setdefault(key, {"product": product, "version": version,
                                         "file": name, "sources": []})
        # A mirror release and its index may refer to the exact same URL.
        # Keep checking both rows, including the size from the index.
        if url not in entry["sources"]:
            entry["sources"].append(url)
        previous = entry.get("sha256", "")
        if not (digest.startswith(previous) or previous.startswith(digest)):
            raise ValueError(f"archives disagree on digest for {name}")
        entry["sha256"] = max(previous, digest, key=len)
        if size is not None:
            if entry.get("bytes", size) != size:
                raise ValueError(f"archives disagree on size for {name}")
            entry["bytes"] = size

    sizes = {}
    for key in sorted(checked):
        entry = checked[key]
        name = entry["file"]
        actual = files.get(name)
        digest = entry.pop("sha256")
        if actual is not None:
            if not actual[0].startswith(digest) or entry.get("bytes", actual[1]) != actual[1]:
                raise ValueError(f"local file mismatch for {name}")
            digest, entry["bytes"] = actual
        if len(digest) == 64:
            entry["sha256"] = digest
            if digest in by_digest:
                matches = by_digest[digest]
                size = files[matches[0]][1]
                if entry.get("bytes", size) != size:
                    raise ValueError(f"local size mismatch for {name}")
                entry["local"] = matches
                entry["bytes"] = size
            if "bytes" in entry and sizes.setdefault(digest, entry["bytes"]) != entry["bytes"]:
                raise ValueError(f"conflicting sizes for identical OTA {name}")
        else:
            entry["sha256_prefix"] = digest
        yield entry


def metadata(directory, refresh, key, *cmd):
    path = directory / key
    if refresh:
        data = subprocess.check_output(cmd, timeout=90)
        path.write_bytes(data)
    try:
        return path.read_text(encoding="utf-8")
    except FileNotFoundError as exc:
        raise FileNotFoundError(f"missing {path}, run audit.py with --refresh") from exc


def tags(directory, refresh, repo):
    refs = metadata(directory, refresh, repo.split("/")[0] + ".refs", "git", "ls-remote",
                    "--tags", "--refs", f"https://github.com/{repo}.git")
    for line in refs.splitlines():
        tag = line.split("refs/tags/")[-1]
        if not re.fullmatch(r"[\w.-]+", tag):
            continue
        if repo in ARCHIVES and not tag.startswith("firmware-"):
            continue
        if repo == UPDATER:
            match = VERSION.fullmatch(tag)
            if not match or not TARGET.fullmatch(match[1]):
                continue
        yield tag


def download_metadata(directory, refresh, key, url):
    return metadata(directory, refresh, key, "curl", "-q", "-fsSL", "--proto", "=https", url)


def asset_page(directory, refresh, repo, tag):
    url = f"https://github.com/{repo}/releases/expanded_assets/{tag}"
    page = download_metadata(directory, refresh, f"{repo.split('/')[0]}-{tag}.html", url)
    if "Box-row" not in page and "/releases/download/" not in page:
        raise ValueError(f"unrecognized asset list {url}")
    return page


def discover(directory, refresh):
    def assets(pair):
        repo, tag = pair
        return list(release_page(repo, tag, asset_page(directory, refresh, repo, tag)))

    jobs = [(repo, tag) for repo in (*ARCHIVES, UPDATER, GLOBAL)
            for tag in tags(directory, refresh, repo)]
    with concurrent.futures.ThreadPoolExecutor(max_workers=3) as pool:
        for batch in pool.map(assets, jobs):
            yield from batch

    ref = metadata(directory, refresh, "mirror.ref", "git", "ls-remote",
                   f"https://github.com/{MIRROR}.git", "HEAD").split()[0]
    url = f"https://raw.githubusercontent.com/{MIRROR}/{ref}/docs/data.json"
    yield from mirror_index(json.loads(download_metadata(directory, refresh, "mirror.json", url)))


def scan(directory, cache, refresh=False):
    def collect(source):
        rows = [r for r in discover(source, refresh) if TARGET.fullmatch(r[0])]
        if not rows:
            raise ValueError("no full OTA metadata")
        return list(inventory(rows, cache))

    if not refresh:
        return collect(directory)
    # Never mix partially fetched pages and new tag lists into an offline
    # snapshot. Publish only after all sources and local hashes agree.
    directory.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=directory) as scratch:
        staging = Path(scratch)
        entries = collect(staging)
        for path in sorted(staging.iterdir(), key=lambda p: p.suffix in (".refs", ".ref")):
            path.replace(directory / path.name)
        return entries


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("metadata", type=Path, help="private directory for release metadata")
    parser.add_argument("--refresh", action="store_true", help="fetch new metadata via git and curl")
    parser.add_argument("--cache", type=Path, help="also hash local OTA files (read-only)")
    args = parser.parse_args()
    entries = scan(args.metadata, args.cache, args.refresh)
    json.dump(entries, sys.stdout, indent=2, ensure_ascii=False)
    print()


if __name__ == "__main__":
    main()
