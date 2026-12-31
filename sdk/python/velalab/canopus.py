"""Optional Supervisor protocol. No other SDK operation initializes Canopus."""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any, Final

from . import _native
from ._calls import AsyncView, Request, asynchronous, operation
from ._types import ArtifactSource, source
from .errors import OperationError, _issues
from .receipts import CanopusInfo, Deployment, Installation, Module


@dataclass(frozen=True, slots=True)
class CanopusEnvironment:
    """Guest filesystem inventory. Presence of an installer does not imply a running Supervisor."""

    installers: dict[str, list[str]]
    device_node: bool
    data_directory: bool
    registry_bytes: int | None
    inbox: list[str]
    module_data: list[str]
    resources: list[str]


@dataclass(frozen=True, slots=True)
class CanopusStatus:
    environment: CanopusEnvironment | None
    supervisor: CanopusInfo | None
    modules: list[Module] | None
    issues: dict[str, OperationError]

    @classmethod
    def _read(cls, row: dict[str, Any]) -> CanopusStatus:
        env = row["environment"]
        supervisor = row["supervisor"]
        modules = row["modules"]
        return cls(
            CanopusEnvironment(**env) if env is not None else None,
            CanopusInfo(**supervisor) if supervisor is not None else None,
            [Module(**m) for m in modules] if modules is not None else None,
            _issues(row["issues"]),
        )


class Canopus:
    """Separate requests for each module transition. No automatic activation or reboot."""

    def __init__(self, session: _native.Session):
        self._native = session

    @property
    def aio(self) -> AsyncCanopus:
        return AsyncCanopus(self)

    @operation
    def status(self) -> Request[CanopusStatus]:
        """Join Guest Tools inventory and Supervisor observations. Preserve per-source errors."""
        return Request(self._native.canopus_status(), CanopusStatus._read)

    @operation
    def environment(self) -> Request[CanopusEnvironment]:
        """Inspect the filesystem independently of the Supervisor."""
        return Request(self._native.canopus_environment(), lambda row: CanopusEnvironment(**row))

    @operation
    def info(self) -> Request[CanopusInfo]:
        """Read the running Supervisor's firmware target and safe-mode diagnostics."""
        return Request(self._native.canopus_info(), lambda row: CanopusInfo(**row))

    @operation
    def modules(self) -> Request[list[Module]]:
        """Read observed module slots, states, pending updates and activation errors."""
        return Request(self._native.canopus_modules(), lambda rows: [Module(**row) for row in rows])

    @operation
    def install(self, module: ArtifactSource) -> Request[Installation]:
        """Install a native .canopus package. Inspect the ACK before deciding what to do next."""
        return Request(self._native.install("canopus", source(module), False), Installation._read)

    @operation
    def enable(self, module_id: str) -> Request[Deployment]:
        """Request that a module be enabled."""
        return Request(self._native.set_module_enabled(module_id, True), Deployment._read)

    @operation
    def disable(self, module_id: str) -> Request[Deployment]:
        """Request disable. The ACK may require a future reboot."""
        return Request(self._native.set_module_enabled(module_id, False), Deployment._read)

    @operation
    def activate(self, module_id: str) -> Request[Deployment]:
        """Request activation and preserve the observed module state."""
        return Request(self._native.activate_module(module_id), Deployment._read)

    @operation
    def switch_generation(self, module_id: str) -> Request[Deployment]:
        """Schedule the other generation, which may be a cancelled update."""
        return Request(self._native.switch_module_generation(module_id), Deployment._read)

    @operation
    def cancel_pending(self, module_id: str) -> Request[Deployment]:
        """Cancel a change which has not yet taken effect."""
        return Request(self._native.cancel_pending_module(module_id), Deployment._read)

    @operation
    def uninstall(self, module_id: str) -> Request[Deployment]:
        """Request removal. Inspect result, confirmed, reboot_required and observed."""
        return Request(self._native.remove_module(module_id), Deployment._read)


class AsyncCanopus(AsyncView[Canopus]):
    status: Final = asynchronous(Canopus.status)
    environment: Final = asynchronous(Canopus.environment)
    info: Final = asynchronous(Canopus.info)
    modules: Final = asynchronous(Canopus.modules)
    install: Final = asynchronous(Canopus.install)
    enable: Final = asynchronous(Canopus.enable)
    disable: Final = asynchronous(Canopus.disable)
    activate: Final = asynchronous(Canopus.activate)
    switch_generation: Final = asynchronous(Canopus.switch_generation)
    cancel_pending: Final = asynchronous(Canopus.cancel_pending)
    uninstall: Final = asynchronous(Canopus.uninstall)
