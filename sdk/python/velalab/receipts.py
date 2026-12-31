"""Typed device replies. Keep absence, rejection, acceptance and verification distinct."""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any, Literal, TypeAlias

ActionKind = Literal["wake", "screen_off", "keep_awake", "delay", "tap", "swipe", "button", "crown"]
ResourceKind = Literal["quick_app", "watchface", "canopus"]
InstallStatus = Literal["skipped", "accepted", "confirmed"]
ModuleAck = Literal["accepted", "queued", "running", "completed", "reboot_required"]


@dataclass(frozen=True, slots=True)
class InputStep:
    """One completed action. sent indicates input delivery, independent of UI changes."""

    kind: ActionKind
    sent: bool
    duration_ms: int | None = None
    enabled: bool | None = None

    @classmethod
    def _read(cls, data: dict[str, Any]) -> InputStep:
        return cls(data["type"], data["sent"], data.get("duration_ms"), data.get("enabled"))


@dataclass(frozen=True, slots=True)
class App:
    """Companion registry entry, independent of the installed manifest or scheduler."""

    package: str
    name: str
    version: int


@dataclass(frozen=True, slots=True)
class Watchface:
    """IDs are strings. Leading zeroes matter. Unknown current and version values stay None."""

    id: str
    title: str | None
    current: bool | None
    version_code: int | None


@dataclass(frozen=True, slots=True)
class CanopusInfo:
    target_id: str | None
    framework_revision: int
    safe_mode: bool
    safe_mode_reason: int
    error_code: int
    module_count: int
    flags: int
    locale_or_scan_summary: int
    request_slots: int | None
    host_window: int | None
    max_l2_payload: int | None


@dataclass(frozen=True, slots=True)
class Module:
    id: str
    slot: int
    version: int
    state: int
    state_name: str
    enabled: bool | None
    lifecycle_class: int
    flags: int
    has_alternate: bool
    update_pending: bool
    activation_error: int


@dataclass(frozen=True, slots=True)
class Deployment:
    """A Canopus ACK. A pending result leaves reboot_required unknown."""

    id: str
    result: ModuleAck
    confirmed: bool
    reboot_required: bool | None
    observed: Module | None
    requested_version: int | None = None
    target_id: str | None = None

    @classmethod
    def _read(cls, data: dict[str, Any]) -> Deployment:
        row = data.copy()
        if row["observed"] is not None:
            row["observed"] = Module(**row["observed"])
        return cls(**row)


@dataclass(frozen=True, slots=True)
class ReadbackFailure:
    """The device replied, but the resulting state could not be verified."""

    id: str
    reboot_required: bool | None
    reason: str


@dataclass(frozen=True, slots=True)
class ModuleFailure:
    """A negative Canopus reply. Supervisor diagnostics may reflect a later query."""

    id: str
    result: Literal["rejected", "disallowed", "failed"]
    supervisor: CanopusInfo | None
    observed: Module | None


FailureReceipt: TypeAlias = ReadbackFailure | ModuleFailure


def _failure(data: dict[str, Any] | None) -> FailureReceipt | None:
    if data is None:
        return None
    if "Readback" in data:
        return ReadbackFailure(**data["Readback"])
    row = data["Rejected"]
    return ModuleFailure(
        row["id"],
        row["result"],
        CanopusInfo(**row["supervisor"]) if row["supervisor"] is not None else None,
        Module(**row["observed"]) if row["observed"] is not None else None,
    )


@dataclass(frozen=True, slots=True)
class VerifiedFiles:
    files: int
    bytes: int


@dataclass(frozen=True, slots=True)
class QuickAppDetails:
    """package and version come from the RPK. Only observed comes from the device."""

    package: str
    version: int
    observed: App | None


@dataclass(frozen=True, slots=True)
class Installation:
    """Skipped has no ACK. Accepted alone does not confirm an installed version."""

    status: InstallStatus
    kind: ResourceKind
    details: QuickAppDetails | Watchface | Deployment
    verification: VerifiedFiles | None
    raw: dict[str, Any] = field(repr=False, compare=False)

    @property
    def reboot_required(self) -> bool | None:
        return self.details.reboot_required if isinstance(self.details, Deployment) else None

    @classmethod
    def _read(cls, data: dict[str, Any]) -> Installation:
        info = data["details"]
        details: QuickAppDetails | Watchface | Deployment
        kind: ResourceKind
        if "QuickApp" in info:
            kind = "quick_app"
            row = info["QuickApp"]
            observed = row["observed"]
            details = QuickAppDetails(
                row["package"], row["version"], App(**observed) if observed is not None else None
            )
        elif "Watchface" in info:
            kind = "watchface"
            details = Watchface(**info["Watchface"])
        else:
            kind = "canopus"
            details = Deployment._read(info["Canopus"])
        check = data["verification"]
        return cls(
            data["status"],
            kind,
            details,
            VerifiedFiles(**check) if check is not None else None,
            data,
        )
