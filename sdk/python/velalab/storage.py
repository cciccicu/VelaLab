"""An explicitly selected partition of a stopped device. Each operation holds its own lock."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Final, Literal

from . import _native
from ._calls import AsyncView, Request, asynchronous, nothing, operation
from .status import InstanceIdentity


@dataclass(frozen=True, slots=True)
class ResetResult:
    identity: InstanceIdentity
    cleanup_error: str | None


@dataclass(frozen=True, slots=True)
class Entry:
    name: str
    kind: Literal["directory", "file", "link", "special"]
    size: int


class Partition:
    def __init__(self, device: _native.Device, name: str, romfs: bool):
        self._device = device
        self._name = name
        self._romfs = romfs

    @property
    def aio(self) -> AsyncPartition:
        return AsyncPartition(self)

    @operation
    def list(self, path: str = "/") -> Request[list[Entry]]:
        return Request(self._device.offline_list(self._name, path, self._romfs),
                       lambda rows: [Entry(**row) for row in rows])

    @operation
    def read_bytes(self, path: str) -> Request[bytes]:
        return Request(self._device.offline_read(self._name, path, self._romfs), bytes)

    def _edit(self, op: str, path: str, to: str = "", data: bytes = b"", replace: bool = False) -> Request[None]:
        if self._romfs:
            raise ValueError("ROMFS does not support individual file edits")
        return Request(self._device.offline_edit(self._name, op, path, to, data, replace), nothing)

    @operation
    def write_bytes(self, path: str, data: bytes, *, replace: bool = False) -> Request[None]:
        return self._edit("put", path, data=data, replace=replace)

    @operation
    def mkdir(self, path: str) -> Request[None]:
        return self._edit("mkdir", path)

    @operation
    def rename(self, path: str, to: str) -> Request[None]:
        return self._edit("rename", path, to=to)

    @operation
    def remove(self, path: str) -> Request[None]:
        return self._edit("remove", path)


class AsyncPartition(AsyncView[Partition]):
    list: Final = asynchronous(Partition.list)
    read_bytes: Final = asynchronous(Partition.read_bytes)
    write_bytes: Final = asynchronous(Partition.write_bytes)
    mkdir: Final = asynchronous(Partition.mkdir)
    rename: Final = asynchronous(Partition.rename)
    remove: Final = asynchronous(Partition.remove)
