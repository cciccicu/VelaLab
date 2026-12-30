"""Quick applications. Registry, installed program, task and observed page are independent."""

from __future__ import annotations

import builtins
from collections.abc import Iterator
from dataclasses import dataclass, field
from typing import Any, Final, Literal

from . import _native
from ._calls import AsyncView, Request, asynchronous, nothing, operation
from ._types import ArtifactSource, LocalPath, source
from .errors import OperationError, _issues
from .receipts import App, Installation

StopOutcome = Literal["stopped", "already_stopped"]


@dataclass(frozen=True, slots=True)
class QuickApp:
    """None means unavailable. pages is the observed stack and may lack earlier events."""

    package: str
    name: str | None
    program_version: int | None
    registered_version: int | None
    registered: bool | None
    program_present: bool | None
    running: bool | None
    pid: int | None
    last_state: str | None
    last_transition: str | None
    pages: list[str]
    page_shown: bool | None


@dataclass(frozen=True, slots=True)
class QuickApps:
    apps: list[QuickApp]
    issues: dict[str, OperationError]

    def __iter__(self) -> Iterator[QuickApp]:
        return iter(self.apps)

    def get(self, package: str) -> QuickApp | None:
        """Find an entry in this sample. Inspect issues before concluding it is absent."""
        return next((app for app in self.apps if app.package == package), None)

    @classmethod
    def _read(cls, row: dict[str, Any]) -> QuickApps:
        return cls([QuickApp(**app) for app in row["apps"]], _issues(row["issues"]))


@dataclass(frozen=True, slots=True)
class AppData:
    package: str
    pid: int | None
    program: str
    directories: list[str]


@dataclass(frozen=True, slots=True)
class DataTransfer:
    """Uncompressed file counts and bytes. archive is populated on in-memory export."""

    files: int
    directories: int
    bytes: int
    archive: builtins.bytes | None = field(default=None, repr=False)


class Apps:
    """Operations on existing packages and RPKs. Only launch and restart start an app."""

    def __init__(self, session: _native.Session):
        self._native = session

    @property
    def aio(self) -> AsyncApps:
        return AsyncApps(self)

    @operation
    def install(self, rpk: ArtifactSource, *, if_changed: bool = False) -> Request[Installation]:
        """Install an RPK. if_changed compares device files and verifies any new installation."""
        return Request(
            self._native.install("quick_app", source(rpk), if_changed), Installation._read
        )

    @operation
    def list(self, package: str | None = None) -> Request[QuickApps]:
        """Join registration, manifest, task, page and lifecycle data with per-source issues."""
        return Request(self._native.quickapps(package), QuickApps._read)

    @operation
    def registered(self) -> Request[builtins.list[App]]:
        """Read only the built-in companion registry."""
        return Request(
            self._native.registered_apps(), lambda entries: [App(**row) for row in entries]
        )

    @operation
    def launch(self, package: str, *, page: str | None = None) -> Request[None]:
        """Queue launch through the companion. Query list(package) for task evidence."""
        return Request(self._native.launch_app(package, page), nothing)

    @operation
    def stop(self, package: str) -> Request[StopOutcome]:
        """May wake. Send Back only after checking the foreground task, then wait for exit."""
        return Request(self._native.stop_app(package), lambda outcome: outcome)

    @operation
    def restart(self, package: str, *, page: str | None = None) -> Request[int]:
        """Stop, launch and confirm the new PID. Check VelaError.completed on failure."""
        return Request(self._native.restart_app(package, page), int)

    @operation
    def uninstall(self, package: str) -> Request[None]:
        """Request removal and read back the registry. Failure may carry a receipt."""
        return Request(self._native.uninstall_app(package), nothing)

    @operation
    def data(self, package: str) -> Request[AppData]:
        """Read program path, task and available data areas without stopping the application."""
        return Request(self._native.app_data(package), lambda row: AppData(**row))

    @operation
    def export_data(self, package: str, output: LocalPath | None = None) -> Request[DataTransfer]:
        """Export a stopped package's data to a new ZIP, or to result.archive if output is omitted."""
        return Request(
            self._native.export_app_data(package, output),
            lambda pair: DataTransfer(**pair[0], archive=pair[1]),
        )

    @operation
    def clear_data(self, package: str) -> Request[int]:
        """Delete this stopped package's data. A failure can leave a partial deletion."""
        return Request(self._native.clear_app_data(package), int)

    @operation
    def import_data(self, package: str, archive: ArtifactSource) -> Request[DataTransfer]:
        """Restore a same-package ZIP into empty data areas. Never clears existing data."""
        return Request(
            self._native.import_app_data(package, source(archive)), lambda row: DataTransfer(**row)
        )


class AsyncApps(AsyncView[Apps]):
    install: Final = asynchronous(Apps.install)
    list: Final = asynchronous(Apps.list)
    registered: Final = asynchronous(Apps.registered)
    launch: Final = asynchronous(Apps.launch)
    stop: Final = asynchronous(Apps.stop)
    restart: Final = asynchronous(Apps.restart)
    uninstall: Final = asynchronous(Apps.uninstall)
    data: Final = asynchronous(Apps.data)
    export_data: Final = asynchronous(Apps.export_data)
    clear_data: Final = asynchronous(Apps.clear_data)
    import_data: Final = asynchronous(Apps.import_data)
