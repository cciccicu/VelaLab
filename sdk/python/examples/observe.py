"""Read an existing instance without waking, starting or stopping it."""

import argparse
from pathlib import Path

from velalab import Host, VelaError


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("instance", nargs="?", help="omit to list local instances")
    parser.add_argument("--root", type=Path, help="VelaLab installation directory")
    parser.add_argument("--png", type=Path, help="write a live frame to a new file")
    args = parser.parse_args()
    host = Host(args.root)
    if not args.instance:
        for item in host.devices():
            print(item)
        return

    device = host.device(args.instance)
    view = device.overview(tasks=True, registers=True, storage="/data")
    status = view.status
    print(device, status.session, status.boot, status.screen_state, status.bluetooth)
    print("Host", view.resources)
    if view.tasks:
        print("Tasks", len(view.tasks.entries), "missing", view.tasks.missing)
    if status.exit:
        print("Exit", status.exit)
    for part, error in view.issues.items():
        print(part, error.code.value, error.message)

    if status.device.running:
        session = device.session()
        if session.id != status.session:
            raise SystemExit("The device restarted during this observation")
        if args.png:
            frame = session.frame()
            with args.png.open("xb") as output:
                output.write(frame.png())
            print(frame, args.png)
        for name, reading in session.hardware.read().items():
            print(name, reading.value, "samples", reading.samples)


if __name__ == "__main__":
    try:
        main()
    except VelaError as exc:
        raise SystemExit(f"{exc.code.value} — {exc}") from None
