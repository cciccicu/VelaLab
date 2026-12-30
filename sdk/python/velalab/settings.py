"""Live firmware preferences. Publishing a property and committing it are separate operations."""

from __future__ import annotations

from dataclasses import asdict, dataclass, field
from typing import Any, Final, Literal, TypeAlias, cast

from . import _native
from ._calls import AsyncView, Request, asynchronous, operation
from ._types import snake, variant
from .errors import OperationError, VelaError

SettingKey: TypeAlias = Literal[
    "screen_timeout",
    "auto_brightness",
    "brightness",
    "double_tap",
    "palm",
    "always_on",
    "wrist_tilt",
    "always_on_hours",
    "wrist_hours",
    "vibration_mode",
    "vibration_disabled",
    "off_body",
    "notify_screen",
    "notify_locked_phone",
    "notify_wrist_drop",
    "notify_only_worn",
    "notify_raise_wrist",
    "notify_hang_wrist",
    "sync_dnd",
    "watchface_edit",
    "quick_gesture",
    "slide_up",
    "gnss_mode",
    "manual_dnd",
    "quiet_enabled",
    "quiet_all_day",
    "quiet_hours",
    "return_home",
    "control_labels",
    "crown_side",
    "wrist_side",
    "red_dot",
    "screenshot",
    "vibrate_launcher",
    "vibrate_back",
    "single_tap",
    "sunlight",
    "notify_center",
]


@dataclass(frozen=True, slots=True)
class TimeWindow:
    """Minutes since local midnight. End may be on the following day."""

    start_minute: int
    end_minute: int


SettingValue: TypeAlias = bool | int | Literal["automatic"] | TimeWindow
Commit: TypeAlias = Literal["confirmed", "submitted"]
Kind: TypeAlias = Literal["switch", "mode", "brightness", "milliseconds", "local_time_window"]


@dataclass(frozen=True, slots=True)
class SettingDescriptor:
    key: SettingKey
    writable: bool
    kind: Kind
    min: int | None = None
    max: int | None = None
    choices: tuple[int, ...] = ()
    automatic: bool = False

    @classmethod
    def _read(cls, row: dict[str, Any]) -> SettingDescriptor:
        values = row["values"]
        if isinstance(values, str):
            name, options = values, {}
        else:
            ((name, options),) = values.items()
        if "choices" in options:
            options["choices"] = tuple(options["choices"])
        return cls(
            cast(SettingKey, snake(row["key"])), row["writable"], cast(Kind, snake(name)), **options
        )


@dataclass(frozen=True, slots=True)
class Catalog:
    entries: tuple[SettingDescriptor, ...]
    can_commit: bool

    @classmethod
    def _read(cls, row: dict[str, Any]) -> Catalog:
        return cls(tuple(SettingDescriptor._read(v) for v in row["entries"]), row["can_commit"])


def _encode(key: SettingKey, value: SettingValue) -> dict[str, object]:
    if key == "screen_timeout":
        return {"ScreenTimeout": "Automatic" if value == "automatic" else {"Milliseconds": value}}
    name = "ReturnHomeMs" if key == "return_home" else variant(key)
    return {name: asdict(value) if isinstance(value, TimeWindow) else value}


def _decode(tagged: dict[str, Any]) -> SettingValue:
    ((name, value),) = tagged.items()
    if name == "ScreenTimeout":
        return "automatic" if value == "Automatic" else int(value["Milliseconds"])
    if isinstance(value, dict):
        return TimeWindow(**value)
    return cast(bool | int, value)


def _observation(result: dict[str, Any]) -> SettingValue | None | OperationError:
    if "Err" in result:
        return OperationError._read(result["Err"])
    return None if result["Ok"] is None else _decode(result["Ok"])


@dataclass(frozen=True, slots=True)
class SettingReading:
    key: SettingKey
    live: SettingValue | None | OperationError
    published: SettingValue | None | OperationError

    @classmethod
    def _read(cls, row: dict[str, Any]) -> SettingReading:
        return cls(
            cast(SettingKey, snake(row["key"])),
            _observation(row["live"]),
            _observation(row["published"]),
        )


@dataclass(frozen=True, slots=True)
class WriteReceipt:
    requested: SettingValue
    observed: SettingReading
    _handle: _native.Write = field(repr=False, compare=False)

    @classmethod
    def _read(cls, data: tuple[dict[str, Any], _native.Write]) -> WriteReceipt:
        row, handle = data
        return cls(_decode(row["requested"]), SettingReading._read(row["observed"]), handle)


class PublicationError(VelaError):
    """The observation that prevented confirmation remains available as last."""

    def __init__(self, cause: OperationError, last: SettingReading):
        super().__init__(cause)
        self.last = last


class Settings:
    def __init__(self, session: _native.Session):
        self._native = session

    @property
    def aio(self) -> AsyncSettings:
        return AsyncSettings(self)

    @operation
    def read(self, key: SettingKey) -> Request[SettingReading]:
        return Request(self._native.settings_read(variant(key)), SettingReading._read)

    @operation
    def write(self, key: SettingKey, value: SettingValue) -> Request[WriteReceipt]:
        """Write once. Both screen_timeout and return_home use milliseconds."""
        return Request(self._native.settings_write(_encode(key, value)), WriteReceipt._read)

    @operation
    def wait_published(self, receipt: WriteReceipt, *, timeout: float) -> Request[SettingReading]:
        """Observe this write on the same boot, for at most timeout seconds."""
        return Request(self._native.wait_published(receipt._handle, timeout), SettingReading._read)

    @operation
    def commit(self) -> Request[Commit]:
        """Ask the firmware to persist properties. Only confirmed implies acknowledgement."""
        return Request(self._native.settings_commit(), lambda value: cast(Commit, value.lower()))


class AsyncSettings(AsyncView[Settings]):
    read: Final = asynchronous(Settings.read)
    write: Final = asynchronous(Settings.write)
    wait_published: Final = asynchronous(Settings.wait_published)
    commit: Final = asynchronous(Settings.commit)
