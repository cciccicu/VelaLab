"""Check VelaLab project builds against the standalone compiler on the examples and test projects."""

import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import xml.etree.ElementTree as ET


ROOT = Path(__file__).resolve().parents[3]
EXAMPLES = ROOT / "examples/watchface"
FIXTURES = ROOT / "tests/fixtures/watchface"
TEST_ID = "090098765438"


def run(*args, cwd=None, reject=None):
    result = subprocess.run(args, cwd=cwd, capture_output=True, text=True, encoding="utf-8")
    message = result.stdout + result.stderr
    if reject:
        assert result.returncode and reject in message, (args, message)
    else:
        assert result.returncode == 0, (args, message)
    return result.stdout


def compare(host, compiler, folder, target, entry=None):
    resource = target["id"]
    output = folder / "dist"
    direct = folder / "direct.face"
    reject = None
    if entry is None:
        run(host, "init", "watchface", "--target", resource, "--id", TEST_ID, cwd=folder)
        run(host, "build", cwd=folder)
        entry = folder / "main.vwf"
        assert (output / "main.face").is_file()
        ident = TEST_ID
    else:
        # Exercise directory discovery for a single VWF and file selection
        # for projects whose settings or assets live above the entry point.
        ident = TEST_ID
        source = entry
        options = ["--id", ident]
        if entry.suffix == ".vwf":
            ident = ET.parse(entry).getroot().attrib["id"]
            options = []
            if len(list(entry.parent.glob("*.vwf"))) == 1:
                source = entry.parent
        # Target discovery only checks declarations and layout. Drift's
        # second widget additionally needs a Rive runtime on the device.
        if entry.name == "Drift.fprj" and not target["rive"]:
            reject = "Rive"
        run(host, "build", source, "--target", resource, "--output", output, *options, reject=reject)
    run(compiler, "compile", "-p", entry, "--target", resource, "--id", ident, "-o", direct, reject=reject)
    if reject:
        assert not direct.exists() and not list(output.rglob("*.face"))
        return False
    product, = output.rglob("*.face")
    assert direct.read_bytes() == product.read_bytes(), (entry, resource, "different files")
    info = json.loads(run(compiler, "inspect", "--details", product))
    assert info["watchface_id"] == ident and info["bytes"] == product.stat().st_size
    return True


def move_art(entry, folder):
    """Swap named inline sheets and external SVGs, leaving all instances intact."""
    tree = ET.parse(entry)
    watch = tree.getroot()
    replacements = {}
    for declaration in watch.findall("vector"):
        name = declaration.attrib["id"]
        path = f"图稿/{entry.stem} {name}.svg"
        ET.ElementTree(declaration[0]).write(folder / path, encoding="utf-8", xml_declaration=True)
        replacements["#" + name] = path
        watch.remove(declaration)
    for vector in list(watch.iter("vector")):
        src = vector.get("src", "")
        if src.endswith(".svg") and src not in replacements:
            name = f"sheet{len(replacements)}"
            declaration = ET.SubElement(watch, "vector", id=name)
            declaration.append(ET.parse(entry.parent / src).getroot())
            replacements[src] = "#" + name
        if src in replacements:
            vector.set("src", replacements[src])
    assert replacements, entry
    tree.write(folder / entry.name, encoding="utf-8", xml_declaration=True)
    return watch.attrib["id"]


def shared_folder(host, compiler, folder, resource):
    # These works use the same font. No art/ directory or project settings
    # are copied. A stale relative reference should fail the build.
    shutil.copytree(EXAMPLES / "flight/fonts", folder / "fonts")
    (folder / "图稿").mkdir()
    entries = [EXAMPLES / name.lower() / (name + ".vwf")
               for name in ("Solstice", "Flight", "Deck", "Pace", "Transit")]
    ids = {entry: move_art(entry, folder) for entry in entries}
    for entry in entries:
        run(host, "build", folder / entry.name, "--target", resource)
    # Check all five after the last build. Each must survive its siblings.
    for entry, ident in ids.items():
        direct = folder / (entry.stem + ".face")
        run(compiler, "compile", "-p", entry, "--target", resource, "--id", ident, "-o", direct)
        product = folder / "dist" / direct.name
        assert direct.read_bytes() == product.read_bytes(), (entry, resource, "SVG relocation")
    return len(entries)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("velalab", type=Path)
    parser.add_argument("compiler", type=Path)
    args = parser.parse_args()
    if not __debug__:
        parser.error("run without -O to enable assertions")
    host, compiler = args.velalab.resolve(), args.compiler.resolve()
    catalog = json.loads(run(compiler, "targets", "--details"))
    total = errors = 0
    for pattern in ["*/*.vwf", "*/*.fprj", "*/resources/manifest.xml", "*/wfDef.json"]:
        entries = sorted([*EXAMPLES.glob(pattern), *FIXTURES.glob(pattern)])
        assert entries, pattern
        for entry in entries:
            targets = json.loads(run(compiler, "targets", "--details", "-p", entry))
            assert targets, entry
            built = 0
            for target in targets:
                with tempfile.TemporaryDirectory() as tmp:
                    built += compare(host, compiler, Path(tmp), target, entry)
            assert built, entry
            total += built
            errors += len(targets) - built
            print(entry.relative_to(ROOT), built, "identical,", len(targets) - built,
                  "expected diagnostics", flush=True)
    moved = 0
    for target in catalog:
        with tempfile.TemporaryDirectory() as tmp:
            compare(host, compiler, Path(tmp), target)
        with tempfile.TemporaryDirectory(prefix="表盘 合集 ") as tmp:
            moved += shared_folder(host, compiler, Path(tmp), target["id"])
    print(f"{total} examples, {len(catalog)} templates and {moved} SVG relocations identical, "
          f"{errors} expected diagnostics")


if __name__ == "__main__":
    main()
