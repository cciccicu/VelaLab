"""Rust error categories, portable across locales and command-line formatting."""

from __future__ import annotations

from dataclasses import dataclass
from enum import Enum
from typing import Any, Literal

from . import _native
from .receipts import FailureReceipt, InputStep, _failure

AppStep = Literal["wake", "back", "already_stopped", "stopped", "launch_queued"]


class ErrorCode(str, Enum):
    BUSY = "busy"
    TIMEOUT = "timeout"
    WIDGET_PENDING = "widget_pending"
    SCREEN_OFF = "screen_off"
    SESSION_CHANGED = "session_changed"
    BOOT_FAILED = "boot_failed"
    DEBUG_REQUIRED = "debug_required"
    COMPANION_DISCONNECTED = "companion_disconnected"
    INVALID_ARGUMENT = "invalid_argument"
    INVALID_INSTANCE_NAME = "invalid_instance_name"
    INSTANCE_NOT_FOUND = "instance_not_found"
    INSTANCE_ALREADY_EXISTS = "instance_already_exists"
    INSTANCE_REPLACED = "instance_replaced"
    INSTANCE_NOT_RUNNING = "instance_not_running"
    INSTANCE_RUNNING = "instance_running"
    QUICKAPP_UNAVAILABLE = "quickapp_unavailable"
    PATH_NOT_FOUND = "path_not_found"
    PERMISSION_DENIED = "permission_denied"
    PATH_ALREADY_EXISTS = "path_already_exists"
    NO_SPACE = "no_space"
    UNSUPPORTED = "unsupported"
    GUEST_ERROR = "guest_error"
    GUEST_DISABLED = "guest_disabled"
    GUEST_PROTOCOL = "guest_protocol"
    TRANSPORT_FAILED = "transport_failed"
    READBACK_FAILED = "readback_failed"
    MODULE_FAILED = "module_failed"
    DEVICE_OPERATION_FAILED = "device_operation_failed"


@dataclass(frozen=True, slots=True)
class OperationError:
    """One component failed. Other fields of a combined query can still be useful."""

    code: ErrorCode
    message: str

    @classmethod
    def _read(cls, data: dict[str, str]) -> OperationError:
        return cls(ErrorCode(data["code"]), data["message"])


def _issues(values: dict[str, dict[str, str]]) -> dict[str, OperationError]:
    return {name: OperationError._read(error) for name, error in values.items()}


class VelaError(RuntimeError):
    """Emulator error. Check code before deciding whether recovery is possible."""

    def __init__(
        self,
        cause: OperationError,
        *,
        guest_errno: int | None = None,
        completed: tuple[InputStep | AppStep, ...] = (),
        delivery: Literal["not_sent", "unknown"] | None = None,
        receipt: dict[str, Any] | None = None,
        report: dict[str, Any] | None = None,
    ):
        super().__init__(cause.message)
        self.code: ErrorCode = cause.code
        self.cause = cause
        self.guest_errno = guest_errno
        self.completed: tuple[InputStep | AppStep, ...] = tuple(completed)
        self.delivery = delivery
        self.report = report
        self.raw_receipt = receipt
        self.receipt: FailureReceipt | None = _failure(receipt)

    @classmethod
    def _from_native(cls, error: _native.Error) -> VelaError:
        cause, extra = error.args
        if "last" in extra:
            from .settings import PublicationError, SettingReading

            return PublicationError(
                OperationError._read(cause), SettingReading._read(extra["last"])
            )
        if "delivery" in extra:
            extra["completed"] = tuple(InputStep._read(x) for x in extra["completed"])
        return cls(OperationError._read(cause), **extra)
