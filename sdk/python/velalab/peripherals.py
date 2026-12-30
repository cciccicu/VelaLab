"""Hardware availability, panel and motor observations, and optical ADC input."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from typing import Any, Final, Literal

from . import _native
from ._calls import AsyncView, Request, asynchronous, nothing, operation


@dataclass(frozen=True, slots=True)
class Peripherals:
    display: bool
    haptic: bool
    optical: Literal["Gh3020"] | None
    audio: bool
    speaker: bool


@dataclass(frozen=True, slots=True)
class Region:
    x: int
    y: int
    width: int
    height: int


@dataclass(frozen=True, slots=True)
class LcdcStatus:
    sleeping: bool
    display_on: bool
    te_enabled: bool
    frame_busy: bool
    control_display: int | None
    panel_resets: int
    te_pulses: int
    starts: int
    done: int
    busy_rejections: int
    pixels: int
    last_change_us: int
    last_start_us: int | None
    last_done_us: int | None
    last_compose_us: int | None
    last_region: Region | None

    @classmethod
    def _read(cls, row: dict[str, Any]) -> LcdcStatus:
        region = None
        if "x" in row:
            region = Region(row.pop("x"), row.pop("y"), row.pop("width"), row.pop("height"))
        return cls(last_region=region, **row)


@dataclass(frozen=True, slots=True)
class DpuStatus:
    panel_power: bool
    panel_valid_frame: bool
    panel_hbm_mode: int
    panel_hbm_level: int
    frame_submits: int
    frame_errors: int
    dsi_packets: int


@dataclass(frozen=True, slots=True)
class DisplayStatus:
    """Brightness is a raw panel value with the reported bit depth."""

    boot_generation: int
    virtual_us: int
    visible: bool
    idle: bool
    reset_low: bool
    brightness: int | None
    brightness_bits: int | None
    composed: int
    transfer: LcdcStatus | DpuStatus

    @classmethod
    def _read(cls, row: dict[str, Any]) -> DisplayStatus:
        panel = row.pop("transfer")
        transfer = LcdcStatus._read(panel["Lcdc"]) if "Lcdc" in panel else DpuStatus(**panel["Dpu"])
        return cls(transfer=transfer, **row)


@dataclass(frozen=True, slots=True)
class HapticEffect:
    wave: int
    gain: int
    start_us: int
    duration_us: int | None
    elapsed_us: int


@dataclass(frozen=True, slots=True)
class HapticError:
    reason: str
    wave: int
    time_us: int


@dataclass(frozen=True, slots=True)
class HapticStatus:
    boot_generation: int
    active: bool
    effects: int
    completed: int
    stopped: int
    errors: int
    last: HapticEffect | None
    last_error: HapticError | None

    @classmethod
    def _read(cls, row: dict[str, Any]) -> HapticStatus:
        last, error = row.pop("last"), row.pop("last_error")
        return cls(
            last=HapticEffect(**last) if last else None,
            last_error=HapticError(**error) if error else None,
            **row,
        )


@dataclass(frozen=True, slots=True)
class Channel:
    slot: int
    rx: int
    divider: int


@dataclass(frozen=True, slots=True)
class OpticalStatus:
    boot_generation: int
    chip: Literal["Gh3020"]
    enabled: bool
    slots: int
    channels: tuple[Channel, ...]
    threshold: int
    pending: int
    words: int
    queued_bytes: int
    capacity_words: int
    discarded_bytes: int
    submitted: int
    read_bytes: int
    overruns: int
    signal_rate_hz: int
    signal_samples: int

    @classmethod
    def _read(cls, row: dict[str, Any]) -> OpticalStatus:
        return cls(
            channels=tuple(Channel(**c) for c in row.pop("channels")),
            signal_rate_hz=row.pop("signal_rate"),
            **row,
        )


class Optical:
    def __init__(self, session: _native.Session):
        self._native = session

    @property
    def aio(self) -> AsyncOptical:
        return AsyncOptical(self)

    @operation
    def status(self) -> Request[OpticalStatus]:
        return Request(self._native.optical_status(), OpticalStatus._read)

    @operation
    def enqueue_samples(self, words: Sequence[int]) -> Request[None]:
        return Request(self._native.enqueue_samples(words), nothing)

    @operation
    def set_signal(self, rate_hz: int, samples: Sequence[int]) -> Request[None]:
        return Request(self._native.set_signal(rate_hz, samples), nothing)

    @operation
    def clear_signal(self) -> Request[None]:
        return Request(self._native.clear_signal(), nothing)


class AsyncOptical(AsyncView[Optical]):
    status: Final = asynchronous(Optical.status)
    enqueue_samples: Final = asynchronous(Optical.enqueue_samples)
    set_signal: Final = asynchronous(Optical.set_signal)
    clear_signal: Final = asynchronous(Optical.clear_signal)
