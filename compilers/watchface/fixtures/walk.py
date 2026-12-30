"""Give a running test instance a periodic motion input, without setting step counts."""

import argparse
import math
from pathlib import Path
import re
import subprocess
import time


def guest_clock(device):
    # The hardware report does not expose an accelerometer sample count.
    # Uptime follows the guest even when the emulation runs below real time.
    status = subprocess.check_output(device + ["status", "--details"]).decode("utf-8")
    match = re.search(r"^设备运行 (\d+) ms ", status, re.MULTILINE)
    if not match:
        raise RuntimeError("Missing device uptime. Check that Guest Tools is running.")
    return int(match[1]) / 1000


def motion_times(clock, seconds):
    last = time.monotonic()
    start = previous = clock()
    yield 0
    while True:
        time.sleep(max(0, last + 1 / 16 - time.monotonic()))
        tick = time.monotonic()
        now = clock()
        if now < previous or (now == previous and time.monotonic() - last > 10):
            raise RuntimeError("Motion clock stopped or reset")
        if now - start >= seconds:
            break
        if now == previous:
            time.sleep(0.04)
            continue
        previous = now
        last = tick
        yield now - start


def motion_lab(device, elapsed):
    # The stock quick-app example changes the sensor subscription, not the
    # health database. Tap the title, never the pause/resume button.
    tree = subprocess.check_output(device + ["widget-tree"]).decode("utf-8")
    labels = re.findall(r"(?:label|span) \[(\d+), (\d+), (\d+), (\d+)\] ([^\n]+)", tree)
    labels = [(tuple(map(int, row[:4])), row[4].strip()) for row in labels]
    title = next((box for box, text in labels if text == "Motion Lab"), None)
    live = next((text for _, text in labels if text.startswith("Live ")), None)
    if not (title and live):
        raise RuntimeError("Open Motion Lab and wait for its Live counter before starting")
    left, top, right, bottom = title
    subprocess.run(
        device + ["tap", str((left + right) // 2), str((top + bottom) // 2)],
        check=True,
        stdout=subprocess.DEVNULL,
    )
    print(f"{elapsed:5.1f}s  {' '.join(text for _, text in labels)}", flush=True)


def pace_recorder(device, folder):
    selected = subprocess.check_output(device + ["watchface", "list"]).decode("utf-8")
    if not re.search(r"^921736417\s+.+?\s+65539\s+是\s*$", selected, re.MULTILINE):
        raise RuntimeError("Select Pace 65539 before recording")
    tree = subprocess.check_output(device + ["widget-tree"]).decode("utf-8")
    screen = re.search(r"^object \[0, 0, (\d+), (\d+)\]", tree)
    if not screen or "wfwidget [" not in tree or "imgarray [" not in tree:
        raise RuntimeError("Return to the active Pace watch face before recording")
    x, y = (int(screen[1]) + 1) // 2, (int(screen[2]) + 1) // 5
    folder.mkdir(parents=True)
    index = 0
    next_tap = next_shot = 0

    def record(t):
        nonlocal index, next_tap, next_shot
        if t >= next_tap:
            # Pace's clock has no action. Keep the screen awake between shots.
            subprocess.run(device + ["tap", str(x), str(y)], check=True, stdout=subprocess.DEVNULL)
            next_tap = t + 2.55
        if t >= next_shot:
            path = folder / f"pace{index:04}.png"
            subprocess.run(device + ["screenshot", str(path)], check=True, stdout=subprocess.DEVNULL)
            print(f"{t:7.2f}s  {path.name}", flush=True)
            index += 1
            next_shot = t + 4.5

    return record


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli")
    parser.add_argument("instance")
    parser.add_argument("--guest-time", action="store_true", help="Use device uptime instead of host time")
    parser.add_argument("--seconds", type=int, default=48, help="Duration of the motion")
    parser.add_argument("--hz", type=float, default=1.0, help="Frequency of the horizontal wave")
    screen = parser.add_mutually_exclusive_group()
    screen.add_argument("--motion-lab", action="store_true", help="Keep an already open Motion Lab active and print readings")
    screen.add_argument("--pace-dir", type=Path, help="Tap Pace's clock and save screenshots to a new directory")
    args = parser.parse_args()
    if args.seconds <= 0 or not 0 < args.hz < 4:
        parser.error("Use positive seconds and a frequency between 0 and 4 Hz (vertical wave runs twice as fast)")
    device = [args.cli, "device", args.instance]
    sensor = device + ["hardware"]
    clock = (lambda: guest_clock(device)) if args.guest_time else time.monotonic

    def acceleration(x, y, z):
        axes = [str(round(v)) for v in (x, y, z)]
        subprocess.run(sensor + ["acceleration", *axes], check=True, stdout=subprocess.DEVNULL)

    status = subprocess.check_output(sensor)
    if not any(line.startswith(b"acceleration ") for line in status.splitlines()):
        parser.error("This instance does not expose acceleration input")
    print(status.decode("utf-8"), end="", flush=True)
    if args.motion_lab:
        motion_lab(device, 0)
    record = pace_recorder(device, args.pace_dir) if args.pace_dir else None
    count = 0
    next_reading = 3.5
    try:
        for t in motion_times(clock, args.seconds):
            phase = math.tau * args.hz * t
            acceleration(
                220 * math.sin(phase),
                70 * math.cos(2 * phase),
                1000 + 420 * math.sin(2 * phase),
            )
            count += 1
            if args.motion_lab and t >= next_reading:
                motion_lab(device, t)
                next_reading = t + 3.5
            if record:
                record(t)
    finally:
        acceleration(0, 0, 1000)
        # Keep the partial count on EBUSY, timeouts and Ctrl-C. The original
        # error must still reach the caller after the stationary input.
        print(f"{count} updates sent, stationary again", flush=True)
    subprocess.run(sensor, check=True)


if __name__ == "__main__":
    main()
