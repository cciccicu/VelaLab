"""Physical inputs, live readback and chip counters. All vectors use chip axes."""

from __future__ import annotations

from dataclasses import asdict, dataclass
from typing import Any, Final, Literal, TypeAlias

from . import _native
from ._calls import AsyncView, Request, asynchronous, nothing, operation
from .presets import HardwareKind, InputSpec, _spec

Axes: TypeAlias = tuple[int, int, int]


@dataclass(frozen=True, slots=True)
class GnssFix:
    """One WGS84 fix. Position is in microdegrees, altitude in decimetres.

    speed_cms is cm/s. course_deci_deg is in tenths of a degree. The receiver
    repeats the same fix until explicitly changed or the signal is removed.
    """

    latitude_udeg: int
    longitude_udeg: int
    altitude_dm: int
    speed_cms: int
    course_deci_deg: int


@dataclass(frozen=True, slots=True)
class GnssSignal:
    signal: bool


@dataclass(frozen=True, slots=True)
class Battery:
    mv: int
    load_ma: int


@dataclass(frozen=True, slots=True)
class Barometer:
    pa: int
    centi_c: int


@dataclass(frozen=True, slots=True)
class Motion:
    mg: Axes
    mdps: Axes
    nt: Axes


HardwareValue: TypeAlias = bool | int | Axes | tuple[int, int] | Motion | Barometer | Battery
HardwareInput: TypeAlias = HardwareValue | GnssFix | None


@dataclass(frozen=True, slots=True)
class HardwareReading:
    """Current input, write specification and count, if the chip exposes one."""

    kind: HardwareKind
    value: HardwareValue | GnssSignal
    input: InputSpec
    samples: int | None

    @classmethod
    def _read(cls, row: dict[str, Any]) -> HardwareReading:
        kind = row["type"]
        value = row["value"]
        if kind == "motion":
            value = Motion(tuple(value["mg"]), tuple(value["mdps"]), tuple(value["nt"]))
        elif kind == "gnss":
            value = GnssSignal(**value)
        elif kind == "battery":
            value = Battery(**value)
        elif kind == "barometer":
            value = Barometer(**value)
        elif isinstance(value, list):
            value = tuple(value)
        return cls(kind, value, _spec(row["input"]), row["samples"])


@dataclass(frozen=True, slots=True)
class MotionReadings:
    """Raw inputs and chip counters on the emulator clock.

    imu_fifo_bytes and mag_consumed count guest reads. A conversion counter
    increasing alone cannot confirm a guest read or an application callback.
    """

    virtual_ms: int
    acceleration_mg: Axes
    angular_rate_mdps: Axes
    imu_samples: int
    gyro_samples: int
    imu_fifo_bytes: int
    magnetic_nt: Axes | None = None
    light_adc: tuple[int, int] | None = None
    mag_samples: int | None = None
    mag_consumed: int | None = None
    light_samples: int | None = None
    baro_pa: int | None = None
    baro_centi_c: int | None = None
    baro_samples: int | None = None


@dataclass(frozen=True, slots=True)
class BesHardware:
    platform: Literal["bes"]
    battery_percent: int
    power_connected: bool
    readings: MotionReadings | None
    gnss_signal: bool | None = None
    gnss_samples: int | None = None


@dataclass(frozen=True, slots=True)
class XringHardware:
    platform: Literal["xring"]
    battery_mv: int
    battery_load_ma: int
    power_connected: bool
    charger_active: bool
    pvt_input: int
    pvt_samples: int
    gnss_signal: bool
    gnss_samples: int
    readings: MotionReadings


RawHardware: TypeAlias = BesHardware | XringHardware


def _raw(row: dict[str, Any]) -> RawHardware:
    r = row["readings"]
    if r is not None:
        for key in ("acceleration_mg", "angular_rate_mdps", "magnetic_nt", "light_adc"):
            if r.get(key) is not None:
                r[key] = tuple(r[key])
        row["readings"] = MotionReadings(**r)
    if row["platform"] == "bes":
        return BesHardware(**row)
    return XringHardware(**row)


class Hardware:
    """Use Session.model.hardware to discover supported inputs and inclusive ranges."""

    def __init__(self, session: _native.Session):
        self._native = session

    @property
    def aio(self) -> AsyncHardware:
        return AsyncHardware(self)

    @operation
    def read(self) -> Request[dict[HardwareKind, HardwareReading]]:
        """Read the current inputs, keyed by kind. GNSS only exposes signal presence."""
        return Request(
            self._native.hardware(),
            lambda rows: {r["type"]: HardwareReading._read(r) for r in rows},
        )

    @operation
    def raw(self) -> Request[RawHardware]:
        """Read platform-specific counters, battery and signal state together."""
        return Request(self._native.raw_hardware(), _raw)

    def _set(self, kind: HardwareKind, value: HardwareInput) -> Request[None]:
        data = asdict(value) if isinstance(value, (GnssFix, Motion, Barometer, Battery)) else value
        return Request(self._native.set_hardware({"type": kind, "value": data}), nothing)

    @operation
    def set(self, kind: HardwareKind, value: HardwareInput) -> Request[None]:
        """Write a named input. Use a scalar, vector or the corresponding value object."""
        return self._set(kind, value)

    @operation
    def set_acceleration(self, x: int, y: int, z: int) -> Request[None]:
        """Set chip acceleration in mg (±16,000 per axis)."""
        return self._set("acceleration", (x, y, z))

    @operation
    def set_gyroscope(self, x: int, y: int, z: int) -> Request[None]:
        """Set angular velocity in thousandths of a degree per second."""
        return self._set("gyroscope", (x, y, z))

    @operation
    def set_magnetic(self, x: int, y: int, z: int) -> Request[None]:
        """Set the three magnetic field components in nT."""
        return self._set("magnetic", (x, y, z))

    @operation
    def set_motion(self, *, mg: Axes, mdps: Axes, nt: Axes) -> Request[None]:
        """Validate and update all nine axes in one operation."""
        return self._set("motion", Motion(mg, mdps, nt))

    @operation
    def set_barometer(self, pa: int, centi_c: int) -> Request[None]:
        """Set pressure in pascals and temperature in hundredths of a degree Celsius."""
        return self._set("barometer", Barometer(pa, centi_c))

    @operation
    def set_light(self, ambient: int, infrared: int) -> Request[None]:
        """Set two raw ADC channels (0–65,535). The guest calculates lux and brightness."""
        return self._set("light", (ambient, infrared))

    @operation
    def set_battery_level(self, percent: int) -> Request[None]:
        """Set BES gauge input, 0–100. Guest battery UI may smooth changes."""
        return self._set("battery_level", percent)

    @operation
    def set_power(self, connected: bool) -> Request[None]:
        """Connect or disconnect external power."""
        return self._set("power", connected)

    @operation
    def set_battery(self, mv: int, load_ma: int) -> Request[None]:
        """Set XRING cell voltage and load. The guest computes charge."""
        return self._set("battery", Battery(mv, load_ma))

    @operation
    def set_temperature(self, adc: int) -> Request[None]:
        """Set the XRING on-chip temperature ADC, 0–1023."""
        return self._set("temperature", adc)

    @operation
    def set_gnss(self, fix: GnssFix | None) -> Request[None]:
        """Inject one repeating GNSS fix. Pass None to remove signal."""
        return self._set("gnss", fix)


class AsyncHardware(AsyncView[Hardware]):
    read: Final = asynchronous(Hardware.read)
    raw: Final = asynchronous(Hardware.raw)
    set: Final = asynchronous(Hardware.set)
    set_acceleration: Final = asynchronous(Hardware.set_acceleration)
    set_gyroscope: Final = asynchronous(Hardware.set_gyroscope)
    set_magnetic: Final = asynchronous(Hardware.set_magnetic)
    set_motion: Final = asynchronous(Hardware.set_motion)
    set_barometer: Final = asynchronous(Hardware.set_barometer)
    set_light: Final = asynchronous(Hardware.set_light)
    set_battery_level: Final = asynchronous(Hardware.set_battery_level)
    set_power: Final = asynchronous(Hardware.set_power)
    set_battery: Final = asynchronous(Hardware.set_battery)
    set_temperature: Final = asynchronous(Hardware.set_temperature)
    set_gnss: Final = asynchronous(Hardware.set_gnss)
