"""Join audit.py, a test-only registry export and optional guest_matrix JSON lines.

A full package can have several filenames and boards. A successful run is
evidence for the selected board and version only. No result is inferred from
an AP digest or from a successful run on the same OTA in a different region.
"""
import argparse
import json
import re
import sys
from collections import defaultdict
from pathlib import Path

MARKER = "VELALAB_OTA "

# Check a single --interact run, including the final live Guest Tools
# observation and power-off. A second attempt cannot fill a missing stage.
SYSTEM = frozenset({
    "setup", "guest", "files", "shell", "tree", "connected", "faces_list",
    "face_roundtrip", "completed", "stop_device",
})
INTERACTIVE = SYSTEM | {
    "apps_list", "install", "launch", "application", "pulsepad", "restart",
    "stop_app", "uninstall",
}


def registry(text):
    records = [json.loads(line.partition(MARKER)[2])
               for line in text.splitlines() if MARKER in line]
    if len(records) != 1 or not isinstance(records[0], list) or not records[0]:
        raise ValueError("expected a single non-empty export_ota_selections result")
    result = {}
    identities = {}
    payloads = {}
    for row in records[0]:
        target = row["target"]
        if target in result or not re.fullmatch(r"[a-z0-9]+@\d+(?:\.\d+)+", target):
            raise ValueError(f"invalid or duplicate selection {target}")
        if not row.get("product"):
            raise ValueError(f"missing product for {target}")
        for key in ("sha256", "ap_sha256"):
            if not re.fullmatch(r"[0-9a-f]{64}", row[key]):
                raise ValueError(f"invalid {key} for {target}")
        if type(row.get("bytes")) is not int or row["bytes"] <= 0:
            raise ValueError(f"invalid byte count for {target}")
        payload = row["ap_sha256"], row["bytes"]
        if payloads.setdefault(row["sha256"], payload) != payload:
            raise ValueError(f"inconsistent AP or size for full OTA at {target}")
        identity = row["sha256"], *payload
        if not row["url"] or identities.setdefault(row["url"], identity) != identity:
            raise ValueError(f"inconsistent OTA URL for {target}")
        result[target] = row
    return result


def count(value, *, minimum=0):
    # A JSON boolean is an int in Python, but cannot be a PID or item count.
    return value if type(value) is int and value >= minimum else None


def run_identity(faults):
    if isinstance(faults, dict):
        pair = faults.get("instance"), faults.get("session")
        if all(isinstance(v, str) and v for v in pair):
            return pair
    return None


def restored_face(extra):
    change = extra.get("face_change")
    if not isinstance(change, dict) or extra["faces"]["count"] < 2:
        return False
    original, other, selected, restored = (
        change.get(key) for key in ("original", "other", "selected", "restored"))
    if not all(isinstance(face, dict) and isinstance(face.get("id"), str) and face["id"]
               for face in (original, other, selected, restored)):
        return False
    return (all(face.get("current") is True for face in (original, selected, restored))
            and original["id"] != other["id"] and selected["id"] == other["id"]
            and restored["id"] == original["id"])


def pulsepad_task(app):
    state = app.get("state")
    if not isinstance(state, dict) or not isinstance(state.get("apps"), list):
        return False
    return app.get("package") == "org.velalab.pulsepad" and any(
        isinstance(task, dict) and task.get("package") == app["package"]
        and task.get("running") is True and count(task.get("pid")) == app["pid"]
        for task in state["apps"])


def missing_system_evidence(row):
    """The same device-level checks apply with or without a quick app service."""
    info, last = row["info"], row["last"]
    # guest_matrix uses one random u32 in the first Guest and NSH
    # exchanges and its complement in the last Guest exchange.
    nonce = count(info.get("echo"))
    if (nonce is None or nonce > 0xffffffff or row["nsh"] != nonce
            or count(last.get("echo")) != (nonce ^ 0xffffffff)):
        yield "evidence.echo"
    faults = row.get("faults")
    if (not run_identity(faults)
            or faults.get("uart") != [] or faults.get("last_reset") is not None
            or faults.get("live_error") is not None or not isinstance(faults.get("live"), dict)
            or faults["live"].get("qmp") != "running"):
        yield "evidence.faults"
    if (count(info.get("service_start_ms")) is None
            or count(last.get("service_start_ms")) != info["service_start_ms"]
            or any(count(info.get(key)) is None or count(last.get(key)) is None
                   or last[key] <= info[key] for key in ("requests", "uptime_ms"))):
        yield "evidence.boot"
    if row.get("screenshot") is not True:
        yield "evidence.screenshot"
    if not restored_face(row["optional"]):
        yield "evidence.face_change"
    timeout = row.get("screen_timeout")
    expected = {"Ok": {"ScreenTimeout": {"Milliseconds": 30_000}}}
    if (not isinstance(timeout, dict) or timeout.get("key") != "ScreenTimeout"
            or timeout.get("live") != expected or timeout.get("published") != expected):
        yield "evidence.screen_timeout"


def missing_app_evidence(app):
    if app.get("screen") is not True:
        yield "evidence.app_screen"
    if app.get("layer") != "active" or count(app.get("nodes"), minimum=1) is None:
        yield "evidence.app_tree"
    if not pulsepad_task(app):
        yield "evidence.task"
    progress = app.get("input")
    if (not isinstance(progress, dict) or progress.get("counter") != "PulsePad / 1"
            or not isinstance(progress.get("detail"), list)
            or not all(text in progress["detail"] for text in ("Keys entered", "1", "Last ten", "3", "Back"))):
        yield "evidence.input"


def evidence(row):
    """Preserve partial progress. Never fold separate attempts into one pass."""
    extra = row.get("optional") or {}
    app = extra.get("app") or {}
    info = row.get("info") or {}
    last = row.get("last") or {}
    if any(sample and sample.get("target") != row["target"] for sample in (info, last)):
        raise ValueError(f"guest reported another target for {row['target']}")
    pid = count(app.get("pid"), minimum=1)
    restart = count(app.get("restart"), minimum=1)
    faces = count((extra.get("faces") or {}).get("count"))
    nodes = count(row.get("nodes"), minimum=1)
    checks = {
        "setup": bool(row.get("setup")),
        "unpaired": row.get("unpaired") is True,
        "guest": bool(info),
        "files": count(row.get("bytes")) == 32785,
        "shell": count(row.get("nsh")) is not None,
        "tree": nodes is not None,
        "connected": extra.get("bluetooth") == "connected",
        "faces_list": faces is not None,
        "face_roundtrip": extra.get("face_roundtrip") is True,
        "apps_list": count(extra.get("apps")) is not None,
        "install": bool(app.get("install")),
        "launch": pid is not None,
        "application": extra.get("application") is True,
        "pulsepad": app.get("pulsepad") is True,
        "restart": pid is not None and restart is not None and restart != pid,
        "stop_app": app.get("stop") is True,
        "uninstall": app.get("uninstalled") is True,
        "completed": row.get("completed") is True and bool(last),
        "stop_device": row.get("stopped") is True,
    }
    passed = [name for name, ok in checks.items() if ok]
    # Scope exceptions by the owning section, never by the message or
    # board. Unknown errors in the device and companion stages still fail.
    errors = list(row.get("errors", {}))
    system = SYSTEM.issubset(passed)
    if system:
        errors.extend(missing_system_evidence(row))
    companion_errors = extra.get("errors", {})
    system = system and not errors and set(companion_errors) <= {"apps", "application"}
    errors.extend("optional." + key for key in companion_errors)
    errors.extend("app." + key for key in app.get("errors", {}))
    complete = system and not errors and INTERACTIVE.issubset(passed)
    if complete:
        errors.extend(missing_app_evidence(app))
    return {"passed": passed, "system": system, "interactive": complete and not errors,
            "errors": errors, "boot_ms": count(row.get("boot_ms")), "nodes": nodes,
            "face_count": faces, "pid": pid, "restart_pid": restart}


def compare(assets, selections, runs):
    packages = defaultdict(list)
    unresolved = []
    sources = {}
    for asset in assets:
        digest = asset.get("sha256")
        if not digest:
            unresolved.append(asset["file"])
            continue
        if not re.fullmatch(r"[0-9a-f]{64}", digest):
            raise ValueError(f"invalid SHA-256 for {asset['file']}")
        for url in asset.get("sources", []):
            if sources.setdefault(url, digest) != digest:
                raise ValueError(f"conflicting release digests for {url}")
        packages[digest].append(asset)

    observed = defaultdict(list)
    unmatched = []
    sessions = {}
    for source, line, row in runs:
        target = row["target"]
        ref = {"source": source, "line": line}
        identity = run_identity(row.get("faults"))
        if identity:
            if identity in sessions:
                raise ValueError(f"{source}:{line}: duplicate guest_matrix session from "
                                 f"{sessions[identity]}")
            sessions[identity] = f"{source}:{line}"
        selected = selections.get(target)
        if selected is None or row.get("ota_url") != selected["url"]:
            # A missing URL can mean an early provisioning failure or a
            # historical run. Do not silently credit it to the current build.
            unmatched.append({**ref, "target": target, **evidence(row)})
            continue
        observed[target].append({**ref, **evidence(row)})

    by_package = defaultdict(list)
    targets = []
    for target, model in sorted(selections.items()):
        digest = model["sha256"]
        by_package[digest].append(target)
        rows = packages.get(digest, [])
        version = target.partition("@")[2]
        if any(a.get("bytes", model["bytes"]) != model["bytes"] for a in rows):
            raise ValueError(f"conflicting byte count for {target}")
        if sources.get(model["url"], digest) != digest:
            raise ValueError(f"selected URL advertises a different OTA for {target}")
        releases = [a for a in rows if a["version"] == version]
        targets.append({**model, "published_as": sorted({a["product"] for a in releases}),
                        "source_listed": any(model["url"] in a.get("sources", [])
                                             for a in releases),
                        "cached": any(a.get("local") for a in rows),
                        "runs": observed[target]})
    discovered = []
    for digest, rows in sorted(packages.items()):
        published = defaultdict(set)
        for asset in rows:
            name = asset["product"] + "@" + asset["version"]
            published[name].update(asset.get("sources", []))
        selected = by_package.get(digest, [])
        identities = {selections[k]["product"] + "@" + k.partition("@")[2]
                      for k in selected}
        missing = sorted(published.keys() - identities)
        discovered.append({"sha256": digest, "published": sorted(published),
                           "selected_by": selected,
                           "unselected_products": {k: sorted(published[k]) for k in missing}})
    return {"packages": discovered, "unresolved": sorted(unresolved),
            "targets": targets, "unmatched_runs": unmatched}


def read_runs(paths):
    for path in paths:
        with path.open(encoding="utf-8") as stream:
            for index, line in enumerate(stream, 1):
                if line.strip():
                    try:
                        row = json.loads(line)
                    except json.JSONDecodeError as error:
                        raise ValueError(f"{path}:{index}: {error.msg}") from error
                    if not isinstance(row, dict) or not isinstance(row.get("target"), str):
                        raise ValueError(f"{path}:{index}: expected a guest_matrix target")
                    yield str(path), index, row


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("assets", type=Path, help="audit.py JSON")
    parser.add_argument("registry", type=Path, help="export_ota_selections test stdout")
    parser.add_argument("runs", type=Path, nargs="*", help="guest_matrix JSON lines")
    args = parser.parse_args()
    data = compare(json.loads(args.assets.read_text(encoding="utf-8")),
                   registry(args.registry.read_text(encoding="utf-8")),
                   read_runs(args.runs))
    json.dump(data, sys.stdout, indent=2, ensure_ascii=False)
    print()


if __name__ == "__main__":
    main()
