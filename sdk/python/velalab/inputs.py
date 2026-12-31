"""Actions for Session.interact(), their individual receipts and held touchscreen contacts."""

from __future__ import annotations

from dataclasses import asdict, dataclass
from types import TracebackType
from typing import Any, ClassVar, Final, TypeAlias, TypeVar

from . import _native
from ._calls import AsyncView, Request, asynchronous, nothing, operation
from .presets import Button
from .receipts import ActionKind

T = TypeVar("T", bound="Touch")


@dataclass(frozen=True, slots=True)
class Wake:
    """Wake only when the screen is not already active."""

    kind: ClassVar[ActionKind] = "wake"


@dataclass(frozen=True, slots=True)
class ScreenOff:
    kind: ClassVar[ActionKind] = "screen_off"


@dataclass(frozen=True, slots=True)
class KeepAwake:
    enabled: bool
    kind: ClassVar[ActionKind] = "keep_awake"


@dataclass(frozen=True, slots=True)
class Delay:
    """A host-monotonic delay which also checks the original boot is still active."""

    duration_ms: int
    kind: ClassVar[ActionKind] = "delay"


@dataclass(frozen=True, slots=True)
class Tap:
    x: int
    y: int
    duration_ms: int = 100
    kind: ClassVar[ActionKind] = "tap"


@dataclass(frozen=True, slots=True)
class Swipe:
    x: int
    y: int
    to_x: int
    to_y: int
    duration_ms: int = 300
    kind: ClassVar[ActionKind] = "swipe"


@dataclass(frozen=True, slots=True)
class ButtonPress:
    button: Button
    duration_ms: int = 100
    kind: ClassVar[ActionKind] = "button"


@dataclass(frozen=True, slots=True)
class Crown:
    """Positive steps scroll down. Negative steps scroll up."""

    steps: int
    kind: ClassVar[ActionKind] = "crown"


InputAction: TypeAlias = Wake | ScreenOff | KeepAwake | Delay | Tap | Swipe | ButtonPress | Crown


def _action(action: InputAction) -> dict[str, Any]:
    return {"type": action.kind, **asdict(action)}


@dataclass(frozen=True, slots=True)
class WakeResult:
    sent: bool


class Touch:
    """One finger. Use with or async with for release on exit, or call up explicitly."""

    def __init__(self, native: _native.Touch):
        self._native = native

    @property
    def aio(self) -> AsyncTouch:
        return AsyncTouch(self)

    @property
    def closed(self) -> bool:
        return self._native.closed

    @operation
    def move_to(self, x: int, y: int) -> Request[None]:
        """Move to a pixel. Await each move before submitting the next one."""
        return Request(self._native.motion((x, y)), nothing)

    @operation
    def up(self) -> Request[None]:
        """Release once. A transport failure also ends the gesture."""
        return Request(self._native.motion(None), nothing)

    def __enter__(self: T) -> T:
        return self

    def __exit__(
        self, typ: type[BaseException] | None, exc: BaseException | None, tb: TracebackType | None
    ) -> None:
        if not self.closed:
            self.up()

    async def __aenter__(self) -> AsyncTouch:
        return self.aio

    async def __aexit__(
        self, typ: type[BaseException] | None, exc: BaseException | None, tb: TracebackType | None
    ) -> None:
        if not self.closed:
            await self.aio.up()


class AsyncTouch(AsyncView[Touch]):
    move_to: Final = asynchronous(Touch.move_to)
    up: Final = asynchronous(Touch.up)

    @property
    def closed(self) -> bool:
        return self._client.closed
