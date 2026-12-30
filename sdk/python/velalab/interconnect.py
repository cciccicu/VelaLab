"""Package-scoped virtual phone state and the companion's shared session history."""

from __future__ import annotations

from base64 import b64decode
from dataclasses import asdict, dataclass
from datetime import datetime
from typing import Any, Final, Literal

from . import _native
from ._calls import AsyncView, Request, asynchronous, nothing, operation
from ._types import BytesLike, binary, utc_timestamp
from .streams import Subscription

PeerState = Literal["connected", "disconnected", "uninstalled"]
Direction = Literal["to_device", "from_device"]


@dataclass(frozen=True, slots=True)
class MessageCursor:
    """Session ID and last history ID across all packages, before filtering."""

    session: str
    after: int


@dataclass(frozen=True, slots=True)
class Message:
    """One recorded payload. at is the host UTC timestamp, not the guest clock."""

    id: int
    at: datetime
    package: str
    direction: Direction
    data: bytes

    @classmethod
    def _read(cls, row: dict[str, Any]) -> Message:
        payload = row["data"]
        data = (
            payload["text"].encode("utf-8")
            if "text" in payload
            else b64decode(payload["base64"], validate=True)
        )
        at = utc_timestamp(row["at"])
        return cls(row["id"], at, row["package"], row["direction"], data)


@dataclass(frozen=True, slots=True)
class MessageBatch:
    """missed counts evictions across all packages since the supplied position."""

    cursor: MessageCursor
    missed: int
    messages: list[Message]

    @classmethod
    def _read(cls, row: dict[str, Any]) -> MessageBatch:
        return cls(
            MessageCursor(**row["cursor"]),
            row["missed"],
            [Message._read(m) for m in row["messages"]],
        )


class Interconnect:
    """Built-in phone peer, bound to one emulator run."""

    def __init__(self, native: _native.Session):
        self._native = native

    @property
    def aio(self) -> AsyncInterconnect:
        return AsyncInterconnect(self)

    @operation
    def set_peer(self, package: str, state: PeerState) -> Request[None]:
        """Queue a phone-side application state for this link, independent of Bluetooth."""
        return Request(self._native.set_peer(package, state), nothing)

    @operation
    def send(self, package: str, data: BytesLike) -> Request[int]:
        """Queue raw bytes and return the local history ID. Check for a device reply separately."""
        return Request(self._native.send_interconnect(package, binary(data)), int)

    @operation
    def history(
        self, package: str | None = None, *, cursor: MessageCursor | None = None
    ) -> Request[MessageBatch]:
        """Read up to the last 128 shared records. Continue with the returned batch.cursor."""
        return Request(
            self._native.interconnect_messages(package, asdict(cursor) if cursor else None),
            MessageBatch._read,
        )

    @operation
    def subscribe(
        self, package: str | None = None, *, cursor: MessageCursor | None = None
    ) -> Request[Subscription[MessageBatch]]:
        """First yield retained history (possibly empty), then new records or gaps.

        A cursor from another session fails. Closing leaves the emulator and peer running.
        """
        return Request(
            self._native.subscribe_interconnect(package, asdict(cursor) if cursor else None),
            lambda stream: Subscription(stream, MessageBatch._read),
        )


class AsyncInterconnect(AsyncView[Interconnect]):
    set_peer: Final = asynchronous(Interconnect.set_peer)
    send: Final = asynchronous(Interconnect.send)
    history: Final = asynchronous(Interconnect.history)
    subscribe: Final = asynchronous(Interconnect.subscribe)
