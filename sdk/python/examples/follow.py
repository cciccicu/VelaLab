"""Watch ordered guest log batches. Ctrl-C closes the stream and leaves the guest alone."""

import argparse
import asyncio
from pathlib import Path

from velalab import Host, VelaError
from velalab.logs import LogSource


async def follow(
    root: Path | None, instance: str, source: LogSource, errors_only: bool, once: bool
) -> None:
    device = await Host(root).aio.device(instance)
    session = await device.aio.session()
    print("Session", session.id, source)
    async with await session.aio.subscribe_logs(
        source, lines=20, errors_only=errors_only
    ) as stream:
        async for batch in stream:
            print(
                "Host",
                batch.collected_at.isoformat(),
                batch.path,
                "gap",
                batch.gap,
                "truncated",
                batch.truncated,
            )
            for item in batch.entries:
                print(item.time, item.task, item.level, item.tag, item.message)
            if once:
                break


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("instance")
    parser.add_argument("--root", type=Path)
    parser.add_argument(
        "--source", choices=["quickapp", "navigation", "system"], default="quickapp"
    )
    parser.add_argument("--errors-only", action="store_true")
    parser.add_argument("--once", action="store_true", help="return after the initial batch")
    args = parser.parse_args()
    try:
        asyncio.run(follow(args.root, args.instance, args.source, args.errors_only, args.once))
    except VelaError as exc:
        raise SystemExit(f"{exc.code.value} — {exc}") from None
    except KeyboardInterrupt:
        pass
