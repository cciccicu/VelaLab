"""Compile the prepared cases and check native records against the target catalog."""

import argparse
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import xml.etree.ElementTree as ET


HERE = Path(__file__).resolve().parent
EXAMPLES = HERE.parents[2] / "examples/watchface"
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
    elif case == "trail":
        sources = [r["source"] for r in records if r["type"] == "selection"]
        assert sources == ["1811"] * 4 + ["1911"] * 2 + ["0841"]
        taps = [(r["width"], r["height"]) for r in records if r.get("name") == "tap"]
        assert taps == [(176, 98), (176, 24)]
    elif case == "meridian":
        world = target["timezone_picker"]
        assert ("options" in kinds) == world
        source = "3014" if world else "3011"
        selections = [r for r in records if r["type"] == "selection"]
        path = [r for r in selections if r["source"] == source]
        assert 1 <= len(path) <= 8
        atlases = {r["id"]: r["image"] for r in records if r["type"] == "atlas"}
        values = set()
        for tile in path:
            values.update(tile["values"] or range(len(atlases[tile["atlas"]]["frames"])))
        assert values == set(range(24))
        others = [r["source"] for r in selections if r["source"] != source]
        assert others == (["4014"] if world else ["2012", "1012"])
        expected = ["3014", "1014", "3011", "1011"] if world else ["3011", "1011", "1812"]
        assert [r["source"] for r in records if r["type"] == "digits"] == expected
    elif case == "deck":
        assert [p["mode"] for p in pages] == ["normal", "aod"]
        reels = [r for r in records if r["type"] == "pointer"]
        assert len(reels) == 2 and reels[0]["image"] == reels[1]["image"]
        assert all(r["source"] == "1811" and r["range"] == [0, 60]
                   and r["sweep_tenths"] == 3600 for r in reels)
        weekday, level = [r for r in records if r["type"] == "selection"]
        assert weekday["source"] == "2012"
        assert level["source"] == "0841" and level["values"] == [0, 1, 20, 40, 60, 80]
        assert [r["source"] for r in records if r["type"] == "digits"] == [
            "1812", "3011", "1011", "0821", "0841"
        ]
        assert [r["flags"] for r in records if r["type"] == "group"] == [
            0x1453, 0x1263, 0x5133, 0x5163
        ]
        assert bool(pages[0]["theme"].get("background_image")) == (target["indexed_layout"] == "named")
        assert [r["source"] for r in pages[1]["records"] if "source" in r] == ["3011", "1011"]
    elif case == "transit":
        assert [p["mode"] for p in pages] == ["normal", "aod"]
        for page in pages:
            assert [r["source"] for r in page["records"] if r["type"] == "digits"] == ["3011", "1011"]
        assert not any(r["type"] == "selection" for r in pages[1]["records"])
        assert [r["sources"] for r in records if r["type"] == "system_text"] == [
            ["5E12", "1012", "1812"], ["0821", "0841"]]
        by_id = {r["id"]: r for r in records if "id" in r}
        layers = [by_id[r["target"]] for r in records if r["type"] == "element"]
        assert [r["flags"] for r in layers if r["type"] == "group"] == [0x1453, 0x1263, 0x1133]
        tiles = [i for i, r in enumerate(layers) if r.get("source") == "1811"]
        assert tiles == list(range(tiles[0], tiles[0] + 4))
        city, bridge = layers[tiles[0] - 1], layers[tiles[-1] + 1]
        assert city["name"] == "tap" and city["flags"] == 0x1263
        assert bridge["type"] == "image" and bridge["image"]["width"] < city["width"] / 2
    elif case == "flight":
        assert [p["mode"] for p in pages] == ["normal", "aod"]
        sources = [r["source"] for r in records if r["type"] == "selection"]
        assert sources == ["2012", "1012"] + ["1811"] * 5
        assert all(r["type"] != "selection" for r in pages[1]["records"])
        groups = [r for r in records if r["type"] == "group"]
        assert [r["flags"] for r in groups] == [0x1453, 0x1263, 0x5133, 0x5163]
        assert [len(r["children"]) for r in groups if r["layout"]] == [2, 2]
        by_id = {r["id"]: r for r in records if "id" in r}
        layers = [by_id[r["target"]] for r in records if r["type"] == "element"]
        tiles = [i for i, r in enumerate(layers) if r.get("source") == "1811"]
        assert tiles == list(range(tiles[0], tiles[0] + 5))
        sky = layers[tiles[0] - 1]
        cloud, = [r for r in layers[tiles[-1] + 1:] if r["type"] == "image"]
        assert sky["type"] == "image" and sky["image"]["width"] == target["canvas"][0]
        for dim in ("width", "height"):
            assert 0 < cloud["image"][dim] < sky["image"][dim] / 4
    elif case == "meters":
        assert [r["source"] for r in records if r["type"] == "pointer"] == ["1811"]
        cells = [(r["source"], r["missing_frame"]) for r in records if r["type"] == "selection"]
        assert cells == [("1911", 10), ("2831", 11)] * 3
        hits = [(r["flags"], r["width"], r["height"]) for r in records if r["type"] == "group"]
        assert hits == [(0x1453, 84, 76)] + [(0x1263, 84, 76)] * 4 + [(0x1263, 84, 28)] * 2
    elif case == "orbit":
        assert [p["mode"] for p in pages] == ["normal", "aod"]
        for page, extra in zip(pages, [["1811", "0841"], []]):
            hands = [r["source"] for r in page["records"] if r["type"] == "pointer"]
            assert hands == ["0811", "1011"] + extra
        assert [r["source"] for r in records if r["type"] == "progress"] == ["1811", "1911"]
        assert [r["flags"] for r in records if r["type"] == "group"] == [0x1263]
    elif case == "regatta":
        assert [p["mode"] for p in pages] == ["normal", "aod"]
        for page in pages:
            hands = [r for r in page["records"] if r["type"] == "pointer"]
            assert [r["source"] for r in hands] == ["0811", "1011"]
            assert [r["sweep_tenths"] for r in hands] == [7200, 3600]
        assert all(r["type"] != "selection" for r in pages[1]["records"])
        ticks = [r for r in records if r["type"] == "selection" and r["source"] == "1811"]
        assert len(ticks) == 8 and all(r["values"][0] == 0 for r in ticks)
        assert {v for r in ticks for v in r["values"]} == set(range(61))
        extra = target["shape"] != "round"
        assert [r["source"] for r in records if r["type"] == "digits"] == ["1812"] + ["0821"] * extra
        taps = [r["flags"] for r in records if r.get("name") == "tap"]
        assert taps == [0x1263, 0x1453] + [0x1133] * extra
    elif case == "pace":
        tiles = [r for r in records if r["type"] == "selection"]
        assert 1 <= len(tiles) <= 8 and all(r["source"] == "1021" for r in tiles)
        # Compare only the dynamic course, excluding previews and glyphs.
        atlases = {r["id"]: r["image"] for r in records if r["type"] == "atlas"}
        pixels, values = 0, set()
        for tile in tiles:
            atlas = atlases[tile["atlas"]]
            count = len(atlas["frames"])
            values.update(tile["values"] or range(count))
            pixels += atlas["width"] * atlas["height"] * count
        assert values == set(range(101)) and pixels < 140_000
        digits = [r for r in records if r["type"] == "digits"]
        extra = ["3852"] if target["training_metrics"] else []
        assert [r["source"] for r in digits] == ["3011", "1011", "0821", "1021", "2021", "0829"] + extra
        assert [r["digits"] for r in digits[3:5]] == [3, 5]
        groups = [r for r in records if r["type"] == "group"]
        lines = [r for r in groups if r["layout"]]
        assert len(lines) == 2 + len(extra)
        assert [child["target"] for child in lines[0]["children"]] == [r["id"] for r in digits[3:5]]
        actions = [r for r in groups if not r["layout"]]
        assert actions[0]["flags"] == 0x1133
        assert any(r["flags"] == 0x1393 for r in actions) == target["training_metrics"]
        if target["workout_shortcuts"]:
            assert (actions[-1]["flags"], actions[-1]["parameter"]) == (0x30F3, 3)
        else:
            assert actions[-1]["flags"] == 0x10F3
    elif case in {"portal", "guide"}:
        script, = [r for r in records if r["type"] == "app_file"]
        assert script["path"].split("/", 1)[1] == "lua/guide.lua"
        assert script["content_bytes"] == (HERE / "portal/lua/guide.lua").stat().st_size
        elements = [r["target"] for r in records if r["type"] == "element"]
        if case == "guide":
            assert elements == [script["id"]]
        else:
            assert script["id"] not in elements
            guide, timer = [r for r in records if r["type"] == "group"]
            assert (guide["flags"], guide["parameter"]) == (0x3383, script["id"])
            assert timer["flags"] == 0x1263
    elif case == "pocket":
        files = {r["path"].split("/", 1)[1]: r for r in records if r["type"] == "app_file"}
        elements = {r["target"] for r in records if r["type"] == "element"}
        expected = set()
        if target["lua_entry"]:
            expected.update(["lua/main.lua", "lua/drop.bin"])
            pixels = {"TRUE_COLOR_ALPHA16": 3, "TRUE_COLOR_ALPHA32": 4}
            assert files["lua/drop.bin"]["content_bytes"] == 4 + 32 * 32 * pixels[target["lua_native_alpha"]]
            assert files["lua/main.lua"]["id"] in elements
        if target["lua_shortcuts"]:
            expected.add("lua/guide.lua")
        assert set(files) == expected
        shortcut = [r for r in records if r["type"] == "group"][-1]
        if target["lua_shortcuts"]:
            assert shortcut["flags"] == 0x3383
            assert shortcut["parameter"] == files["lua/guide.lua"]["id"]
            assert shortcut["parameter"] not in elements
        else:
            assert shortcut["flags"] == 0x1263
        digits = [r["source"] for r in records if r["type"] == "digits"]
        assert digits == ["3011", "1011", "1811"] + ([] if target["lua_entry"] else ["0821", "0841"])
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
    elif case == "portal" and not target["lua_shortcuts"]:
        reason = "使用点击区域打开内置 Lua 页面"
    elif case == "guide" and not target["lua_entry"]:
        reason = "表盘 Lua 脚本"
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


def check_firmware(compiler, source, folder):
    """Use the same resource ID and script, changing just the source's firmware declaration."""
    shutil.copytree(source.parent / "lua", folder / "lua")
    xml = source.read_text(encoding="utf-8")
    entry = folder / "Portal.vwf"
    for key, expected in [("M2401B1@3.1.190", False), ("M2402B1@2.1.59", True)]:
        entry.write_text(xml.replace("<watchface ", f'<watchface firmware="{key}" ', 1), encoding="utf-8")
        view, = json.loads(subprocess.check_output([compiler, "targets", "--details", "-p", entry]))
        assert view["id"] == "xmb9p" and view["model_numbers"] == [key.split("@")[0]]
        assert view["lua_entry"] and view["lua_shortcuts"] == expected
        assert check_case(compiler, "portal", entry, view, folder / "pinned.face") == expected


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("prepared", type=Path, help="directory printed by compilers/watchface/fixtures/prepare.sh")
    parser.add_argument("--target", help="one resource ID, by default all targets")
    args = parser.parse_args()
    if not __debug__:
        parser.error("run without -O to enable assertions")
    compiler = args.compiler.resolve()
    targets = json.loads(subprocess.check_output([compiler, "targets", "--details"]))
    if args.target:
        targets = [t for t in targets if t["id"] == args.target]
        if not targets:
            parser.error(f"unknown target {args.target}")
    cases = {p.stem: args.prepared / p.stem / "main.vwf" for p in sorted(HERE.glob("*.xml"))}
    for name in ["Solstice", "Flight", "Pocket", "Pace", "Regatta", "Orbit", "Deck", "Transit"]:
        cases[name.lower()] = EXAMPLES / name.lower() / f"{name}.vwf"
    cases["fprj"] = args.prepared / "fprj/row.fprj"
    cases["portal"] = args.prepared / "portal/Portal.vwf"
    cases["guide"] = args.prepared / "portal/GuideOnly.vwf"
    for target in targets:
        built = rejected = 0
        with tempfile.TemporaryDirectory() as folder:
            for case, src in cases.items():
                if case == "fprj" and target["device_type"] != 466:
                    continue
                if case == "orbit" and target["canvas"] != [336, 480]:
                    continue
                try:
                    if check_case(compiler, case, src, target, Path(folder) / f"{case}.face"):
                        built += 1
                    else:
                        rejected += 1
                except Exception as exc:
                    raise RuntimeError(f"{target['id']} {case}") from exc
            if target["id"] == "xmb9p":
                check_firmware(compiler, cases["portal"], Path(folder))
                built += 1
                rejected += 1
        print(f"{target['id']}  {built} built, {rejected} expected diagnostics", flush=True)


if __name__ == "__main__":
    main()
