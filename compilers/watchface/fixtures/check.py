"""Compile the prepared cases and check native records against the target catalog."""

import argparse
import json
from pathlib import Path
import re
import subprocess
import tempfile
import xml.etree.ElementTree as ET


HERE = Path(__file__).resolve().parent
SOLSTICE = HERE.parents[2] / "examples/watchface/solstice/watchface.xml"
GROUPS = {"card", "color", "cycle", "duet", "solo", "swap"}


def check_records(case, target, pages):
    records = pages[0]["records"]
    kinds = [r["type"] for r in records]
    assert records
    if case in {"row", "fprj"}:
        positions = [(r["x"], r["y"]) for r in records if r["type"] == "element"]
        assert positions == [(0, 220), (64, 220)]
    elif case == "card":
        taps = {r["id"]: r for r in records if r.get("name") == "tap"}
        bounds = sorted((r["flags"], r["width"], r["height"]) for r in taps.values())
        assert bounds == [(0x1263, 60, 40), (0x1283, 60, 40)]
        children = (c for r in records for c in r.get("children", []))
        assert [(c["x"], c["y"]) for c in children if c["target"] in taps] == [(95, 145)] * 2
    elif case == "weather":
        atlas, = [r for r in records if r.get("source") == "7832"]
        assert atlas["values"] == [-2147483648, 37, 38, 40, 2147483647]
        assert atlas["missing_frame"] == 4
    elif case in {"swap", "color", "solo", "duet"}:
        assert kinds.count("switch") == 1
        if case != "color":
            key = "1821" if case == "swap" else "1823"
            assert sum(r.get("source") == key for r in records) == 1
    elif case == "ring":
        tiles = [r for r in records if r["type"] == "selection"]
        assert len(tiles) == 8 and all(r["source"] == "0821" for r in tiles)
        assert {v for r in tiles for v in r["values"]} == set(range(0, 8001, 10))
    elif case == "solstice":
        assert [p["mode"] for p in pages] == ["normal", "aod"]
        assert ("switch" in kinds) == target["conditional_groups"]
        assert ("options" in kinds) == target["timezone_picker"]
        assert any(r.get("source") == "0821" for r in records) != target["timezone_picker"]
        assert all(r["type"] != "selection" for r in pages[1]["records"])


def check_case(compiler, case, src, target, face):
    # Use an offline test ID with leading zeroes. Nothing is installed.
    ident = "00087112001"
    result = subprocess.run(
        [compiler, "compile", "-p", src, "--target", target["id"], "--id", ident, "-o", face],
        capture_output=True, text=True, encoding="utf-8",
    )
    reason = None
    if case in GROUPS and not target["conditional_groups"]:
        reason = "实时条件分组"
    elif case == "weather" and not target["weather_icon"]:
        reason = "weather_icon"
    if reason:
        message = result.stderr + result.stdout
        assert result.returncode and not face.exists(), "unexpected product"
        assert reason in message and re.search(r"行 \d+ 列 \d+", message), message
        return False
    assert result.returncode == 0, result.stderr + result.stdout
    info = json.loads(subprocess.check_output([compiler, "inspect", "--details", face]))
    version = 2560 if case == "fprj" else int(ET.parse(src).getroot().attrib["version"])
    assert info["watchface_id"] == ident and info["version"] == version
    assert info["bytes"] == face.stat().st_size
    check_records(case, target, info["pages"])
    return True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("prepared", type=Path, help="directory printed by compilers/watchface/fixtures/prepare.sh")
    parser.add_argument("--target", help="one resource ID, by default all targets")
    args = parser.parse_args()
    if not __debug__:
        parser.error("run without -O to enable assertions")
    compiler = args.compiler.resolve()
    targets = json.loads(subprocess.check_output([compiler, "targets"]))
    if args.target:
        targets = [t for t in targets if t["id"] == args.target]
        if not targets:
            parser.error(f"unknown target {args.target}")
    cases = {p.stem: args.prepared / p.stem / "watchface.xml" for p in sorted(HERE.glob("*.xml"))}
    cases["solstice"] = SOLSTICE
    cases["fprj"] = args.prepared / "fprj/row.fprj"
    for target in targets:
        built = rejected = 0
        with tempfile.TemporaryDirectory() as folder:
            for case, src in cases.items():
                if case == "fprj" and target["device_type"] != 466:
                    continue
                try:
                    if check_case(compiler, case, src, target, Path(folder) / f"{case}.face"):
                        built += 1
                    else:
                        rejected += 1
                except Exception as exc:
                    raise RuntimeError(f"{target['id']} {case}") from exc
        print(f"{target['id']}  {built} built, {rejected} expected diagnostics", flush=True)


if __name__ == "__main__":
    main()
