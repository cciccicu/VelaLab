"""Caller-supplied weather reports. All timestamps carry a UTC offset."""

from __future__ import annotations

from dataclasses import asdict, dataclass
from datetime import datetime
from typing import Any, Literal


@dataclass(frozen=True, slots=True)
class City:
    location_key: str
    name: str


@dataclass(frozen=True, slots=True)
class Air:
    index: int
    label: str


@dataclass(frozen=True, slots=True)
class Wind:
    degrees: int
    beaufort: int


@dataclass(frozen=True, slots=True)
class Current:
    condition: int
    celsius: int
    relative_humidity: int
    wind: Wind
    uv_index: int
    air: Air
    pressure_pa: int | None = None


@dataclass(frozen=True, slots=True)
class Forecast:
    low_c: int
    high_c: int
    condition_from: int
    condition_to: int
    air: Air
    wind: Wind | None = None
    sunlight: tuple[datetime, datetime] | None = None

    def _encode(self) -> dict[str, Any]:
        row = asdict(self)
        if self.sunlight is not None:
            row["sunlight"] = tuple(t.isoformat() for t in self.sunlight)
        return row


@dataclass(frozen=True, slots=True)
class Forecasts:
    period: Literal["daily", "hourly"]
    items: tuple[Forecast, ...]


@dataclass(frozen=True, slots=True)
class Weather:
    published: datetime
    city: str
    name: str
    location_key: str
    current_location: bool
    report: Current | Forecasts

    def _encode(self) -> dict[str, Any]:
        report = self.report
        payload: dict[str, Any]
        if isinstance(report, Current):
            payload = {"Current": asdict(report)}
        else:
            payload = {report.period.capitalize(): [item._encode() for item in report.items]}
        return {
            "published": self.published.isoformat(),
            "city": self.city,
            "name": self.name,
            "location_key": self.location_key,
            "current_location": self.current_location,
            "report": payload,
        }
