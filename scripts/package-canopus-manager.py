from pathlib import Path
import subprocess, sys

# Each directory contains the upstream installer resources for one SDK target.
RESOURCES = {
    "xiaomi-band-9-pro": "xmb9p",
    "xiaomi-band-10": "xmb10",
    "xiaomi-band-10-pro": "xmb10p",
    "xiaomi-band-11": "xmb11",
    "redmi-watch-6": "xmrw6",
}
FACE_ID = "000000000031"
COVER = """
  <screen preview="#cover">
    <bitmap id="cover" style="width:100%;height:100%">
      <rect style="width:100%;height:100%;background-color:#091828"/>
      <svg viewBox="0 0 100 100">
        <circle cx="50" cy="50" r="39" fill="#143756"/>
        <path fill="#77e0f3" d="M50 12 Q54 46 87 50 Q54 54 50 88 Q46 54 13 50 Q46 46 50 12"/>
      </svg>
    </bitmap>
    <lua src="main.lua"/>
  </screen>
</watchface>
"""


def package(compiler, resources, output):
    target = resources.name
    family = target.rsplit("-", 1)[0]
    bins = sorted(f.name for f in resources.glob("*.bin"))
    if f"canopus_supervisor-{target}.bin" not in bins or "manager_icon.bin" not in bins:
        raise ValueError(f"Incomplete Manager resources for {target}")
    entry = resources / "manager.vwf"
    files = "".join(f'<files src="{name}"/>' for name in bins)
    entry.write_text(
        f'<watchface id="{FACE_ID}" name="Canopus Dev" version="65537">{files}{COVER}',
        encoding="utf-8",
    )
    subprocess.run([
        compiler, "compile", "--project", entry, "--id", FACE_ID,
        "--target", RESOURCES[family], "--output", output / f"{target}.face",
    ], check=True)


if __name__ == "__main__":
    compiler, root = sys.argv[1:]
    output = Path(__file__).resolve().parents[1] / "emulator" / "canopus"
    output.mkdir(exist_ok=True)
    for folder in sorted(Path(root).iterdir()):
        if folder.is_dir():
            package(compiler, folder, output)
