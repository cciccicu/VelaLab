"""Compare Flight, Regatta, Deck, Trail, Transit or Pace with the native layers from 'unpack' (requires Pillow)."""

import argparse
from bisect import bisect_right
from functools import lru_cache, reduce
import json
from pathlib import Path
import re

from PIL import Image, ImageChops


def reel(root, records, index):
    """Estimate one native hand independently. Compare only the changing pixels in its hub."""
    hands = {r["id"]: r for r in records if r["type"] == "pointer" and r["source"] == "1811"}
    items = sorted((r["x"], r["y"], r["target"]) for r in records
                   if r["type"] == "element" and r["target"] in hands)
    if len(items) != 2:
        raise ValueError("Deck needs two second hands")
    x, y, key = items[index]
    hand = hands[key]
    if hand["range"] != [0, 60] or hand["start_tenths"] != 0 or hand["sweep_tenths"] != 3600:
        raise ValueError("Unexpected angle mapping")
    image, = [r["image"] for r in records if r["type"] == "image" and r["id"] == hand["image"]]
    with Image.open(root / image["frames"][0]["path"]) as source:
        ink = source.convert("RGBA")
    # Use the dark color of the SVG hub. Rotation is a reference model,
    # not an attempt to reproduce the device's antialiasing or color depth.
    hub = Image.new("RGB", ink.size, (8, 9, 12))
    hub.paste(ink, mask=ink)
    frames = [hub.rotate(-6 * s, Image.Resampling.BILINEAR, center=tuple(hand["pivot"]),
                         fillcolor=(8, 9, 12)) for s in range(60)]
    return (x, y, x + ink.width, y + ink.height), changes(frames), frames


def changes(frames):
    mask = Image.new("L", frames[0].size)
    for canvas in frames[1:]:
        delta = ImageChops.difference(canvas, frames[0])
        mask = reduce(ImageChops.lighter, delta.split(), mask)
    return mask.point(lambda x: 255 if x else 0)


def references(root, ones=False, right_reel=False):
    manifest = json.loads((root / "manifest.json").read_text(encoding="utf-8"))
    records = manifest["pages"][0]["records"]
    if manifest["title"] == "Deck" and not ones:
        return reel(root, records, int(right_reel))
    expected = {("Flight", False): ("1811", 60, 5), ("Regatta", False): ("1811", 60, 8),
                ("Trail", False): ("1811", 60, 4), ("Trail", True): ("1911", 10, 2),
                ("Transit", False): ("1811", 60, 4), ("Pace", False): ("1021", 101, None)}
    key = manifest["title"], ones
    if key not in expected:
        raise ValueError("Use Flight, Regatta, Deck, Trail, Transit or Pace. Only Trail supports --ones.")
    source, period, fixed_tiles = expected[key]
    images = {r["id"]: r for r in records if r["type"] in ("image", "selection", "atlas", "group")}

    @lru_cache(None)
    def frame(key, index=0):
        file = images[key]["image"]["frames"][index]["path"]
        with Image.open(root / file) as pixels:
            return pixels.convert("RGBA")

    # Preserve paint order, including the cloud in front of Flight's tiles.
    # Other live instruments never cover the moving pixels of this source.
    layers, tiles = [], []
    for r in records:
        if r["type"] != "element" or r["target"] not in images:
            continue
        target = images[r["target"]]
        item = (r["x"], r["y"], target)
        if target["type"] == "group" and target.get("name") == "tap":
            # A vector with an action stores the static background in the
            # hit area. This includes the track in Pace and the city in Transit.
            for child in target["children"]:
                layer = images.get(child["target"])
                if layer and layer["type"] == "image":
                    layers.append((r["x"] + child["x"], r["y"] + child["y"], layer))
            continue
        if target.get("source") == source:
            tiles.append(item)
        elif target["type"] != "image":
            continue
        layers.append(item)
    if not 1 <= len(tiles) <= 8 or (fixed_tiles and len(tiles) != fixed_tiles):
        raise ValueError(f"Unexpected tile count for {source}: {len(tiles)}")
    left = min(x for x, y, t in tiles)
    top = min(y for x, y, t in tiles)
    right = max(x + frame(t["atlas"]).width for x, y, t in tiles)
    bottom = max(y + frame(t["atlas"]).height for x, y, t in tiles)
    size = right - left, bottom - top
    frames = []
    for value in range(period):
        canvas = Image.new("RGB", size)
        for x, y, tile in layers:
            if tile["type"] == "image":
                pixels = frame(tile["id"])
                canvas.paste(pixels, (x - left, y - top), pixels)
                continue
            # The encoder omits the table for consecutive indices starting
            # at zero. Both forms keep their final frame above the range.
            values = tile["values"]
            index = bisect_right(values, value) - 1 if values else value
            end = len(images[tile["atlas"]]["image"]["frames"]) - 1
            pixels = frame(tile["atlas"], min(end, max(0, index)))
            canvas.paste(pixels, (x - left, y - top), pixels)
        frames.append(canvas)
    return (left, top, right, bottom), changes(frames), frames


def order(path):
    return [int(t) if t.isdigit() else t for t in re.split(r"(\d+)", path.name)]


def sample(box, frames, mask=None):
    count = 3 * (mask.histogram()[255] if mask is not None else frames[0].width * frames[0].height)
    if count == 0:
        raise ValueError("The sampled layers have no visible changes")

    def compare(capture):
        shot = capture.crop(box).convert("RGB")

        def error(reference):
            hist = ImageChops.difference(shot, reference).histogram(mask)
            return sum((i % 256) * n for i, n in enumerate(hist)) / count

        (best, value), (next_best, _) = sorted((error(f), s) for s, f in enumerate(frames))[:2]
        return value, best, next_best

    return compare


def transit_clock(root, records, offset):
    """Read the four cells independently, without using the train or the host clock."""
    by_id = {r["id"]: r for r in records if "id" in r}
    cells = []
    for source in ("3011", "1011"):
        number, = [r for r in records if r["type"] == "digits" and r["source"] == source]
        item, = [r for r in records if r.get("target") == number["id"]]
        atlas = by_id[number["atlas"]]["image"]
        w, h = atlas["width"], atlas["height"]
        if number["digits"] != 2 or number["spacing"] or len(atlas["frames"]) != 10:
            raise ValueError("Expected two fixed-width digits in Transit")
        frames = []
        for frame in atlas["frames"]:
            with Image.open(root / frame["path"]) as image:
                ink = image.convert("RGBA")
            glyph = Image.new("RGB", (w, h))
            glyph.paste(ink, mask=ink)
            frames.append(glyph)
        x, y = item["x"] + offset[0], item["y"] + offset[1]
        for i in range(2):
            cells.append(sample((x + i * w, y, x + (i + 1) * w, y + h), frames))

    def read(capture):
        results = [cell(capture) for cell in cells]
        a, b, c, d = [v for v, _, _ in results]
        return 10 * a + b, 10 * c + d, max(e for _, e, _ in results), min(f - e for _, e, f in results)

    return read


def matcher(root, offset, ones=False, right_reel=False):
    box, mask, frames = references(root, ones, right_reel)
    crop = tuple(coord + shift for coord, shift in zip(box, offset * 2))
    return len(frames), sample(crop, frames, mask)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("unpacked", type=Path)
    parser.add_argument("screenshots", nargs="+", type=Path)
    parser.add_argument("--offset", type=int, nargs=2, default=(0, 0), metavar=("DX", "DY"),
                        help="Constant displacement of the whole UI in pixels")
    parser.add_argument("--ones", action="store_true", help="Compare Trail's pin with the arrow on the same screen")
    args = parser.parse_args()
    period, compare = matcher(args.unpacked, args.offset, args.ones)
    arrow = matcher(args.unpacked, args.offset)[1] if args.ones else None
    manifest = json.loads((args.unpacked / "manifest.json").read_text(encoding="utf-8"))
    title = manifest["title"]
    right = matcher(args.unpacked, args.offset, right_reel=True)[1] if title == "Deck" else None
    clock = transit_clock(args.unpacked, manifest["pages"][0]["records"], args.offset) if title == "Transit" else None
    last_minute = None
    found = set()
    previous = None
    jumps = []
    mismatches, dark = [], []
    field = {101: "percent", 60: "second", 10: "ones"}[period]
    print("capture", field, "RGB-MAE runner-up" + (" HH:MM worst-digit-MAE min-gap" if clock else ""))

    for path in sorted(args.screenshots, key=order):
        with Image.open(path) as capture:
            # A screen-off capture can otherwise be mistaken for frame 00.
            if not capture.convert("RGB").getbbox():
                print(path.name, "black screen")
                dark.append(path.name)
                continue
            value, best, next_best = compare(capture)
            details = ""
            if clock:
                h, m, error, gap = clock(capture)
                details = f" {h:02}:{m:02} {error:.3f} {gap:.3f}"
                minute = h * 60 + m
                # Report missing samples (e.g. 59 to 01) separately from a
                # minute that failed to advance as the train crossed midnight.
                wrap = previous is not None and value < previous
                if h >= 24 or m >= 60 or (last_minute is not None and minute != (last_minute + wrap) % 1440):
                    mismatches.append(f"{path.name} ({h:02}:{m:02}:{value:02})")
                last_minute = minute
            if right:
                other, _, _ = right(capture)
                if other != value:
                    mismatches.append(f"{path.name} (left {value:02}, right {other:02})")
            if arrow:
                second, _, _ = arrow(capture)
                if second % 10 != value:
                    mismatches.append(f"{path.name} (arrow {second:02}, pin {value})")
        print(f"{path.name} {value:02} {best:.3f} {next_best:.3f}{details}")
        if previous is not None and value not in (previous, previous + 1) and not (
                field != "percent" and previous == period - 1 and value == 0):
            jumps.append(f"{path.name} ({previous:02} -> {value:02})")
        previous = value
        found.add(value)
    print("Black screens:", ", ".join(dark) if dark else "none")
    if arrow:
        print("Pin/arrow mismatches:", ", ".join(mismatches) if mismatches else "none")
    if right:
        print("Reel mismatches:", ", ".join(mismatches) if mismatches else "none")
    if clock:
        print("Clock/train mismatches:", ", ".join(mismatches) if mismatches else "none")
    print("Skipped or out of order:", ", ".join(jumps) if jumps else "none")
    print(f"{len(found)}/{period} closest frames, missing {sorted(set(range(period)) - found)}")


if __name__ == "__main__":
    main()
