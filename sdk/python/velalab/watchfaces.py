"""Watchface inventory and installation through the built-in companion."""

from __future__ import annotations

from typing import Any, Final

from . import _native
from ._calls import AsyncView, Request, asynchronous, nothing, operation
from ._types import ArtifactSource, source
from .receipts import Installation, Watchface


def _faces(rows: list[dict[str, Any]]) -> list[Watchface]:
    return [Watchface(**r) for r in rows]


class Watchfaces:
    def __init__(self, session: _native.Session):
        self._native = session

    @property
    def aio(self) -> AsyncWatchfaces:
        return AsyncWatchfaces(self)

    @operation
    def list(self) -> Request[list[Watchface]]:
        """Read IDs, optional titles, versions and current flags."""
        return Request(self._native.watchfaces(), _faces)

    @operation
    def current(self) -> Request[Watchface | None]:
        """Return the entry explicitly marked current, or None when unreported."""
        return Request(
            self._native.watchfaces(),
            lambda rows: next((f for f in _faces(rows) if f.current), None),
        )

    @operation
    def install(self, face: ArtifactSource, *, if_changed: bool = False) -> Request[Installation]:
        """Install a face. if_changed requests file comparison and post-install verification."""
        return Request(
            self._native.install("watchface", source(face), if_changed), Installation._read
        )

    @operation
    def select(self, face_id: str) -> Request[None]:
        """Switch to a watchface by its string ID. Preserve any leading zeroes."""
        return Request(self._native.set_watchface(face_id), nothing)

    @operation
    def uninstall(self, face_id: str) -> Request[None]:
        """Remove the specified watchface through the built-in companion."""
        return Request(self._native.uninstall_watchface(face_id), nothing)


class AsyncWatchfaces(AsyncView[Watchfaces]):
    list: Final = asynchronous(Watchfaces.list)
    current: Final = asynchronous(Watchfaces.current)
    install: Final = asynchronous(Watchfaces.install)
    select: Final = asynchronous(Watchfaces.select)
    uninstall: Final = asynchronous(Watchfaces.uninstall)
