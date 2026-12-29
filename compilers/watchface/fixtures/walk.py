"""Give a running test instance 48 seconds of motion, without setting step counts."""

import argparse
import math
import subprocess
import time


def motion_times(sensor, sample_hz):
    start = time.monotonic()
    if sample_hz is None:
        while (t := time.monotonic() - start) < 48:
            yield t
            time.sleep(max(0, start + t + 1 / 16 - time.monotonic()))
        return

    # For a slow guest, advance the wave only when the sensor has been sampled.
    def samples():
        status = subprocess.check_output(sensor).splitlines()
        for line in status:
            if line.startswith(b"acceleration "):
                return int(line.split()[-1])
        raise RuntimeError("No accelerometer sample counter")

    first = samples()
    previous = -1
    last = start
    while (count := samples() - first) < 48 * sample_hz:
        if count < previous or time.monotonic() - last > 10:
            raise RuntimeError("Accelerometer counter stopped or reset")
        if count != previous:
            last = time.monotonic()
            previous = count
            yield count / sample_hz
        time.sleep(0.04)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli")
    parser.add_argument("instance")
    parser.add_argument("--sample-hz", type=int, help="Drive phase from the guest sample counter")
    args = parser.parse_args()
    if args.sample_hz is not None and args.sample_hz <= 0:
        parser.error("--sample-hz must be positive")
    sensor = [args.cli, "device", args.instance, "hardware"]

    def acceleration(x, y, z):
        axes = [str(round(v)) for v in (x, y, z)]
        subprocess.run(sensor + ["acceleration", *axes], check=True, stdout=subprocess.DEVNULL)

    status = subprocess.check_output(sensor)
    if not any(line.startswith(b"acceleration ") for line in status.splitlines()):
        parser.error("This instance does not expose acceleration input")
    print(status.decode("utf-8"), end="", flush=True)
    count = 0
    try:
        for t in motion_times(sensor, args.sample_hz):
            phase = 2 * math.pi * t
            acceleration(
                220 * math.sin(phase),
                70 * math.cos(2 * phase),
                1000 + 420 * math.sin(2 * phase),
            )
            count += 1
    finally:
        acceleration(0, 0, 1000)
    print(f"{count} samples sent, stationary again", flush=True)
    subprocess.run(sensor, check=True)


if __name__ == "__main__":
    main()
