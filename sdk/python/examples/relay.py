"""Launch the installed Pressure Lab app and request a live measurement over Interconnect."""

import argparse
import asyncio
import json
import secrets
from pathlib import Path
from typing import Any

from velalab import Host, MessageBatch, Subscription

PACKAGE = "org.velalab.relay"


async def receive(
    messages: Subscription[MessageBatch], kind: str, ticket: str | None = None
) -> dict[str, Any]:
    async for batch in messages:
        if batch.missed:
            raise RuntimeError(f"Lost {batch.missed} messages in the shared history")
        for record in batch.messages:
            if record.direction != "from_device":
                continue
            value = json.loads(record.data)
            if (
                isinstance(value, dict)
                and value.get("kind") == kind
                and value.get("ticket") == ticket
            ):
                print("Reply", record.id, record.at.isoformat())
                return value
    raise EOFError("Subscription closed")


async def request(root: Path | None, instance: str) -> None:
    device = await Host(root).aio.device(instance)
    session = await device.aio.session()
    if not session.model.supports("barometer"):
        raise SystemExit("A watch with pressure input is required")
    link = session.aio.interconnect
    mark = (await link.history()).cursor
    await session.aio.wake()
    async with await link.subscribe(PACKAGE, cursor=mark) as messages:
        # A foreground page already in Listening sends no second ready event.
        await session.aio.apps.restart(PACKAGE)
        await session.aio.wait_for_widgets("Pressure Lab", timeout=10)
        await link.set_peer(PACKAGE, "connected")
        try:
            await asyncio.wait_for(receive(messages, "ready"), timeout=10)
            ticket = secrets.token_hex(4)
            payload = json.dumps({"kind": "read", "ticket": ticket}).encode()
            print("Queued", await link.send(PACKAGE, payload))
            result = await asyncio.wait_for(receive(messages, "sample", ticket), timeout=10)
            print(ticket, result["hpa"], "hPa")
        finally:
            await link.set_peer(PACKAGE, "disconnected")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("instance")
    parser.add_argument("--root", type=Path)
    args = parser.parse_args()
    asyncio.run(request(args.root, args.instance))
