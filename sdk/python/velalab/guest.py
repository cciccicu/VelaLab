"""Operations on a live NuttX guest, and independent offline inspection helpers."""

from __future__ import annotations

from dataclasses import dataclass
from datetime import datetime
from types import TracebackType
from typing import Any, Final, TypeVar

from . import _native
from ._calls import AsyncView, Request, asynchronous, nothing, operation
from ._types import BytesLike, LocalPath, binary
from .status import FirmwareFault, _faults


@dataclass(frozen=True, slots=True)
class GuestEntry:
    """NuttX d_type. Common values are 4 (directory), 8 (regular) and 10 (symlink)."""

    name: str
    kind: int


@dataclass(frozen=True, slots=True)
class GuestStat:
    mode: int
    size: int
    mtime: int
    directory: bool
    regular: bool

    @classmethod
    def _read(cls, value: tuple[bool, bool, dict[str, Any]]) -> GuestStat:
        directory, regular, data = value
        return cls(directory=directory, regular=regular, **data)


class Files:
    """Use absolute NuttX paths on the guest, str or PathLike paths on the host."""

    def __init__(self, session: _native.Session):
        self._native = session

    @property
    def aio(self) -> AsyncFiles:
        return AsyncFiles(self)

    @operation
    def stat(self, path: str) -> Request[GuestStat]:
        """Read the mode, length and modification time reported by NuttX."""
        return Request(self._native.stat(path), GuestStat._read)

    @operation
    def list(self, path: str = "/") -> Request[list[GuestEntry]]:
        """List one directory. Ordering follows the guest filesystem."""
        return Request(self._native.list(path), lambda rows: [GuestEntry(**row) for row in rows])

    @operation
    def mkdir(self, path: str) -> Request[None]:
        """Create one directory."""
        return Request(self._native.mkdir(path), nothing)

    @operation
    def rename(self, path: str, dest: str) -> Request[None]:
        """Move one entry without replacing an existing destination."""
        return Request(self._native.rename(path, dest), nothing)

    @operation
    def remove(self, path: str) -> Request[None]:
        """Delete a file or empty directory, without recursive traversal."""
        return Request(self._native.remove(path), nothing)

    @operation
    def get(self, path: str, output: LocalPath) -> Request[int]:
        """Download into a new host file. Return bytes transferred. Never overwrite."""
        return Request(self._native.get(path, output), int)

    @operation
    def put(self, input: LocalPath, dest: str, *, replace: bool = False) -> Request[int]:
        """Upload a regular host file. Only replace an existing guest file if requested."""
        return Request(self._native.put(input, dest, replace), int)

    @operation
    def read_bytes(self, path: str) -> Request[bytes]:
        """Return the complete file. Uses a private host temporary file during transfer."""
        return Request(self._native.read_bytes(path), bytes)

    @operation
    def write_bytes(self, dest: str, data: BytesLike, *, replace: bool = False) -> Request[int]:
        """Upload bytes via a private host temporary file. Return the number written."""
        return Request(self._native.write_bytes(dest, binary(data), replace), int)


class AsyncFiles(AsyncView[Files]):
    stat: Final = asynchronous(Files.stat)
    list: Final = asynchronous(Files.list)
    mkdir: Final = asynchronous(Files.mkdir)
    rename: Final = asynchronous(Files.rename)
    remove: Final = asynchronous(Files.remove)
    get: Final = asynchronous(Files.get)
    put: Final = asynchronous(Files.put)
    read_bytes: Final = asynchronous(Files.read_bytes)
    write_bytes: Final = asynchronous(Files.write_bytes)


@dataclass(frozen=True, slots=True)
class TerminalFrame:
    """One exchange. Keep input[written:] and process output even if closed is true."""

    written: int
    output: bytes
    closed: bool


T = TypeVar("T", bound="Terminal")


class Terminal:
    """One NSH task, with its own working directory. Use with or async with.

    Poll regularly even without input. Guest Tools can reclaim abandoned pipes
    after 30 virtual seconds. A failed exchange is never resubmitted.
    """

    def __init__(self, native: _native.Terminal):
        self._native = native
        self.pid: int = native.pid

    @property
    def aio(self) -> AsyncTerminal:
        return AsyncTerminal(self)

    @property
    def closed(self) -> bool:
        """True after a local close or a step which observed EOF."""
        return self._native.closed

    @operation
    def step(self, data: BytesLike = b"") -> Request[TerminalFrame]:
        """Offer bytes once and drain available output. Use step() for a read-only poll."""
        return Request(self._native.step(binary(data)), lambda frame: TerminalFrame(*frame))

    @operation
    def close(self) -> Request[None]:
        """Release terminal pipes without stopping the device. Safe after EOF."""
        return Request(self._native.close(), nothing)

    def __enter__(self: T) -> T:
        return self

    def __exit__(
        self, typ: type[BaseException] | None, exc: BaseException | None, tb: TracebackType | None
    ) -> None:
        self.close()

    async def __aenter__(self) -> AsyncTerminal:
        return self.aio

    async def __aexit__(
        self, typ: type[BaseException] | None, exc: BaseException | None, tb: TracebackType | None
    ) -> None:
        await self.aio.close()


class AsyncTerminal(AsyncView[Terminal]):
    step: Final = asynchronous(Terminal.step)
    close: Final = asynchronous(Terminal.close)

    @property
    def closed(self) -> bool:
        return self._client.closed

    @property
    def pid(self) -> int:
        return self._client.pid


@dataclass(frozen=True, slots=True)
class FirmwareBinding:
    name: str
    address: int


class Offline:
    """Utilities requiring neither a host installation nor a live instance."""

    @property
    def aio(self) -> AsyncOffline:
        return AsyncOffline(self)

    @operation
    def firmware_bindings(
        self, board: str, version: str, ap: BytesLike
    ) -> Request[list[FirmwareBinding]]:
        """Verify a stock AP image and list imported NuttX symbols, Thumb bit cleared."""
        return Request(
            _native.firmware_bindings(board, version, binary(ap)),
            lambda rows: [FirmwareBinding(*row) for row in rows],
        )

    @operation
    def uart_faults(self, text: str) -> Request[list[FirmwareFault]]:
        """Extract known faults and associated registers from a UART transcript."""
        return Request(_native.uart_faults(text), _faults)

    @operation
    def parse_time(self, text: str) -> Request[datetime]:
        """Resolve a local time, date/time or RFC 3339 instant exactly as Session.set_time."""
        return Request(_native.parse_time(text), datetime.fromisoformat)


class AsyncOffline(AsyncView[Offline]):
    firmware_bindings: Final = asynchronous(Offline.firmware_bindings)
    uart_faults: Final = asynchronous(Offline.uart_faults)
    parse_time: Final = asynchronous(Offline.parse_time)


offline: Final = Offline()
