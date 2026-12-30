"""Typed watch events. Numeric firmware codes are preserved, including unknown values."""

from __future__ import annotations

from dataclasses import dataclass
from datetime import datetime
from typing import Any, Literal, TypeAlias

from ._types import utc_timestamp
from .weather import City


@dataclass(frozen=True, slots=True)
class PhoneCursor:
    session: str
    sequence: int


@dataclass(frozen=True, slots=True)
class Queued:
    """History position before dispatch and the Bluetooth link used."""

    before: PhoneCursor
    link: int

    @classmethod
    def _read(cls, row: dict[str, Any]) -> Queued:
        return cls(PhoneCursor(**row["before"]), row["link"])


@dataclass(frozen=True, slots=True)
class Battery:
    percent: int
    charging: int | None


@dataclass(frozen=True, slots=True)
class Status:
    battery: int | None
    charging: bool
    wearing: bool
    sleeping: bool


@dataclass(frozen=True, slots=True)
class Changed:
    charging: int | None
    wearing: int | None
    sleeping: int | None


@dataclass(frozen=True, slots=True)
class Wearing:
    value: int


@dataclass(frozen=True, slots=True)
class Storage:
    used: int
    total: int


@dataclass(frozen=True, slots=True)
class Notification:
    auto_screen: int
    only_lockscreen: int
    only_wear: int | None


@dataclass(frozen=True, slots=True)
class Preferences:
    notification: Notification | None
    sync_dnd: bool | None
    wear_mode: int | None
    disconnect_alert: bool | None


@dataclass(frozen=True, slots=True)
class HourMinute:
    hour: int
    minute: int


@dataclass(frozen=True, slots=True)
class Timing:
    mode: int
    start: HourMinute | None
    end: HourMinute | None
    repeat_days: int | None


@dataclass(frozen=True, slots=True)
class AppLayout:
    layout: int
    supported: int | None


@dataclass(frozen=True, slots=True)
class App:
    id: str
    name: str
    hidden: bool | None
    persist: bool | None
    can_more: bool | None
    in_more: bool | None


@dataclass(frozen=True, slots=True)
class AppOrder:
    apps: tuple[App, ...]


@dataclass(frozen=True, slots=True)
class Sport:
    kind: int
    show: bool


@dataclass(frozen=True, slots=True)
class Sports:
    items: tuple[Sport, ...]
    shortcut: int | None


@dataclass(frozen=True, slots=True)
class Vibration:
    kind: int
    id: int
    builtins: int | None


@dataclass(frozen=True, slots=True)
class Vibrations:
    items: tuple[Vibration, ...]


@dataclass(frozen=True, slots=True)
class ListTooLong:
    count: int


@dataclass(frozen=True, slots=True)
class ErrorReply:
    code: int


@dataclass(frozen=True, slots=True)
class WeatherConfig:
    unit: int | None
    alerts: int | None


@dataclass(frozen=True, slots=True)
class Cities:
    items: tuple[City, ...]


Reply: TypeAlias = (
    Battery
    | Status
    | Changed
    | Wearing
    | Storage
    | Preferences
    | Timing
    | AppLayout
    | AppOrder
    | Sports
    | Vibrations
    | ListTooLong
    | ErrorReply
    | WeatherConfig
    | Cities
    | Literal["empty", "data"]
)


def _reply(tagged: Any) -> Reply:
    if tagged == "Empty":
        return "empty"
    if tagged == "Data":
        return "data"
    if "System" in tagged:
        tagged = tagged["System"]
    ((kind, value),) = tagged.items()
    match kind:
        case "Battery":
            return Battery(**value)
        case "Status":
            return Status(**value)
        case "Changed":
            return Changed(**value)
        case "Wearing":
            return Wearing(value)
        case "Storage":
            return Storage(**value)
        case "Preferences":
            if value["notification"] is not None:
                value["notification"] = Notification(**value["notification"])
            return Preferences(**value)
        case "Timing":
            for field in ("start", "end"):
                if value[field] is not None:
                    value[field] = HourMinute(**value[field])
            return Timing(**value)
        case "AppLayout":
            return AppLayout(**value)
        case "AppOrder":
            return AppOrder(tuple(App(**item) for item in value))
        case "Sports":
            return Sports(tuple(Sport(**item) for item in value["items"]), value["shortcut"])
        case "Vibration":
            return Vibrations(tuple(Vibration(**item) for item in value))
        case "ListTooLong":
            return ListTooLong(**value)
        case "ErrorCode":
            return ErrorReply(value)
        case "WeatherConfig":
            return WeatherConfig(**value)
        case "Cities":
            return Cities(tuple(City(**city) for city in value))
        case _:
            raise ValueError(f"unknown companion reply {kind!r}")


@dataclass(frozen=True, slots=True)
class PhoneEvent:
    cursor: PhoneCursor
    link: int
    time: datetime
    service: Literal["system", "weather", "notification"]
    command: int
    reply: Reply

    @classmethod
    def _read(cls, row: dict[str, Any]) -> PhoneEvent:
        return cls(
            PhoneCursor(**row["cursor"]),
            row["link"],
            utc_timestamp(row["time"]),
            row["service"].lower(),
            row["command"],
            _reply(row["reply"]),
        )


@dataclass(frozen=True, slots=True)
class PhoneBatch:
    events: tuple[PhoneEvent, ...]
    cursor: PhoneCursor
    missed: int

    @classmethod
    def _read(cls, row: dict[str, Any]) -> PhoneBatch:
        return cls(
            tuple(PhoneEvent._read(e) for e in row["events"]),
            PhoneCursor(**row["cursor"]),
            row["missed"],
        )
