"""Immutable stock presets and physical input descriptions from the Rust model table."""

from __future__ import annotations

from dataclasses import dataclass
from functools import lru_cache
from typing import Any, Literal

from . import _native
from .errors import ErrorCode, OperationError, VelaError

Button = Literal["home", "down", "sport"]
HardwareKind = Literal[
    "acceleration",
    "gyroscope",
    "magnetic",
    "motion",
    "barometer",
    "light",
    "battery_level",
    "power",
    "battery",
    "temperature",
    "gnss",
]


@dataclass(frozen=True, slots=True)
class InputField:
    name: str
    min: int
    max: int
    unit: str
    count: int


@dataclass(frozen=True, slots=True)
class BooleanSpec:
    kind: Literal["boolean"]


@dataclass(frozen=True, slots=True)
class IntegerSpec:
    """Inclusive range per component. count=1 means a scalar."""

    kind: Literal["integer"]
    min: int
    max: int
    unit: str
    count: int


@dataclass(frozen=True, slots=True)
class ObjectSpec:
    kind: Literal["object"]
    fields: tuple[InputField, ...]
    nullable: bool


InputSpec = BooleanSpec | IntegerSpec | ObjectSpec


def _spec(data: dict[str, Any]) -> InputSpec:
    if data["kind"] == "boolean":
        return BooleanSpec(**data)
    if data["kind"] == "integer":
        return IntegerSpec(**data)
    return ObjectSpec(
        data["kind"], tuple(InputField(**x) for x in data["fields"]), data["nullable"]
    )


@dataclass(frozen=True, slots=True)
class HardwareCapability:
    kind: HardwareKind
    input: InputSpec


@dataclass(frozen=True, slots=True)
class Firmware:
    version: str
    url: str
    quick_app_note: Literal["no_service", "launch_crash", "limited_launcher"] | None


@dataclass(frozen=True, slots=True)
class Storage:
    kind: Literal["yaffs", "indexed_yaffs", "resource", "emmc", "xring_emmc", "dual_nor_emmc"]
    pages: int | None = None
    magic: str | None = None
    gib: int | None = None
    sensor_mib: int | None = None
    factory_partition: bool | None = None
    sensor: bool | None = None
    recovery: bool | None = None
    log_partition: str | None = None


@dataclass(frozen=True, slots=True)
class Model:
    board: str
    name: str
    model_number: str
    astrobox_id: str | None
    alias: str | None
    primary: str
    variant: str
    advanced: bool
    product: str
    experimental: bool
    local_firmware_only: bool
    platform: Literal["bes", "xring"]
    chip: str
    firmware: tuple[Firmware, ...]
    default_version: str
    versions: tuple[str, ...]
    screen: tuple[int, int]
    shape: Literal["pill", "rounded_rect", "round"]
    corner_radius: int
    buttons: tuple[Button, ...]
    crown: bool
    hardware: tuple[HardwareCapability, ...]
    storage: Storage
    uart: int
    boot_seconds: int
    firmware_files: tuple[str, ...]

    @property
    def variants(self) -> tuple[Model, ...]:
        """All boards of this product, including its standard board."""
        return tuple(m for m in _catalog() if m.primary == self.primary)

    def visible_span(self, y: int) -> range:
        """Return the half-open range of visible x coordinates on row y."""
        if not 0 <= y < self.screen[1]:
            return range(0)
        return range(*_native.visible_span(self.board, y))

    def screen_point(
        self, x: int, y: int, *, rotation: Literal[0, 90, 180, 270]
    ) -> tuple[int, int]:
        """Map a logical pixel to the panel after clockwise rotation in degrees.

        Rotation is supplied by the caller, never inferred from the board. For
        quarter turns the logical width and height are interchanged. Check the
        resulting physical pixel with visible_span before sending input.
        """
        width, height = self.screen
        if rotation == 90:
            x, y = width - 1 - y, x
        elif rotation == 180:
            x, y = width - 1 - x, height - 1 - y
        elif rotation == 270:
            x, y = y, height - 1 - x
        elif rotation != 0:
            raise ValueError("rotation must be 0, 90, 180 or 270 degrees")
        if not (0 <= x < width and 0 <= y < height):
            raise ValueError(f"Point outside the {width}x{height} panel after rotation")
        return x, y

    def capability(self, kind: HardwareKind) -> HardwareCapability | None:
        """Return the board's input constraints or None when the input is unavailable."""
        return next((item for item in self.hardware if item.kind == kind), None)

    def supports(self, kind: HardwareKind) -> bool:
        """Check the advertised hardware input before writing it."""
        return self.capability(kind) is not None


def _model(row: dict[str, Any]) -> Model:
    kind, storage = next(iter(row.pop("storage").items()))
    variant = row.pop("variant")
    row["astrobox_id"] = row["astrobox_id"] or None
    return Model(
        primary=variant["primary"],
        variant=variant["label"],
        advanced=variant["advanced"],
        **row,
        storage=Storage(kind, **storage),
    )


@lru_cache(maxsize=1)
def _catalog() -> tuple[Model, ...]:
    result = []
    for row in _native.models():
        row["hardware"] = tuple(
            HardwareCapability(h["type"], _spec(h["input"])) for h in row["hardware"]
        )
        row["firmware"] = tuple(Firmware(**f) for f in row["firmware"])
        for name in ("versions", "screen", "buttons", "firmware_files"):
            row[name] = tuple(row[name])
        result.append(_model(row))
    return tuple(result)


def models(*, details: bool = False) -> tuple[Model, ...]:
    """List one standard board per product, or every board with details=True."""
    if details:
        return _catalog()
    return tuple(m for m in _catalog() if m.board == m.primary)


def model(board: str) -> Model:
    """Resolve an exact board code or AstroBox resource ID, e.g. o66 or xmb10."""
    for preset in _catalog():
        if preset.board == board or (preset.alias is not None and preset.alias == board):
            return preset
    raise VelaError(OperationError(ErrorCode.INVALID_ARGUMENT, f"Unknown board or AstroBox ID {board!r}"))
