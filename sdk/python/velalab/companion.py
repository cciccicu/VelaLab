"""Bluetooth ownership and phone-side operations on a running session."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import asdict, dataclass
from datetime import datetime
from typing import Final, Literal, TypeAlias

from . import _native
from ._calls import AsyncView, Request, asynchronous, nothing, operation
from ._types import variant
from .phone import PhoneBatch, PhoneCursor, Queued
from .weather import City, Weather

Query: TypeAlias = Literal[
    "battery",
    "basic_status",
    "wear",
    "storage",
    "preferences",
    "quiet",
    "app_layout",
    "vibration",
    "app_order",
    "sports",
    "dnd_sync",
    "notifications",
]


@dataclass(frozen=True, slots=True)
class Notice:
    source: str
    id: int
    app_name: str
    title: str
    text: str
    time: datetime
    subtitle: str = ""


class Companion:
    def __init__(self, session: _native.Session):
        self._native = session

    @property
    def aio(self) -> AsyncCompanion:
        return AsyncCompanion(self)

    @operation
    def connect(self) -> Request[None]:
        """Connect the built-in companion after an external client releases the link."""
        return Request(self._native.connect_companion(), nothing)

    @operation
    def disconnect(self) -> Request[None]:
        return Request(self._native.disconnect_companion(), nothing)

    @operation
    def open_astrobox(self) -> Request[None]:
        """Open the registered AstroBox URL. Connection is a separate event."""
        return Request(self._native.open_astrobox(), nothing)

    @operation
    def xring_hci_port(self) -> Request[int]:
        """Disconnect the built-in companion and return the exclusive XRING H4 port."""
        return Request(self._native.xring_hci_port(), int)

    @operation
    def events(self, after: PhoneCursor | None = None) -> Request[PhoneBatch]:
        """Read retained events, including after disconnect. Check link, reply and missed."""
        return Request(
            self._native.phone_events(asdict(after) if after else None), PhoneBatch._read
        )

    @operation
    def request(self, query: Query) -> Request[Queued]:
        """Queue a query. events(after=queued.before) can also contain unsolicited reports."""
        return Request(self._native.phone_request(variant(query)), Queued._read)

    @operation
    def post_notice(self, notice: Notice) -> Request[Queued]:
        data = asdict(notice)
        data["time"] = notice.time.isoformat()
        return Request(self._native.post_notice(data), Queued._read)

    @operation
    def withdraw_notice(self, source: str, id: int) -> Request[Queued]:
        return Request(self._native.withdraw_notice(source, id), Queued._read)

    @operation
    def set_app_layout(self, layout: Literal["list", "grid", "grid_with_text"]) -> Request[Queued]:
        return Request(self._native.phone_configure({"AppLayout": variant(layout)}), Queued._read)

    @operation
    def set_dnd_sync(self, enabled: bool) -> Request[Queued]:
        """Change whether the watch synchronizes do-not-disturb with the phone."""
        return Request(self._native.phone_configure({"SyncDnd": enabled}), Queued._read)

    @operation
    def set_phone_dnd(self, enabled: bool) -> Request[Queued]:
        """Report the phone's current do-not-disturb state."""
        return Request(self._native.phone_configure({"PhoneDnd": enabled}), Queued._read)

    @operation
    def set_notifications(
        self, *, auto_screen: bool, only_lockscreen: bool, only_wear: bool | None = None
    ) -> Request[Queued]:
        values = {
            "auto_screen": auto_screen,
            "only_lockscreen": only_lockscreen,
            "only_wear": only_wear,
        }
        return Request(self._native.phone_configure({"Notifications": values}), Queued._read)

    @operation
    def reorder_apps(self, snapshot: PhoneCursor, indices: Sequence[int]) -> Request[Queued]:
        """Use the most recent AppOrder event cursor on this link, once."""
        return Request(self._native.reorder_apps(asdict(snapshot), indices), Queued._read)

    @operation
    def send_weather(self, weather: Weather) -> Request[Queued]:
        return Request(self._native.send_weather(weather._encode()), Queued._read)

    @operation
    def request_weather_locations(self) -> Request[Queued]:
        return Request(self._native.request_weather_locations(), Queued._read)

    @operation
    def add_weather_location(self, city: City) -> Request[Queued]:
        return Request(self._native.add_weather_location(asdict(city)), Queued._read)

    @operation
    def remove_weather_location(self, city: City) -> Request[Queued]:
        return Request(self._native.remove_weather_location(asdict(city)), Queued._read)

    @operation
    def request_weather_config(self) -> Request[Queued]:
        return Request(self._native.request_weather_config(), Queued._read)

    @operation
    def set_weather_config(
        self, unit: Literal["celsius", "fahrenheit"], *, alerts: bool
    ) -> Request[Queued]:
        return Request(self._native.set_weather_config(variant(unit), alerts), Queued._read)


class AsyncCompanion(AsyncView[Companion]):
    connect: Final = asynchronous(Companion.connect)
    disconnect: Final = asynchronous(Companion.disconnect)
    open_astrobox: Final = asynchronous(Companion.open_astrobox)
    xring_hci_port: Final = asynchronous(Companion.xring_hci_port)
    events: Final = asynchronous(Companion.events)
    request: Final = asynchronous(Companion.request)
    post_notice: Final = asynchronous(Companion.post_notice)
    withdraw_notice: Final = asynchronous(Companion.withdraw_notice)
    set_app_layout: Final = asynchronous(Companion.set_app_layout)
    set_dnd_sync: Final = asynchronous(Companion.set_dnd_sync)
    set_phone_dnd: Final = asynchronous(Companion.set_phone_dnd)
    set_notifications: Final = asynchronous(Companion.set_notifications)
    reorder_apps: Final = asynchronous(Companion.reorder_apps)
    send_weather: Final = asynchronous(Companion.send_weather)
    request_weather_locations: Final = asynchronous(Companion.request_weather_locations)
    add_weather_location: Final = asynchronous(Companion.add_weather_location)
    remove_weather_location: Final = asynchronous(Companion.remove_weather_location)
    request_weather_config: Final = asynchronous(Companion.request_weather_config)
    set_weather_config: Final = asynchronous(Companion.set_weather_config)
