"""Read a working directory twice inside one guest NSH process."""

import argparse
import sys
from pathlib import Path
from time import monotonic, sleep

from velalab import Host, Session


def inspect_directory(session: Session) -> None:
    pending = b"pwd\ncd /data\npwd\nexit\n"
    deadline = monotonic() + 10
    with session.terminal() as terminal:
        while monotonic() < deadline:
            result = terminal.step(pending)
            pending = pending[result.written :]
            sys.stdout.buffer.write(result.output)
            sys.stdout.buffer.flush()
            if result.closed:
                if pending:
                    raise RuntimeError(f"Terminal closed with {len(pending)} unsent bytes")
                return
            if not result.output and not result.written:
                sleep(0.05)
        raise TimeoutError("NSH did not exit in 10 seconds")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("instance")
    parser.add_argument("--root", type=Path)
    args = parser.parse_args()
    inspect_directory(Host(args.root).device(args.instance).session())
