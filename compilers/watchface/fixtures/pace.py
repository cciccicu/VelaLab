"""Cross-check Pace's step count, target, printed percentage and path (Pillow)."""

import argparse
import json
from pathlib import Path

from PIL import Image, ImageChops

from seconds import matcher, order


def distance(a, b):
    return sum(ImageChops.difference(a, b).tobytes())


def read_row(image, center, top, digits, count, separator=None, after=0):
    """Try the visible widths, never infer the text from the path or the goal."""
    w, h = digits[0].size
    row = image.crop((0, top, image.width, top + h))
    ink = row.convert("L").point(lambda v: 255 if v > 64 else 0).getbbox()
    if ink is None:
        return None
    extra = separator.width if separator else 0
    candidates = []
    for n in range(1, count + 1):
        for m in range(1 if after else 0, after + 1):
            width = (n + m) * w + extra
            # A centred line can round either way on an odd-width canvas.
            for x in {center - width // 2, center - (width + 1) // 2}:
                if not (x <= ink[0] < x + w and x + width - w < ink[2] <= x + width):
                    continue
                text = ""
                error = 0
                for i in range(n + m):
                    left = x + i * w + (extra if i >= n else 0)
                    tile = row.crop((left, 0, left + w, h))
                    diff, number = min((distance(tile, d), k) for k, d in enumerate(digits))
                    text += str(number)
                    error += diff
                if separator:
                    error += distance(row.crop((x + n * w, 0, x + n * w + extra, h)), separator)
                if (n > 1 and text[0] == "0") or (m > 1 and text[n] == "0"):
                    continue
                candidates.append((error / (3 * h * width), int(text[:n]), int(text[n:] or 0)))
    return min(candidates, default=None)


def readers(root, offset):
    manifest = json.loads((root / "manifest.json").read_text(encoding="utf-8"))
    if manifest["title"] != "Pace":
        raise ValueError("Unpack the installed Pace.face first")
    records = manifest["pages"][0]["records"]
    images = {r["id"]: r["image"] for r in records if r["type"] in ("image", "atlas")}
    elements = {r["target"]: r for r in records if r["type"] == "element"}
    digits = {r["source"]: r for r in records if r["type"] == "digits"}
    steps, progress, target = (digits[k] for k in ("0821", "1021", "2021"))
    panel, = (r for r in records if r["type"] == "group"
              and [c["target"] for c in r["children"]] == [progress["id"], target["id"]])
    if progress["atlas"] != target["atlas"] or panel["layout"] != 0x124:
        raise ValueError("Expected Pace's centred percentage and target layout")

    def frame(key, index=0):
        with Image.open(root / images[key]["frames"][index]["path"]) as src:
            fg = src.convert("RGBA")
            bg = Image.new("RGB", fg.size)
            bg.paste(fg, (0, 0), fg)
            return bg

    def row(node, field, *rest):
        place = elements[node["id"]]
        center = place["x"] + node.get("width", 0) // 2 + offset[0]
        top = place["y"] + offset[1]
        tiles = [frame(field["atlas"], i) for i in range(10)]
        return lambda image: read_row(image, center, top, tiles, field["digits"], *rest)

    return row(steps, steps), row(panel, progress, frame(progress["attachment"]), target["digits"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("unpacked", type=Path)
    parser.add_argument("screenshots", nargs="+", type=Path)
    parser.add_argument("--offset", type=int, nargs=2, default=(0, 0), metavar=("DX", "DY"))
    parser.add_argument("--max-error", type=float, default=5, help="RGB MAE limit per row and path")
    args = parser.parse_args()
    if not 0 <= args.max_error <= 255:
        parser.error("Use an RGB error limit between 0 and 255")
    read_steps, read_goal = readers(args.unpacked, args.offset)
    period, track = matcher(args.unpacked, args.offset)
    seen = set()
    unreadable = mismatches = 0
    print("capture steps percent target path steps-MAE label-MAE path-MAE margin status")
    for path in sorted(args.screenshots, key=order):
        with Image.open(path) as src:
            image = src.convert("RGB")
        count = read_steps(image)
        label = read_goal(image)
        position, error, runner_up = track(image)
        if not count or not label or not label[2] or max(count[0], label[0], error) > args.max_error:
            print(path.name, "unreadable", f"steps-MAE={count and round(count[0], 3)}",
                  f"label-MAE={label and round(label[0], 3)}", f"path-MAE={error:.3f}")
            unreadable += 1
            continue
        _, steps, _ = count
        _, percent, goal = label
        seen.add(position)
        expected = min(100, steps * 100 // goal)
        ok = percent == position == expected
        mismatches += not ok
        print(path.name, steps, percent, goal, position, f"{count[0]:.3f} {label[0]:.3f}",
              f"{error:.3f} {runner_up - error:.3f}", "OK" if ok else f"check expected={expected}")
    print(f"Positions {len(seen)}/{period}, unreadable {unreadable}, mismatches {mismatches}")
    if mismatches or unreadable:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
