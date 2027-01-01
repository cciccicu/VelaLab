"""Render stock OTA coverage from report.py and optional gaps.py output, offline."""
import argparse
import json
import re
from pathlib import Path
from urllib.parse import quote

from audit import TARGET
from report import INTERACTIVE


def representative(runs):
    """Keep one whole observation. For a tie prefer the first supplied run."""
    def score(run):
        return (run["interactive"], run["system"], len(INTERACTIVE.intersection(run["passed"])),
                -len(run["errors"]))

    return max(runs, key=score, default=None)


def number(value):
    return "—" if value is None else str(value)


def outcome(run):
    if run is None:
        return "未测"
    if run["interactive"]:
        return "通过"
    prefix = "系统项通过，" if run["system"] else ""
    if run["errors"]:
        # This is a field name, not a diagnostic message or a path.
        keys = [key if re.fullmatch(r"[a-zA-Z0-9_.-]+", key) else "其他错误"
                for key in run["errors"]]
        return prefix + "、".join(keys)
    return prefix + "未完成 " + "、".join(sorted(INTERACTIVE.difference(run["passed"])))


def target_order(target):
    board, version = target.split("@")
    return board, tuple(map(int, version.split(".")))


def totals(targets):
    # Count a board/version once even when it has both failing and passing runs.
    boards = len({t["target"].partition("@")[0] for t in targets})
    packages = len({t["sha256"] for t in targets})
    attempted = sum(bool(t["runs"]) for t in targets)
    system = sum(any(r["system"] for r in t["runs"]) for t in targets)
    complete = sum(any(r["interactive"] for r in t["runs"]) for t in targets)
    return (boards, packages, len(targets), attempted, complete,
            system - complete, attempted - system, len(targets) - attempted)


def delta_table(targets, gaps):
    # A matching product/version can already be covered by a shared full OTA.
    # The presence of a delta alone is never evidence for that selection.
    registered = {(t["product"], t["target"].partition("@")[2]) for t in targets}
    yield "## 增量中缺同名全量的版本"
    yield ""
    yield "| 产品 | 增量端点 | 未登记版本 | 目录已登记版本 |"
    yield "|---|---|---|---|"
    for key, label in (("from", "起点"), ("to", "终点")):
        for product, versions in sorted(gaps[key].items()):
            if (not TARGET.fullmatch(product) or not isinstance(versions, list)
                    or not all(re.fullmatch(r"[0-9]+(?:\.[0-9]+)+", v) for v in versions)):
                raise ValueError("invalid delta product or version")
            missing, shared = [], []
            for version in versions:
                group = shared if (product, version) in registered else missing
                group.append(version)
            left, right = ("、".join(group) or "—" for group in (missing, shared))
            yield f"| `{product}` | {label} | {left} | {right} |"
    yield ""


def link_to(url):
    return "<" + quote(url, safe=":/%?=&+,-._~") + ">"


def unregistered(packages):
    """Report the exact publication even if the same bytes serve another board."""
    rows = []
    for package in packages:
        for name, urls in package["unselected_products"].items():
            product, _, version = name.partition("@")
            if not TARGET.fullmatch(product) or not re.fullmatch(r"[0-9]+(?:\.[0-9]+)+", version):
                raise ValueError("invalid unregistered product or version")
            rows.append((name, package, urls))
    if not rows:
        return
    yield "## 有完整包但未登记的产品和版本"
    yield ""
    yield "| 产品和版本 | 完整包 SHA-256 前缀 | 目录中使用该包的组合数 |"
    yield "|---|---|---:|"
    for name, package, urls in sorted(rows, key=lambda row: target_order(row[0])):
        url = next((u for u in urls if u.startswith("https://")), None)
        if url:
            name = f"[{name}]({link_to(url)})"
        yield f"| {name} | {package['sha256'][:12]} | {len(package['selected_by'])} |"
    yield ""


def render(data, gaps=None):
    links = {}
    if data.get("unresolved"):
        yield f"还有 {len(data['unresolved'])} 个文件缺完整摘要，未参与按包匹配。"
        yield ""
    yield from unregistered(data.get("packages", []))
    products = {}
    for target in data["targets"]:
        products.setdefault(target["primary"], []).append(target)
    groups = list(products.items())
    yield "## 组合覆盖"
    yield ""
    yield "| 范围 | 板型 | 不同完整包 | 组合 | 有记录 | 完整通过 | 仅系统项通过 | 系统项未全通过 | 未测 |"
    yield "|---|---:|---:|---:|---:|---:|---:|---:|---:|"
    for title, rows in [*groups, ("合计", data["targets"])]:
        yield f"| {title} | " + " | ".join(map(str, totals(rows))) + " |"
    yield ""
    for title, rows in groups:
        if not rows:
            continue
        yield f"## {title}"
        yield ""
        yield "| 组合 | 发布 | OTA / AP | 完整通过 / 总次数 | 启动耗时（秒） | 节点 / 表盘 | PID / 重启后 | 代表记录 |"
        yield "|---|---|---|---:|---:|---:|---:|---|"
        for t in sorted(rows, key=lambda row: target_order(row["target"])):
            runs = t["runs"]
            best = representative(runs)
            run = best or {}
            name = t["target"]
            if t["url"].startswith("https://"):
                ref = links.setdefault(t["url"], len(links) + 1)
                name = f"[{name}][ota-{ref}]"
            published = t["published_as"]
            origin = "同名" if t["product"] in published else "共包" if published else "未匹配"
            if (published and not t["source_listed"]
                    and not t["url"].startswith("https://github.com/cciccicu/VelaLab-Firmware/releases/download/")):
                origin += "（所选地址未匹配）"
            digest = t["sha256"][:12] + " / " + t["ap_sha256"][:12]
            total = f"{sum(r['interactive'] for r in runs)} / {len(runs)}"
            ms = run.get("boot_ms")
            elapsed = "—" if ms is None else f"{ms / 1000:.3f}"
            panel = number(run.get("nodes")) + " / " + number(run.get("face_count"))
            pid = number(run.get("pid")) + " / " + number(run.get("restart_pid"))
            cells = [name, origin, digest, total, elapsed, panel, pid, outcome(best)]
            yield "| " + " | ".join(cells) + " |"
        yield ""
    if gaps is not None:
        yield from delta_table(data["targets"], gaps)
    for url, ref in links.items():
        yield f"[ota-{ref}]: {link_to(url)}"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("coverage", type=Path)
    parser.add_argument("--gaps", type=Path, help="gaps.py JSON from the same metadata")
    args = parser.parse_args()
    hints = json.loads(args.gaps.read_text(encoding="utf-8")) if args.gaps else None
    print("\n".join(render(json.loads(args.coverage.read_text(encoding="utf-8")), hints)))
